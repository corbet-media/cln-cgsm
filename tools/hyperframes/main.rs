//! `cgsm-hyperframes`: tool adapter speaking `facts` and `build --plan <file> --out <dir>` for
//! HyperFrames inside [`cgsm::cage`] (or delegating when `CGSM_ENGINE` names an executable).

#![forbid(unsafe_code)]

use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use cgs::tools::ToolFacts;
use cgsm::cage::{self, Cage};
use cgsm::measure::{self, FILM_FORMATS, Ffmpeg};
use cgsm::plan::{MotionPlan, MotionToolResult, PlanMode, Problem, Quality};
use cgsm::process::{self, TempDir};
use cgsm::program;
use cgsm::{Refusal, Result};
use serde_json::{Map, Value, json};

/// With the same number of workers a film is the same byte for byte; with another it is not.
const WORKERS: u32 = 3;
/// Fallback ceiling for standalone calls; `cgs::tools::CliTools` enforces the tool timeout.
const PROCESS_WAIT_BOUND: Duration = Duration::from_secs(24 * 60 * 60);

struct HyperFrames {
    home: Option<PathBuf>,
    sandbox: bool,
    card: bool,
}

fn inspect_no_symlink(path: &Path, what: &str) -> Result<std::fs::Metadata> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| Refusal::unavailable(format!("{what} ({}): {e}", path.display())))?;
    if meta.file_type().is_symlink() {
        return Err(Refusal::invalid(format!(
            "{what} ({}): symbolic links are not allowed",
            path.display()
        )));
    }
    Ok(meta)
}

fn is_executable_regular(meta: &std::fs::Metadata) -> bool {
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

fn adapt_with_cadence(html: &str, plan: &MotionPlan) -> Result<String> {
    let at = film_tag(html).ok_or_else(|| {
        Refusal::invalid("index.html: the film is in one element `<div id=\"film\">`")
    })?;
    let attributes = format!(
        " data-composition-id=\"main\" data-start=\"0\" data-duration=\"{}\" data-width=\"{}\" data-height=\"{}\" data-fps=\"{}\" data-no-timeline",
        plan.seconds, plan.width, plan.height, plan.fps
    );
    let mut out = String::with_capacity(html.len() + 512);
    out.push_str(&html[..at]);
    out.push_str(&attributes);
    out.push_str(&html[at..]);
    let step = plan.cadence_step.max(1);
    let script = if step > 1 {
        format!(
            "<script>const __cgsmQuant = (t) => Math.floor(Math.floor(t * {} + 1e-6) / {step}) * {step} / {}; window.addEventListener(\"hf-seek\", (e) => window.film.seek(__cgsmQuant(e.detail.time))); window.film.seek(0);</script>\n",
            plan.fps, plan.fps
        )
    } else {
        "<script>window.addEventListener(\"hf-seek\", (e) => window.film.seek(e.detail.time)); window.film.seek(0);</script>\n".to_owned()
    };
    let style = format!(
        "<style>:where(html,body){{margin:0;padding:0;overflow:hidden;}}:where([data-composition-id]){{position:relative;width:{}px;height:{}px;overflow:hidden;box-sizing:border-box;}}</style>\n",
        plan.width, plan.height
    );
    let end = out
        .to_ascii_lowercase()
        .rfind("</body>")
        .unwrap_or(out.len());
    out.insert_str(end, &format!("{style}{script}"));
    Ok(out)
}

fn film_tag(html: &str) -> Option<usize> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("<div") {
        let start = from + found + "<div".len();
        let end = start + lower[start..].find('>')?;
        let tag = &html[start..end];
        if [" id=\"film\"", " id='film'", "\nid=\"film\""]
            .iter()
            .any(|id| tag.contains(id))
        {
            return Some(start);
        }
        from = start;
    }
    None
}

fn number(t: f64) -> String {
    let v = (t * 1000.0).round() / 1000.0;
    format!("{}", if v == 0.0 { 0.0 } else { v })
}

impl HyperFrames {
    fn from_env() -> Self {
        let is = |name: &str, value: &str| std::env::var(name).is_ok_and(|v| v == value);
        HyperFrames {
            home: std::env::var_os("CGSM_ENGINE").map(PathBuf::from),
            sandbox: cage::sandbox_enabled(),
            card: is("CGSM_RASTER", "card"),
        }
    }

