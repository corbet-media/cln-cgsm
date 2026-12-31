//! The real engine, on `examples/hello`, twice: the same order gives the same bytes. It runs only
//! where `CGSM_ENGINE` names an installed engine.

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cgs::store::{OrderState, Store};
use cgs::tools::CliTools;
use cgsm::generator::Motion;
use cgsm::program::{self, Folder};
use serde_json::json;

use crate::common::{World, dir, motion, repository, require_cage};

/// Proves from the browser's live command line that `--no-sandbox` is gone when the real engine
/// runs inside our cage.
#[test]
fn the_real_browser_runs_with_its_own_sandbox() {
    if std::env::var_os("CGSM_ENGINE").is_none() {
        println!("NOT RUN: CGSM_ENGINE is not set, the real browser command line was not checked");
        return;
    }
    if !require_cage() {
        return;
    }
    let folder = Folder::read(&repository("examples/hello")).unwrap();
    let d = dir("real-browser");
    let plan_path = d.join("plan.json");
    let design_js = String::from_utf8(folder.design_js().unwrap()).unwrap();
    let plan = cgsm::plan::MotionPlan {
        mode: cgsm::plan::PlanMode::Check,
        width: folder.film.width,
        height: folder.film.height,
        fps: folder.film.fps,
        seconds: folder.film.seconds,
        cadence_step: 1,
        quality: cgsm::plan::Quality::Delivery,
        span: None,
        at: Vec::new(),
        files: program::encode_program_files(&folder.files),
        words: folder.words.clone(),
        design: json!({}),
        design_js,
    };
    std::fs::write(&plan_path, serde_json::to_vec(&plan).unwrap()).unwrap();

    let done = Arc::new(AtomicBool::new(false));
    let done_watch = Arc::clone(&done);
    let watcher = std::thread::spawn(move || -> Option<Vec<String>> {
        while !done_watch.load(Ordering::Relaxed) {
            for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
                let Ok(bytes) = std::fs::read(entry.path().join("cmdline")) else {
                    continue;
                };
                let args: Vec<String> = bytes
                    .split(|&b| b == 0)
                    .filter(|s| !s.is_empty())
                    .map(|s| String::from_utf8_lossy(s).into_owned())
                    .collect();
                if args
                    .first()
                    .is_some_and(|a| a.ends_with("/chrome-headless-shell"))
                    && args.iter().any(|a| a == "--remote-debugging-pipe")
                {
                    return Some(args);
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        None
    });

    let out_dir = d.join("out");
    let tool_out = Command::new(env!("CARGO_BIN_EXE_cgsm-hyperframes"))
        .args([
            "build",
            "--plan",
            plan_path.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    done.store(true, Ordering::Relaxed);
    let cmdline = watcher.join().unwrap();
    assert!(
        tool_out.status.success(),
        "{}",
        String::from_utf8_lossy(&tool_out.stderr)
    );
    let res: cgsm::plan::MotionToolResult =
        serde_json::from_slice(&std::fs::read(out_dir.join("result.json")).unwrap()).unwrap();
    assert!(res.page.is_empty(), "{:?}", res.page);
    let args = cmdline.expect("did not observe chrome-headless-shell command line");
    assert!(
        !args.iter().any(|a| a == "--no-sandbox"),
        "browser ran with --no-sandbox: {args:?}"
    );
    assert!(
        !args.iter().any(|a| a == "--disable-setuid-sandbox"),
        "browser ran with --disable-setuid-sandbox: {args:?}"
    );
}

#[test]
fn the_real_engine_draws_hello_twice_to_the_same_bytes() {
    if std::env::var_os("CGSM_ENGINE").is_none() {
        println!("NOT RUN: CGSM_ENGINE is not set, the real engine was not tried");
        return;
    }
    let motion = motion();
    let tools = CliTools::new()
        .with_letter("m")
        .with_program("hyperframes", env!("CARGO_BIN_EXE_cgsm-hyperframes"));
    let mut digests = Vec::new();
    for n in 0..2 {
        let folder = Folder::read(&repository("examples/hello")).unwrap();
        let order = cgsm::commands::order_of(&folder, None, None, &[]).unwrap();
        // A store of its own each time, so that nothing is answered from the first run.
        let world = World::new(&format!("real{n}"));
        let outcome = run(&motion, &tools, &world, &order);
        assert_eq!(outcome.0, OrderState::Made, "{}", outcome.2);
        digests.push(outcome.1);
    }
    println!("video digests: {digests:?}");
    assert_eq!(digests[0], digests[1], "the same scene gave other bytes");
}

#[test]
fn stand_in_options_match_real_tool() {
    use std::collections::BTreeSet;

    let opts = crate::common::hyperframes_options();
    assert_eq!(opts["version"].as_str(), Some("0.10.78"));

    let work = crate::common::dir("opts-standin");
    let eng_dir = work.join("eng");
    let standin_hf = crate::common::write_stand_in_engine(&eng_dir, None, None);
    let line_engine = repository("line/engine");

    // Create a deliberately unadapted scene dir to prove positional DIR is found even after value flags.
    let bad_scene = work.join("bad-scene");
    std::fs::create_dir_all(&bad_scene).unwrap();
    std::fs::write(bad_scene.join("index.html"), "<body>plain</body>").unwrap();
    let probe_mp4 = work.join("out.mp4");

    for exe in [&standin_hf, &line_engine] {
        let ver = std::process::Command::new(exe)
            .arg("--version")
            .output()
            .unwrap();
        assert!(ver.status.success(), "{}: {:?}", exe.display(), ver);
        assert_eq!(String::from_utf8_lossy(&ver.stdout).trim(), "0.10.78");

        // Unknown flags must fail with exit 2 across all 3 subcommands.
        for (cmd, bad_flag, expected_msg) in [
            ("check", "--bogus", "Unknown flag: --bogus"),
            ("check", "-Z", "Unknown flag: -Z"),
            ("snapshot", "--bogus", "Unknown flag: --bogus"),
            ("snapshot", "-Z", "Unknown flag: -Z"),
            ("render", "--no-audio", "Unknown flag: --audio"),
            (
                "render",
                "--color-space=bt709",
                "Unknown flag: --color-space",
            ),
            ("render", "--width=640", "Unknown flag: --width"),
            ("render", "--height=360", "Unknown flag: --height"),
            ("render", "--frames=60", "Unknown flag: --frames"),
        ] {
            let out = std::process::Command::new(exe)
                .args([cmd, bad_flag, "."])
                .output()
                .unwrap();
            assert_eq!(
                out.status.code(),
                Some(2),
                "{} {cmd} {bad_flag}: {out:?}",
                exe.display()
            );
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(
                err.contains(expected_msg),
                "{} {cmd} {bad_flag}: {err}",
                exe.display()
            );
        }

        // Swallowed string-option values must fail with exit 2 like real HyperFrames.
        for (cmd, flag, next) in [
            ("check", "--samples", "--json"),
            ("snapshot", "--at", "--json"),
            ("render", "--workers", "--quiet"),
            ("render", "-w", "--quiet"),
        ] {
            let out = std::process::Command::new(exe)
                .args([cmd, flag, next, "."])
                .output()
                .unwrap();
            assert_eq!(
                out.status.code(),
                Some(2),
                "{} {cmd} {flag} {next}: {out:?}",
                exe.display()
            );
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(
                err.contains("Missing value for"),
                "{} {cmd} {flag} {next}: {err}",
                exe.display()
            );
        }

        // Preceding value flags must consume their values so `DIR` is never overwritten.
        let chk = std::process::Command::new(exe)
            .args(["check", "--samples", "5", bad_scene.to_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(
            chk.status.code(),
            Some(1),
            "{} check positional scan skipped {}: {:?}",
            exe.display(),
            bad_scene.display(),
            chk
        );

        let sized_scene = work.join("sized-scene");
        std::fs::create_dir_all(&sized_scene).unwrap();
        std::fs::write(
            sized_scene.join("index.html"),
            "<div id=\"film\" data-composition-id=\"main\" data-width=\"192\" data-height=\"108\" data-duration=\"0.4\"></div><script>hf-seek</script>",
        )
        .unwrap();
        let ren = std::process::Command::new(exe)
            .args([
                "render",
                "-o",
                probe_mp4.to_str().unwrap(),
                sized_scene.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(ren.status.success(), "{}: {:?}", exe.display(), ren);
        let pic = cgsm::measure::picture_in(&probe_mp4, crate::common::bwrap_sandbox()).unwrap();
        assert_eq!(
            (pic.width, pic.height),
            (192, 108),
            "{} misread positional scene after -o",
            exe.display()
        );
    }

    // Invoking `cgsm-hyperframes` with `CGSM_ENGINE=line/engine` must export `CGSM_HYPERFRAMES`
    // cleanly (even without `cgsm-hyperframes` on PATH) and run real adaptation + render checks.
    let hf_tool = env!("CARGO_BIN_EXE_cgsm-hyperframes");
    let clean_path = std::env::var_os("PATH")
        .map(|p| {
            let kept: Vec<_> = std::env::split_paths(&p)
                .filter(|d| !d.join("cgsm-hyperframes").exists())
                .collect();
            std::env::join_paths(kept).unwrap_or_default()
        })
        .unwrap_or_default();
    let run_via_line_engine = |name: &str, plan: serde_json::Value| {
        let plan_file = work.join(format!("{name}-plan.json"));
        let line_out = work.join(format!("{name}-out"));
        std::fs::write(&plan_file, plan.to_string()).unwrap();
        let mut cmd = std::process::Command::new(hf_tool);
        cmd.env("CGSM_ENGINE", &line_engine)
            .env_remove("CGSM_HYPERFRAMES")
            .env("PATH", &clean_path)
            .args([
                "build",
                "--plan",
                plan_file.to_str().unwrap(),
                "--out",
                line_out.to_str().unwrap(),
            ]);
        if !crate::common::bwrap_sandbox() {
            cmd.env("CGSM_SANDBOX", "none");
        }
        (cmd.output().unwrap(), line_out)
    };

    let (unadapted_res, _) = run_via_line_engine(
        "line-no-film-div",
        serde_json::json!({
            "mode": "check",
            "width": 320,
            "height": 180,
            "fps": 30,
            "seconds": 1.0,
            "cadenceStep": 1,
            "quality": "delivery",
            "files": { "index.html": { "text": "<body><p>missing film root</p></body>" } }
        }),
    );
    assert!(
        !unadapted_res.status.success(),
        "expected adaptation failure without <div id=\"film\"> via line/engine"
    );

    let (render_res, render_out) = run_via_line_engine(
        "line-render",
        serde_json::json!({
            "mode": "render",
            "width": 320,
            "height": 180,
            "fps": 24,
            "seconds": 0.5,
            "cadenceStep": 1,
            "quality": "delivery",
            "files": { "index.html": { "text": "<body><div id=\"film\"></div><script>hf-seek</script></body>" } }
        }),
    );
    assert!(
        render_res.status.success(),
        "cgsm-hyperframes via CGSM_ENGINE=line/engine failed: {}",
        String::from_utf8_lossy(&render_res.stderr)
    );
    let rendered_mp4 = render_out.join("film.mp4");
    assert!(rendered_mp4.is_file());
    let line_pic =
        cgsm::measure::picture_in(&rendered_mp4, crate::common::bwrap_sandbox()).unwrap();
    assert_eq!((line_pic.width, line_pic.height), (320, 180));
    assert_eq!(line_pic.rate, "24/1");
    assert_eq!(line_pic.space, "bt709");

    let bad_build = std::process::Command::new(&line_engine)
        .args(["build", "--bogus", "1", "--plan", "p", "--out", "o"])
        .output()
        .unwrap();
    assert_eq!(bad_build.status.code(), Some(2));

    let Some(engine_root) = std::env::var_os("CGSM_ENGINE") else {
        println!(
            "NOT RUN: CGSM_ENGINE is not set, did not compare options.json against real binary"
        );
        return;
    };
    let real_hf =
        std::path::PathBuf::from(engine_root).join("engine/node_modules/.bin/hyperframes");
    if !real_hf.is_file() {
        println!(
            "NOT RUN: {} is not a HyperFrames install",
            real_hf.display()
        );
        return;
    }

    let ver = std::process::Command::new(&real_hf)
        .arg("--version")
        .output()
        .unwrap();
    assert!(ver.status.success());
    assert_eq!(
        String::from_utf8_lossy(&ver.stdout).trim(),
        opts["version"].as_str().unwrap()
    );

    let parse_help_all_flags = |help: &str| -> BTreeSet<String> {
        let mut flags = BTreeSet::new();
        let mut in_options = false;
        for line in help.lines() {
            if line.trim() == "OPTIONS" {
                in_options = true;
                continue;
            }
            if !in_options {
                continue;
            }
            if line.trim() == "Examples:" {
                break;
            }
            let trimmed = line.trim_start();
            if !trimmed.starts_with('-') {
                continue;
            }
            let left = trimmed.split("    ").next().unwrap_or(trimmed);
            for part in left.split(',') {
                let tok = part.trim().split('=').next().unwrap_or("").trim();
                if let Some(long) = tok.strip_prefix("--") {
                    if !long.is_empty() {
                        flags.insert(long.to_owned());
                    }
                } else if let Some(short) = tok.strip_prefix('-')
                    && short.len() == 1
                {
                    flags.insert(short.to_owned());
                }
            }
        }
        flags
    };

    for cmd in ["check", "snapshot", "render"] {
        let help = std::process::Command::new(&real_hf)
            .args([cmd, "--help"])
            .output()
            .unwrap();
        assert!(help.status.success(), "{cmd} --help failed");
        let help_flags = parse_help_all_flags(&String::from_utf8_lossy(&help.stdout));

        let defs = opts["commands"][cmd].as_object().unwrap();
        let mut known_spellings = BTreeSet::new();
        let mut visible_non_camel = BTreeSet::new();
        for meta in defs.values() {
            let is_hidden = meta["hidden"].as_bool().unwrap_or(false);
            for s in meta["spellings"].as_array().unwrap() {
                let name = s.as_str().unwrap().to_owned();
                known_spellings.insert(name.clone());
                if !is_hidden && !name.chars().any(|c| c.is_ascii_uppercase()) {
                    visible_non_camel.insert(name);
                }
            }
        }
        for h in &help_flags {
            let base = h.strip_prefix("no-").unwrap_or(h);
            assert!(
                known_spellings.contains(base),
                "{cmd} --help flag `{h}` missing from options.json"
            );
        }
        for s in &visible_non_camel {
            assert!(
                help_flags.contains(s),
                "options.json {cmd} spelling `{s}` missing from real --help"
            );
        }
    }

    let real_bad = std::process::Command::new(&real_hf)
        .args(["render", "--no-audio", "."])
        .output()
        .unwrap();
    assert_eq!(real_bad.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&real_bad.stderr).contains("Unknown flag: --audio"),
        "{}",
        String::from_utf8_lossy(&real_bad.stderr)
    );
}

#[test]
#[ignore = "requires CGSM_ENGINE pointing at real HyperFrames"]
fn real_tool_makes_smallest_order() {
    assert!(
        std::env::var_os("CGSM_ENGINE").is_some(),
        "set CGSM_ENGINE to the HyperFrames engine root (see docs/CONVENTIONS.md)"
    );
    let raw = std::fs::read(repository("orders/01-headline-card.json")).unwrap();
    let order: cgs::noun::Order = serde_json::from_slice(&raw).unwrap();

    let tools = CliTools::new()
        .with_letter("m")
        .with_program("hyperframes", env!("CARGO_BIN_EXE_cgsm-hyperframes"));
    let world = World::new("real-smallest");
    let outcome = world.run_with_tools(&motion(), &tools, &order).unwrap();
    assert_eq!(outcome.state, OrderState::Made, "{outcome:?}");

    let at = &outcome.creations[0];
    let info = world
        .store
        .info(at.creation, cgs::store::VersionQuery::Version(at.version))
        .unwrap();
    let film = info
        .outputs
        .iter()
        .find(|o| o.role == "film")
        .expect("film output");
    let bytes = world
        .store
        .read_blob(&film.descriptor.digest, 0, None)
        .unwrap();
    let probe_dir = crate::common::dir("real-smallest-probe");
    let path = probe_dir.join("film.mp4");
    std::fs::write(&path, &bytes).unwrap();
    let sandbox = crate::common::bwrap_sandbox();
    let pic = cgsm::measure::picture_in(&path, sandbox).unwrap();
    assert_eq!((pic.width, pic.height), (640, 360));
    assert_eq!(pic.rate, "30/1");
    assert_eq!(pic.frames, 60);
    assert_eq!(pic.space, "bt709");
    assert!(
        !cgsm::measure::has_audio_in(&path, sandbox).unwrap(),
        "expected no audio stream in {}",
        path.display()
    );
}

fn run(
    motion: &Motion,
    tools: &CliTools,
    world: &World,
    order: &cgs::noun::Order,
) -> (OrderState, String, String) {
    let outcome = world.run_with_tools(motion, tools, order).unwrap();
    let digest = outcome
        .creations
        .first()
        .map(|at| {
            let info = world
                .store
                .info(at.creation, cgs::store::VersionQuery::Version(at.version))
                .unwrap();
            info.outputs[0].descriptor.digest.to_string()
        })
        .unwrap_or_default();
    let why = world
        .store
        .rounds(order.order)
        .unwrap()
        .map(|r| format!("{:?}", r.rounds.last().map(|r| &r.verdict)))
        .unwrap_or_default();
    (outcome.state, digest, why)
}
