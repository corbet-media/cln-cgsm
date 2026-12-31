//! The command line: the maker's commands here, `run` and `declaration` are the kit's.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use cgs::cal::convention::time::Instant;
use cgs::kit::Generator;
use cgs::noun::{Order, OrderId};
use cgs::tools::{CliTools, ToolBuilt, ToolsPort};
use serde_json::{Value, json};

use crate::generator::{KIND, Motion, tile_in};
use crate::measure::{self, FILM_FORMATS, Ffmpeg};
use crate::plan::{MotionPlan, MotionToolResult, PlanMode, Quality};
use crate::process::TempDir;
use crate::program::{self, Folder, SoundEntry};
use crate::{Refusal, Result, rules, sound};

const USAGE: &str = "usage:
  check <folder>
  stills <folder> --at <s,s,…> --out <dir>
  strip <folder> --from <s> --to <s> --out <file>
  draft <folder> [--from <s> --to <s>] --out <file>
  pack <folder> [--entries <entries.json>] [--style <style>] [--input <role>=<creation>:<version>]… --out <order.json>
  schema [--write | --check [<kind>] | <kind>]
  run --order <file> --store <dir> --door <cds binary or bundle.json> […]
  declaration
";

const DONE: u8 = 0;
const FOUND: u8 = 1;
const WRONG: u8 = 2;

/// The most frames a strip shows: beyond it the pictures are too small to judge.
const STRIP_FRAMES: u64 = 100;

enum Stop {
    Usage(String),
    Refused(Refusal),
}

impl From<Refusal> for Stop {
    fn from(r: Refusal) -> Stop {
        Stop::Refused(r)
    }
}

struct Args<'a> {
    folder: &'a str,
    flags: BTreeMap<&'a str, &'a str>,
    inputs: Vec<&'a str>,
}

impl<'a> Args<'a> {
    fn parse(args: &'a [String], known: &[&str]) -> std::result::Result<Self, Stop> {
        let mut folder = None;
        let mut flags = BTreeMap::new();
        let mut inputs = Vec::new();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let Some(name) = arg.strip_prefix("--") else {
                if folder.replace(arg.as_str()).is_some() {
                    return Err(Stop::Usage("one folder".to_owned()));
                }
                continue;
            };
            if !known.contains(&name) {
                return Err(Stop::Usage(format!("unknown option {arg}")));
            }
            let value = args
                .next()
                .ok_or_else(|| Stop::Usage(format!("{arg} needs a value")))?;
            if name == "input" {
                inputs.push(value.as_str());
            } else if flags.insert(name, value.as_str()).is_some() {
                return Err(Stop::Usage(format!("{arg} twice")));
            }
        }
        Ok(Args {
            folder: folder.ok_or_else(|| Stop::Usage("name the program folder".to_owned()))?,
            flags,
            inputs,
        })
    }

    fn need(&self, name: &str) -> std::result::Result<&'a str, Stop> {
        self.flags
            .get(name)
            .copied()
            .ok_or_else(|| Stop::Usage(format!("--{name} is required")))
    }

    fn second(&self, text: &str) -> std::result::Result<f64, Stop> {
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|t| t.is_finite() && *t >= 0.0)
            .ok_or_else(|| Stop::Usage(format!("{text:?}: a second")))
    }

    /// `--from` and `--to`, both or neither.
    fn span(&self, seconds: f64) -> std::result::Result<Option<(f64, f64)>, Stop> {
        match (self.flags.get("from"), self.flags.get("to")) {
            (None, None) => Ok(None),
            (from, to) => {
                let from = from.map_or(Ok(0.0), |v| self.second(v))?;
                let to = to.map_or(Ok(seconds), |v| self.second(v))?;
                if from < to && to <= seconds {
                    Ok(Some((from, to)))
                } else {
                    Err(Stop::Usage(format!(
                        "--from before --to, inside {seconds} s"
                    )))
                }
            }
        }
    }
}