    fn executable_override(&self) -> Result<Option<&Path>> {
        let Some(p) = self.home.as_deref() else {
            return Ok(None);
        };
        let meta = inspect_no_symlink(p, "CGSM_ENGINE")?;
        if meta.is_dir() {
            return Ok(None);
        }
        if !is_executable_regular(&meta) {
            return Err(Refusal::unavailable(format!(
                "CGSM_ENGINE ({}) must be a directory or regular executable file",
                p.display()
            )));
        }
        Ok(Some(p))
    }

    fn home(&self) -> Result<PathBuf> {
        let home = self.home.as_ref().ok_or_else(|| {
            Refusal::unavailable("CGSM_ENGINE names no folder with engine/ and browser/")
        })?;
        let meta = inspect_no_symlink(home, "CGSM_ENGINE")?;
        if !meta.is_dir() {
            return Err(Refusal::unavailable(format!(
                "CGSM_ENGINE ({}) must name a folder",
                home.display()
            )));
        }
        std::path::absolute(home).map_err(|e| Refusal::unavailable(format!("CGSM_ENGINE: {e}")))
    }

    fn program_rel(&self) -> Result<PathBuf> {
        let home = self.home()?;
        let rel = PathBuf::from("engine/node_modules/.bin/hyperframes");
        let full = home.join(&rel);
        let meta = std::fs::symlink_metadata(&full).map_err(|_| {
            Refusal::unavailable(format!(
                "no engine at {} (engine/install.sh installs it)",
                full.display()
            ))
        })?;
        let home_canon = home
            .canonicalize()
            .map_err(|e| Refusal::unavailable(format!("CGSM_ENGINE: {e}")))?;
        let target_canon = full
            .canonicalize()
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", full.display())))?;
        if meta.file_type().is_symlink() && !target_canon.starts_with(&home_canon) {
            return Err(Refusal::invalid(format!(
                "{}: symbolic link escapes CGSM_ENGINE",
                full.display()
            )));
        }
        let target_meta = std::fs::metadata(&target_canon)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", full.display())))?;
        if !is_executable_regular(&target_meta) {
            return Err(Refusal::unavailable(format!(
                "{}: engine binary is not an executable file",
                full.display()
            )));
        }
        Ok(rel)
    }

    fn browser(&self) -> Result<(PathBuf, String)> {
        let home = self.home()?;
        let browser_parent = home.join("browser");
        let root = browser_parent.join("chrome-headless-shell");
        if browser_parent.exists() {
            let meta = inspect_no_symlink(&browser_parent, "browser directory")?;
            if !meta.is_dir() {
                return Err(Refusal::unavailable(format!(
                    "browser path ({}) is not a directory",
                    browser_parent.display()
                )));
            }
        }
        if root.exists() {
            let meta = inspect_no_symlink(&root, "browser directory")?;
            if !meta.is_dir() {
                return Err(Refusal::unavailable(format!(
                    "browser path ({}) is not a directory",
                    root.display()
                )));
            }
        }
        let entries = |dir: &Path| -> Result<Vec<PathBuf>> {
            let mut all = Vec::new();
            let rd = match std::fs::read_dir(dir) {
                Ok(rd) => rd,
                Err(_) => return Ok(all),
            };
            for entry in rd.flatten() {
                let p = entry.path();
                inspect_no_symlink(&p, "browser directory entry")?;
                all.push(p);
            }
            all.sort();
            Ok(all)
        };
        for build in entries(&root)? {
            for dir in entries(&build)? {
                let binary = dir.join("chrome-headless-shell");
                if let Ok(meta) = std::fs::symlink_metadata(&binary) {
                    if meta.file_type().is_symlink() {
                        return Err(Refusal::invalid(format!(
                            "browser binary ({}): symbolic links are not allowed",
                            binary.display()
                        )));
                    }
                    if meta.is_file() {
                        let rel = binary
                            .strip_prefix(&home)
                            .map_err(|e| Refusal::unavailable(format!("browser path: {e}")))?
                            .to_owned();
                        let name = build.file_name().unwrap_or_default().to_string_lossy();
                        let version = name.rsplit('-').next().unwrap_or_default().to_owned();
                        return Ok((rel, version));
                    }
                }
            }
        }
        Err(Refusal::unavailable(format!(
            "no headless browser under {}",
            root.display()
        )))
    }