fn plan_for_folder(folder: &Folder, mode: PlanMode, quality: Quality) -> Result<MotionPlan> {
    let design_js = String::from_utf8(folder.design_js()?)
        .map_err(|e| Refusal::invalid(format!("design.js is not UTF-8: {e}")))?;
    Ok(MotionPlan {
        mode,
        width: folder.film.width,
        height: folder.film.height,
        fps: folder.film.fps,
        seconds: folder.film.seconds,
        cadence_step: 1,
        quality,
        span: None,
        at: Vec::new(),
        files: program::encode_program_files(&folder.files),
        words: folder.words.clone(),
        design: serde_json::json!({}),
        design_js,
    })
}

fn run_default_tool(motion: &Motion, plan: &MotionPlan, dir: &Path) -> Result<ToolBuilt> {
    let catalog = motion
        .tools()?
        .ok_or_else(|| Refusal::unavailable("no tool catalog configured for motion.film"))?;
    let spec = catalog
        .choose_for_kind(KIND, None)?
        .ok_or_else(|| Refusal::unavailable("no default tool configured for motion.film"))?;
    let port = CliTools::new().with_letter("m");
    let plan_val = serde_json::to_value(plan)
        .map_err(|e| Refusal::unavailable(format!("cannot serialize motion plan: {e}")))?;
    port.build_raw(&spec.name, Some(&spec), &plan_val, dir, None)
}

fn print(out: &mut dyn Write, value: &Value) -> Result<()> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| Refusal::unavailable(format!("cannot write as JSON: {e}")))?;
    writeln!(out, "{text}").map_err(|e| Refusal::unavailable(e.to_string()))
}

fn check(motion: &Motion, args: &[String], out: &mut dyn Write) -> std::result::Result<u8, Stop> {
    let args = Args::parse(args, &[])?;
    let folder = Folder::read(Path::new(args.folder))?;
    let broken = rules::check(&folder.files);
    let work = TempDir::new("check")?;
    let plan = plan_for_folder(&folder, PlanMode::Check, Quality::Delivery)?;
    let built = run_default_tool(motion, &plan, work.path())?;
    let res: MotionToolResult = built.parse_result()?;
    let ok = broken.is_empty() && res.page.is_empty();
    print(out, &json!({ "ok": ok, "rules": broken, "page": res.page }))?;
    Ok(if ok { DONE } else { FOUND })
}

fn stills(motion: &Motion, args: &[String], out: &mut dyn Write) -> std::result::Result<u8, Stop> {
    let args = Args::parse(args, &["at", "out"])?;
    let at = args
        .need("at")?
        .split(',')
        .map(|t| args.second(t))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let to = PathBuf::from(args.need("out")?);
    let folder = Folder::read(Path::new(args.folder))?;
    let work = TempDir::new("stills")?;
    let mut plan = plan_for_folder(&folder, PlanMode::Stills, Quality::Delivery)?;
    plan.at = at;
    let built = run_default_tool(motion, &plan, work.path())?;
    let res: MotionToolResult = built.parse_result()?;
    std::fs::create_dir_all(&to)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", to.display())))?;
    let mut files = Vec::with_capacity(res.stills.len());
    for rel in &res.stills {
        let name = Path::new(rel)
            .file_name()
            .ok_or_else(|| Refusal::unavailable(format!("invalid still path {rel:?}")))?;
        let dst = to.join(name);
        std::fs::write(&dst, built.read_file(rel)?)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", dst.display())))?;
        files.push(dst);
    }
    print(out, &json!({ "stills": files }))?;
    Ok(DONE)
}

fn strip(motion: &Motion, args: &[String], out: &mut dyn Write) -> std::result::Result<u8, Stop> {
    let args = Args::parse(args, &["from", "to", "out"])?;
    let to = PathBuf::from(args.need("out")?);
    args.need("from")?;
    args.need("to")?;
    let folder = Folder::read(Path::new(args.folder))?;
    let span = args.span(folder.film.seconds)?;
    let work = TempDir::new("strip")?;
    let mut plan = plan_for_folder(&folder, PlanMode::Render, Quality::Draft)?;
    plan.span = span.map(|(from, end)| [from, end]);
    let built = run_default_tool(motion, &plan, &work.path().join("tool"))?;
    let res: MotionToolResult = built.parse_result()?;
    let rel = res
        .film_path
        .as_deref()
        .ok_or_else(|| Refusal::unavailable("tool returned no filmPath"))?;
    let part = work.path().join("part.mp4");
    std::fs::write(&part, built.read_file(rel)?)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", part.display())))?;
    let frames = measure::picture_in(&part, motion.sandbox())?.frames;
    if frames > STRIP_FRAMES {
        return Err(Stop::Usage(format!(
            "{frames} frames: a strip shows at most {STRIP_FRAMES}"
        )));
    }
    tile_in(
        &part,
        &(0..frames).collect::<Vec<_>>(),
        5,
        Some(384),
        &to,
        motion.sandbox(),
    )?;
    print(out, &json!({ "strip": to, "frames": frames }))?;
    Ok(DONE)
}

/// The draft's sounds: `sound/<role>.<ext>` of the folder. Links on `sound` or any file inside
/// it are refused.
fn draft_sounds(folder: &Folder) -> Result<Vec<(SoundEntry, PathBuf)>> {
    let dir = folder.root.join("sound");
    let mut files = Vec::new();
    match std::fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(Refusal::invalid(format!(
                "{}: links are not part of a program",
                dir.display()
            )));
        }
        Ok(meta) if !meta.file_type().is_dir() => {
            return Err(Refusal::invalid(format!(
                "{}: expected a folder",
                dir.display()
            )));
        }
        Ok(_) => {
            let io = |e: std::io::Error| Refusal::unavailable(format!("{}: {e}", dir.display()));
            for entry in std::fs::read_dir(&dir).map_err(io)? {
                let entry = entry.map_err(io)?;
                let path = entry.path();
                let meta = std::fs::symlink_metadata(&path).map_err(io)?;
                if meta.file_type().is_symlink() {
                    return Err(Refusal::invalid(format!(
                        "{}: links are not part of a program",
                        path.display()
                    )));
                }
                if meta.file_type().is_file() {
                    files.push(path);
                }
            }
            files.sort();
        }
        Err(e) => return Err(Refusal::unavailable(format!("{}: {e}", dir.display()))),
    }
    folder
        .film
        .sound
        .iter()
        .map(|entry| {
            files
                .iter()
                .find(|f| f.file_stem().is_some_and(|s| s == entry.role.as_str()))
                .map(|f| (entry.clone(), f.clone()))
                .ok_or_else(|| {
                    Refusal::not_found(format!("sound/{}.<ext> is not there", entry.role))
                })
        })
        .collect()
}

fn draft(motion: &Motion, args: &[String], out: &mut dyn Write) -> std::result::Result<u8, Stop> {
    let args = Args::parse(args, &["from", "to", "out"])?;
    let to = PathBuf::from(args.need("out")?);
    let folder = Folder::read(Path::new(args.folder))?;
    let span = args.span(folder.film.seconds)?;
    let film = &folder.film;
    let sounds = draft_sounds(&folder)?;
    let work = TempDir::new("draft")?;
    let mut plan = plan_for_folder(&folder, PlanMode::Render, Quality::Draft)?;
    plan.span = span.map(|(from, end)| [from, end]);
    let built = run_default_tool(motion, &plan, &work.path().join("tool"))?;
    let res: MotionToolResult = built.parse_result()?;
    let rel = res
        .film_path
        .as_deref()
        .ok_or_else(|| Refusal::unavailable("tool returned no filmPath"))?;
    let part = work.path().join("part.mp4");
    std::fs::write(&part, built.read_file(rel)?)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", part.display())))?;
    let joined = work.path().join("joined.mp4");
    let sandbox = motion.sandbox();
    if sounds.is_empty() {
        sound::join_in(&part, None, &joined, sandbox)?;
    } else {
        let whole = work.path().join("mix.wav");
        sound::mix_in(&sounds, film.seconds, &whole, sandbox)?;
        let wav = match span {
            Some((from, end)) => {
                let cut = work.path().join("part.wav");
                sound::trim_wav(&whole, from, end, &cut)?;
                cut
            }
            None => whole,
        };
        sound::join_in(
            &part,
            Some((&wav, film.target_loudness())),
            &joined,
            sandbox,
        )?;
    }
    // Small: half the size.
    Ffmpeg::new()
        .sandbox(sandbox)
        .input(&joined, FILM_FORMATS)
        .args([
            "-vf",
            "scale=trunc(iw/4)*2:-2",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "28",
            "-c:a",
            "copy",
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
        ])
        .run_to("draft.mp4", &to)?;
    print(out, &json!({ "draft": to }))?;
    Ok(DONE)
}