    fn call(&self, work: &Path, args: &[String], limit: Duration) -> Result<process::Output> {
        let home = self.home()?;
        let program_rel = self.program_rel()?;
        let (browser_rel, _) = self.browser()?;

        let engine_root = if self.sandbox {
            PathBuf::from("/engine")
        } else {
            home.clone()
        };
        let program = engine_root
            .join(&program_rel)
            .to_string_lossy()
            .into_owned();
        let browser = engine_root
            .join(&browser_rel)
            .to_string_lossy()
            .into_owned();

        // Named by path: where ffmpeg stands on the PATH alone (an installed generator, NixOS), the cage would not find it.
        let ffmpeg = cage::helper("ffmpeg")?.to_string_lossy().into_owned();
        let ffprobe = cage::helper("ffprobe")?.to_string_lossy().into_owned();
        let mut cage = Cage::new(work, self.sandbox)
            .ro_bind(&home, "/engine")
            .card(self.card)
            .need_proc(true)
            .env("HYPERFRAMES_NO_TELEMETRY", "1")
            .env("DO_NOT_TRACK", "1")
            .env("HYPERFRAMES_NO_UPDATE_CHECK", "1")
            .env("HYPERFRAMES_NO_OPTIONAL_INSTALL", "1")
            .env("HYPERFRAMES_SKIP_SKILLS", "1")
            // Its warm helper stays for minutes after a call, holds the cage open and would carry
            // state from one scene to the next.
            .env("HYPERFRAMES_NO_WARM_CHECK", "1")
            .env("HYPERFRAMES_BROWSER_PATH", &browser)
            .env("PRODUCER_HEADLESS_SHELL_PATH", &browser)
            .env("HYPERFRAMES_FFMPEG_PATH", &ffmpeg)
            .env("HYPERFRAMES_FFPROBE_PATH", &ffprobe);
        if self.sandbox {
            cage = cage.env("HYPERFRAMES_CHROME_SANDBOX", "1");
        }
        cage.run(&program, args, limit)
    }

    fn gpu_flag(&self) -> String {
        if self.card {
            "--browser-gpu"
        } else {
            "--no-browser-gpu"
        }
        .to_owned()
    }

    fn stage(&self, plan: &MotionPlan) -> Result<(TempDir, String)> {
        let work = TempDir::new("engine")?;
        let scene_dir = work.path().join("scene");
        let files = program::decode_program_map(&plan.files)?;
        program::materialize(&scene_dir, &files, &plan.words, plan.design_js.as_bytes())?;
        let io = |e: std::io::Error| Refusal::unavailable(format!("staging the scene: {e}"));
        let index = scene_dir.join("index.html");
        let html = std::fs::read_to_string(&index)
            .map_err(|e| Refusal::invalid(format!("index.html: {e}")))?;
        std::fs::write(&index, adapt_with_cadence(&html, plan)?).map_err(io)?;
        let guest_scene = Cage::new(work.path(), self.sandbox).work_path("scene");
        Ok((work, guest_scene))
    }

    fn facts(&self) -> Result<ToolFacts> {
        let home = self.home()?;
        let home_canon = home
            .canonicalize()
            .map_err(|e| Refusal::unavailable(format!("CGSM_ENGINE: {e}")))?;
        let mut cur = home.clone();
        for seg in ["engine", "node_modules", "hyperframes", "package.json"] {
            cur.push(seg);
            let meta = std::fs::symlink_metadata(&cur).map_err(|e| {
                Refusal::unavailable(format!("no version at {}: {e}", cur.display()))
            })?;
            if meta.file_type().is_symlink() {
                let target = cur
                    .canonicalize()
                    .map_err(|e| Refusal::unavailable(format!("{}: {e}", cur.display())))?;
                if seg == "package.json" || !target.starts_with(&home_canon) {
                    return Err(Refusal::invalid(format!(
                        "{}: symbolic link escapes or aliases package metadata",
                        cur.display()
                    )));
                }
            }
        }
        let version = std::fs::read(&cur)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v["version"].as_str().map(str::to_owned))
            .ok_or_else(|| Refusal::unavailable(format!("no version in {}", cur.display())))?;
        let mut extra = Map::new();
        extra.insert(
            "browser".to_owned(),
            json!(format!("chrome-headless-shell {}", self.browser()?.1)),
        );
        extra.insert(
            "raster".to_owned(),
            json!(if self.card { "card" } else { "cpu" }),
        );
        extra.insert(
            "sandbox".to_owned(),
            json!(cage::sandbox_label(self.sandbox)),
        );
        extra.insert("workers".to_owned(), json!(WORKERS));
        Ok(ToolFacts {
            name: "hyperframes".to_owned(),
            version,
            extra,
        })
    }

    fn run_check(&self, plan: &MotionPlan) -> Result<Vec<Problem>> {
        let (work, guest_scene) = self.stage(plan)?;
        let args = vec![
            "check".to_owned(),
            guest_scene,
            "--json".to_owned(),
            "--no-cache".to_owned(),
            self.gpu_flag(),
        ];
        let output = self.call(work.path(), &args, PROCESS_WAIT_BOUND)?;
        let said = String::from_utf8_lossy(&output.stdout);
        let report: Value = said
            .find('{')
            .and_then(|at| serde_json::from_str(said[at..].trim()).ok())
            .ok_or_else(|| {
                Refusal::unavailable(format!(
                    "the engine's check gave no report:\n{}",
                    output.tail()
                ))
            })?;
        Ok(problems(&report))
    }

    fn run_stills(&self, plan: &MotionPlan, out_dir: &Path) -> Result<Vec<String>> {
        let (work, guest_scene) = self.stage(plan)?;
        let shots = work.path().join("stills");
        std::fs::create_dir(&shots)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", shots.display())))?;
        let guest_shots = Cage::new(work.path(), self.sandbox).work_path("stills");
        let seconds: Vec<String> = plan.at.iter().map(|t| number(*t)).collect();
        let args = vec![
            "snapshot".to_owned(),
            guest_scene,
            "--at".to_owned(),
            seconds.join(","),
            "--no-end".to_owned(),
            "--keep".to_owned(),
            "-o".to_owned(),
            guest_shots,
            self.gpu_flag(),
        ];
        let output = self.call(work.path(), &args, PROCESS_WAIT_BOUND)?;
        if !output.status.success() {
            return Err(Refusal::unavailable(format!(
                "the engine's stills failed:\n{}",
                output.tail()
            )));
        }
        std::fs::create_dir_all(out_dir)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", out_dir.display())))?;
        seconds
            .iter()
            .map(|s| {
                let name = format!("at-{s}s.png");
                let dst = out_dir.join(&name);
                cage::copy_out(work.path(), &PathBuf::from("stills").join(&name), &dst)?;
                Ok(name)
            })
            .collect()
    }

    fn run_render(&self, plan: &MotionPlan, out_dir: &Path) -> Result<String> {
        let (work, guest_scene) = self.stage(plan)?;
        let rel = "film.mp4".to_owned();
        let dst = out_dir.join(&rel);
        let guest_out = Cage::new(work.path(), self.sandbox).work_path(&rel);
        let mut args = vec![
            "render".to_owned(),
            guest_scene,
            "-o".to_owned(),
            guest_out,
            "--workers".to_owned(),
            WORKERS.to_string(),
            "--fps".to_owned(),
            plan.fps.to_string(),
            "--sdr".to_owned(),
            "--quiet".to_owned(),
            self.gpu_flag(),
        ];
        if plan.quality == Quality::Draft {
            args.push("--quality".to_owned());
            args.push("draft".to_owned());
        } else {
            args.push("--crf".to_owned());
            args.push("16".to_owned());
        }
        if let Some([from, to]) = plan.span {
            args.push("--start".to_owned());
            args.push(from.to_string());
            args.push("--end".to_owned());
            args.push(to.to_string());
        }
        let output = self.call(work.path(), &args, PROCESS_WAIT_BOUND)?;
        if !output.status.success() {
            return Err(Refusal::unavailable(format!(
                "the engine's film failed:\n{}",
                output.tail()
            )));
        }
        std::fs::create_dir_all(out_dir)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", out_dir.display())))?;
        cage::copy_out(work.path(), Path::new(&rel), &dst)?;
        if measure::has_audio_in(&dst, self.sandbox)? {
            let stripped = out_dir.join("film-noaudio.mp4");
            Ffmpeg::new()
                .sandbox(self.sandbox)
                .input(&dst, FILM_FORMATS)
                .args([
                    "-map",
                    "0:v:0",
                    "-c:v",
                    "copy",
                    "-an",
                    "-map_metadata",
                    "-1",
                    "-fflags",
                    "+bitexact",
                    "-movflags",
                    "+faststart",
                    "-f",
                    "mp4",
                ])
                .run_to("silent.mp4", &stripped)?;
            std::fs::rename(&stripped, &dst)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", dst.display())))?;
            if measure::has_audio_in(&dst, self.sandbox)? {
                return Err(Refusal::unavailable(
                    "engine's finished picture still contains an audio stream",
                ));
            }
        }
        let pic = measure::picture_in(&dst, self.sandbox)?;
        let expected_fps = format!("{}/1", plan.fps);
        if pic.codec != "h264"
            || pic.pixel_format != "yuv420p"
            || pic.width != plan.width
            || pic.height != plan.height
            || pic.rate != expected_fps
            || pic.space != "bt709"
            || pic.transfer != "bt709"
            || pic.primaries != "bt709"
            || pic.range != "tv"
        {
            return Err(Refusal::unavailable(format!(
                "engine rendered unexpected format ({}x{} {} {} {} space={} trc={} prim={} range={}), wanted {}x{} h264 yuv420p {} bt709 tv",
                pic.width,
                pic.height,
                pic.codec,
                pic.pixel_format,
                pic.rate,
                pic.space,
                pic.transfer,
                pic.primaries,
                pic.range,
                plan.width,
                plan.height,
                expected_fps
            )));
        }
        Ok(rel)
    }
}