/// The order for a program folder.
pub fn order_of(
    folder: &Folder,
    style: Option<&str>,
    entries: Option<&BTreeMap<String, String>>,
    inputs: &[&str],
) -> Result<Order> {
    let inputs = inputs
        .iter()
        .map(|text| {
            text.split_once('=')
                .and_then(|(role, at)| {
                    let (creation, version) = at.split_once(':')?;
                    Some(json!({ "role": role, "creation": creation, "version": version }))
                })
                .ok_or_else(|| Refusal::invalid(format!("--input {text:?}: role=creation:version")))
        })
        .collect::<Result<Vec<_>>>()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Refusal::unavailable("the clock is before 1970"))?;
    let brief =
        serde_json::to_value(folder.brief()?).map_err(|e| Refusal::unavailable(e.to_string()))?;
    let mut order = json!({
        "contract": cgs::CONTRACT,
        "order": OrderId::mint()?,
        "kind": KIND,
        "brief": brief,
        "inputs": inputs,
        "requestedAt": format!("{}[Etc/UTC]", Instant::from_unix_ms(now.as_millis() as i64)),
    });
    if let Some(style) = style {
        order["style"] = json!(style);
    }
    if let Some(entries) = entries {
        order["entries"] = json!(entries);
    }
    let order: Order =
        serde_json::from_value(order).map_err(|e| Refusal::invalid(format!("the order: {e}")))?;
    order.check()?;
    Ok(order)
}

fn parse_entries_arg(raw: &str) -> Result<BTreeMap<String, String>> {
    let trimmed = raw.trim();
    let text = if trimmed.starts_with('{') {
        trimmed.to_owned()
    } else {
        std::fs::read_to_string(Path::new(raw))
            .map_err(|e| Refusal::invalid(format!("--entries {raw}: {e}")))?
    };
    serde_json::from_str(&text)
        .map_err(|e| Refusal::invalid(format!("--entries {raw}: expected JSON map: {e}")))
}

fn pack(args: &[String], out: &mut dyn Write) -> std::result::Result<u8, Stop> {
    let args = Args::parse(args, &["entries", "style", "input", "out"])?;
    let to = args.need("out")?;
    let style = args.flags.get("style").copied();
    let entries = args
        .flags
        .get("entries")
        .map(|raw| parse_entries_arg(raw))
        .transpose()?;
    let folder = Folder::read(Path::new(args.folder))?;
    let order = order_of(&folder, style, entries.as_ref(), &args.inputs)?;
    let text =
        serde_json::to_string_pretty(&order).map_err(|e| Refusal::unavailable(e.to_string()))?;
    std::fs::write(to, text + "\n").map_err(|e| Refusal::unavailable(format!("{to}: {e}")))?;
    print(out, &json!({ "order": order.order, "file": to }))?;
    Ok(DONE)
}

/// Runs a command line; answers the exit code: 0 done, 1 refused or a finding, 2 usage, 3 the
/// order was abandoned.
pub fn main(motion: &Motion, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let result = match args.split_first() {
        Some((command, rest)) => match command.as_str() {
            "check" => check(motion, rest, out),
            "stills" => stills(motion, rest, out),
            "strip" => strip(motion, rest, out),
            "draft" => draft(motion, rest, out),
            "pack" => pack(rest, out),
            c if cgs::cli::is_generator_command(c) => {
                return cgs::cli::run_generator(motion, args, out, err);
            }
            _ => Err(Stop::Usage(format!("unknown command {command:?}"))),
        },
        None => Err(Stop::Usage("no command".to_owned())),
    };
    match result {
        Ok(code) => code,
        Err(Stop::Usage(why)) => {
            let _ = write!(err, "{why}\n{USAGE}");
            WRONG
        }
        Err(Stop::Refused(refusal)) => {
            let _ = writeln!(
                err,
                "{}",
                serde_json::to_string(&refusal).unwrap_or_else(|_| refusal.to_string())
            );
            FOUND
        }
    }
}