fn problems(report: &Value) -> Vec<Problem> {
    let mut found = Vec::new();
    for area in [
        "lint", "runtime", "layout", "motion", "contrast", "craft", "audio",
    ] {
        for f in report[area]["findings"].as_array().into_iter().flatten() {
            if f["severity"] != "error" {
                continue;
            }
            let word = |name: &str| f[name].as_str().unwrap_or_default().to_owned();
            found.push(Problem {
                area: area.to_owned(),
                code: word("code"),
                message: word("message"),
                selector: f["selector"].as_str().map(str::to_owned),
                second: f["time"].as_f64(),
            });
        }
    }
    if found.is_empty() && report["ok"] != true {
        found.push(Problem {
            area: "engine".to_owned(),
            code: "not_ok".to_owned(),
            message: "the engine's check is not ok and names no error".to_owned(),
            selector: None,
            second: None,
        });
    }
    found
}

fn delegate(exe: &Path, args: &[String]) -> i32 {
    if let Err(r) = inspect_no_symlink(exe, "CGSM_ENGINE").and_then(|meta| {
        if is_executable_regular(&meta) {
            Ok(())
        } else {
            Err(Refusal::unavailable(format!(
                "{}: not a regular executable file",
                exe.display()
            )))
        }
    }) {
        let _ = serde_json::to_writer(std::io::stderr(), &r);
        let _ = std::io::stderr().write_all(b"\n");
        return 1;
    }
    let mut cmd = Command::new(exe);
    cmd.args(args).stdin(Stdio::null());
    if let Ok(self_exe) = std::env::current_exe() {
        // Tell the stand-in binary which exact `cgsm-hyperframes` binary invoked it.
        cmd.env("CGSM_HYPERFRAMES", self_exe);
    }
    let status = cmd.status();
    match status {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            let r = Refusal::unavailable(format!("{}: {e}", exe.display()));
            let _ = serde_json::to_writer(std::io::stderr(), &r);
            let _ = std::io::stderr().write_all(b"\n");
            1
        }
    }
}

fn find_flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg == flag {
            return it.next().map(String::as_str);
        }
    }
    None
}

fn check_build_plan_arg(args: &[String]) -> Result<()> {
    if args.first().map(String::as_str) != Some("build") {
        return Ok(());
    }
    if let Some(plan_file) = find_flag_value(&args[1..], "--plan") {
        let plan_meta = inspect_no_symlink(Path::new(plan_file), "--plan")?;
        if !plan_meta.is_file() {
            return Err(Refusal::invalid(format!(
                "plan {plan_file}: expected a regular file"
            )));
        }
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(r) = check_build_plan_arg(&args) {
        let _ = serde_json::to_writer(std::io::stderr(), &r);
        let _ = std::io::stderr().write_all(b"\n");
        return std::process::ExitCode::FAILURE;
    }
    let hf = HyperFrames::from_env();
    match hf.executable_override() {
        Ok(Some(exe)) => return std::process::ExitCode::from(delegate(exe, &args) as u8),
        Ok(None) => {}
        Err(r) => {
            let _ = serde_json::to_writer(std::io::stderr(), &r);
            let _ = std::io::stderr().write_all(b"\n");
            return std::process::ExitCode::FAILURE;
        }
    }
    match run(&hf, &args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(r) => {
            let _ = serde_json::to_writer(std::io::stderr(), &r);
            let _ = std::io::stderr().write_all(b"\n");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run(hf: &HyperFrames, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("facts") => {
            if args.len() != 1 {
                return Err(Refusal::invalid("usage: cgsm-hyperframes facts"));
            }
            let facts = hf.facts()?;
            let text = serde_json::to_string_pretty(&facts)
                .map_err(|e| Refusal::unavailable(e.to_string()))?;
            println!("{text}");
            Ok(())
        }
        Some("build") => {
            let mut plan_path: Option<&str> = None;
            let mut out_dir: Option<&str> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--plan" => {
                        i += 1;
                        plan_path = args.get(i).map(String::as_str);
                    }
                    "--out" => {
                        i += 1;
                        out_dir = args.get(i).map(String::as_str);
                    }
                    other => {
                        return Err(Refusal::invalid(format!(
                            "unknown option {other:?} for build"
                        )));
                    }
                }
                i += 1;
            }
            let plan_file =
                plan_path.ok_or_else(|| Refusal::invalid("build requires --plan <file>"))?;
            let out = out_dir.ok_or_else(|| Refusal::invalid("build requires --out <dir>"))?;
            let plan_meta = inspect_no_symlink(Path::new(plan_file), "--plan")?;
            if !plan_meta.is_file() {
                return Err(Refusal::invalid(format!(
                    "plan {plan_file}: expected a regular file"
                )));
            }
            let plan_bytes = std::fs::read(plan_file)
                .map_err(|e| Refusal::invalid(format!("plan {plan_file}: {e}")))?;
            let plan: MotionPlan = serde_json::from_slice(&plan_bytes)
                .map_err(|e| Refusal::invalid(format!("invalid motion plan: {e}")))?;
            let out_path = Path::new(out);
            std::fs::create_dir_all(out_path)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", out_path.display())))?;

            let res = match plan.mode {
                PlanMode::Check => MotionToolResult {
                    page: hf.run_check(&plan)?,
                    film_path: None,
                    stills: Vec::new(),
                },
                PlanMode::Stills => MotionToolResult {
                    page: Vec::new(),
                    film_path: None,
                    stills: hf.run_stills(&plan, out_path)?,
                },
                PlanMode::Render => MotionToolResult {
                    page: Vec::new(),
                    film_path: Some(hf.run_render(&plan, out_path)?),
                    stills: Vec::new(),
                },
            };
            let json =
                serde_json::to_vec_pretty(&res).map_err(|e| Refusal::unavailable(e.to_string()))?;
            std::fs::write(out_path.join("result.json"), json)
                .map_err(|e| Refusal::unavailable(format!("writing result.json: {e}")))?;
            Ok(())
        }
        _ => Err(Refusal::invalid(
            "usage: cgsm-hyperframes (facts | build --plan <file> --out <dir>)",
        )),
    }
}
