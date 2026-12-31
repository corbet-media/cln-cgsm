//! The rules of a scene, the program folder, the adapter's page and the time limit.

use std::collections::BTreeMap;
use std::process::Command;
use std::time::{Duration, Instant};

use cgs::kit::Generator;
use cgs::process;
use cgsm::generator::Motion;
use cgsm::program::{self, Folder};
use cgsm::rules;
use serde_json::json;

use crate::common::{dir, repository};

fn scan(name: &str, text: &str) -> Vec<String> {
    let mut files = BTreeMap::from([(name.to_owned(), text.as_bytes().to_vec())]);
    files.insert(
        "film.js".to_owned(),
        b"window.film = { seek(t) {} };".to_vec(),
    );
    rules::check(&files)
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn what_a_scene_may_not_do_is_found_with_file_and_line() {
    for bad in [
        "const a = Math.random();",
        "const d = new Date();",
        "Date.now()",
        "setTimeout(f, 1)",
        "const x = window.setInterval;",
        "requestAnimationFrame(draw)",
        "performance.now()",
        "el.style.transition = 'all 1s'",
        "el.animate([], 1)",
        "fetch('a.json')",
        "new WebSocket(u)",
        "const u = 'https://example.com/x.png'",
        "const u = '//cdn.example.com/x.js'",
        "const s = `a ${Math.random()} b`",
    ] {
        let found = scan("x.js", &format!("// line one\n{bad}"));
        assert_eq!(found.len(), 1, "{bad}: {found:?}");
        assert!(found[0].starts_with("x.js:2:"), "{found:?}");
    }
    for bad in [
        ".a { transition: all 1s }",
        ".a { -webkit-animation-name: x }",
        "@keyframes x { from { left: 0 } }",
        ".a { background: url(https://example.com/a.png) }",
    ] {
        assert!(!scan("x.css", bad).is_empty(), "{bad}");
    }
    for bad in [
        "<p style=\"transition: 1s\">",
        "<img src=\"https://example.com/a.png\">",
        "<script>Math.random()</script>",
        "<style>div{animation:x 1s}</style>",
        "<svg><animate attributeName=\"x\"/></svg>",
        "<body onload=\"setTimeout(f)\">",
    ] {
        assert!(!scan("x.html", bad).is_empty(), "{bad}");
    }
}

#[test]
fn comments_words_and_look_alikes_are_no_findings() {
    for fine in [
        "// Math.random and Date are not used\n/* setTimeout */",
        "const label = 'Date of the animation';",
        "const re = /['\"]/g; const half = a / 2 / b;",
        "card.dataset.Date = 1; obj.random(); anim.animate = 2;",
        "const ns = 'http://www.w3.org/2000/svg';",
    ] {
        assert_eq!(scan("x.js", fine), Vec::<String>::new(), "{fine}");
    }
    assert!(
        scan(
            "x.css",
            "/* animation: x */ .animation:hover { color: red }"
        )
        .is_empty()
    );
    assert!(
        scan(
            "x.html",
            "<p>Date: an animation</p><!-- <script>Date.now()</script> -->"
        )
        .is_empty()
    );
    assert!(scan("x.html", "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>").is_empty());
}

#[test]
fn a_program_without_seek_is_found() {
    let files = BTreeMap::from([("index.html".to_owned(), b"<div id=\"film\"></div>".to_vec())]);
    assert_eq!(rules::check(&files).len(), 1);
}

#[test]
fn the_folder_is_read_without_links_and_reserved_names() {
    let folder = Folder::read(&repository("examples/hello")).unwrap();
    assert_eq!(
        folder.files.keys().collect::<Vec<_>>(),
        ["index.html", "look.css", "scene.js"]
    );
    assert_eq!(rules::check(&folder.files), []);
    let brief = folder.brief().unwrap();
    assert_eq!(program::program_files(&brief).unwrap(), folder.files);

    let linked = dir("linked");
    for name in ["film.json", "index.html", "words.js"] {
        std::fs::copy(repository("examples/hello").join(name), linked.join(name)).unwrap();
    }
    std::os::unix::fs::symlink("/etc/passwd", linked.join("notes.txt")).unwrap();
    assert!(Folder::read(&linked).is_err());

    for bad in [
        "../x",
        "/x",
        "a/../b",
        ".hidden",
        "a//b",
        "a\\b",
        "words.js",
        "sound/a.wav",
        "",
    ] {
        assert!(program::check_path(bad).is_err(), "{bad:?}");
    }
    program::check_path("assets/fonts/a.otf").unwrap();
}

#[test]
fn words_are_data() {
    let words = program::parse_words("// a\n// b\nwindow.WORDS = { \"a\": \"x;\" };\n").unwrap();
    assert_eq!(words["a"], json!("x;"));
    assert_eq!(
        program::parse_words(&program::words_js(&words)).unwrap(),
        words
    );
    for bad in [
        "const WORDS = {}",
        "window.WORDS = { a: 1 }",
        "window.WORDS = {}; alert(1)",
    ] {
        assert!(program::parse_words(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_adapter_adds_what_the_engine_wants() {
    let d = dir("adapter-tool");
    let engine_home = d.join("engine-home");
    // Stub hyperframes CLI validates options against 0.10.78 and checks adapted HTML + hf-seek.
    crate::common::write_stand_in_engine(
        &engine_home,
        Some(
            r#"html=$(cat "$HF_SCENE/index.html")
case "$html" in
  *'data-composition-id="main"'*'data-fps="30"'*'hf-seek'*) echo '{"ok":true}' ;;
  *) echo '{"ok":false,"lint":{"findings":[{"severity":"error","code":"unadapted","message":"missing attributes"}]}}'; exit 1 ;;
esac"#,
        ),
        None,
    );

    let tool_bin = env!("CARGO_BIN_EXE_cgsm-hyperframes");
    let plan_ok = d.join("plan-ok.json");
    std::fs::write(
        &plan_ok,
        json!({
            "mode": "check",
            "width": 640,
            "height": 360,
            "fps": 30,
            "seconds": 2.5,
            "cadenceStep": 1,
            "quality": "delivery",
            "files": {
                "index.html": { "text": "<body><div class=\"a\" id=\"film\"><p></p></div></body>" }
            }
        })
        .to_string(),
    )
    .unwrap();
    let out_dir = d.join("out-ok");
    let mut cmd = Command::new(tool_bin);
    cmd.env("CGSM_ENGINE", &engine_home).args([
        "build",
        "--plan",
        plan_ok.to_str().unwrap(),
        "--out",
        out_dir.to_str().unwrap(),
    ]);
    if crate::common::cage_supported().is_err() {
        cmd.env("CGSM_SANDBOX", "none");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let res: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out_dir.join("result.json")).unwrap()).unwrap();
    assert_eq!(res["page"], json!([]));

    // Missing `<div id="film">` fails adaptation cleanly.
    let plan_bad = d.join("plan-bad.json");
    std::fs::write(
        &plan_bad,
        json!({
            "mode": "check",
            "width": 640,
            "height": 360,
            "fps": 30,
            "seconds": 2.5,
            "cadenceStep": 1,
            "quality": "delivery",
            "files": { "index.html": { "text": "<body></body>" } }
        })
        .to_string(),
    )
    .unwrap();
    let mut bad_cmd = Command::new(tool_bin);
    bad_cmd.env("CGSM_ENGINE", &engine_home).args([
        "build",
        "--plan",
        plan_bad.to_str().unwrap(),
        "--out",
        d.join("out-bad").to_str().unwrap(),
    ]);
    if crate::common::cage_supported().is_err() {
        bad_cmd.env("CGSM_SANDBOX", "none");
    }
    assert!(!bad_cmd.output().unwrap().status.success());
}

#[test]
fn cgsm_hyperframes_exercises_stills_draft_span_audio_strip_and_format_checks() {
    let tool_bin = env!("CARGO_BIN_EXE_cgsm-hyperframes");
    let d = dir("hf-modes");
    let eng_ok = d.join("eng-ok");
    crate::common::write_stand_in_engine(
        &eng_ok,
        None,
        Some(
            r#"
case "$*" in
  *"--quality draft"*--start\ 0.5\ --end\ 1.5*|*"--start 0.5 --end 1.5"*--quality\ draft*)
    ;;
  *)
    if [ -n "$HF_START" ]; then
      printf 'missing expected --quality draft --start 0.5 --end 1.5: %s\n' "$*" >&2
      exit 2
    fi
    ;;
esac
dur=2
if [ -n "$HF_START" ] && [ -n "$HF_END" ]; then
  dur=$(awk -v s="$HF_START" -v e="$HF_END" 'BEGIN { d = e - s; printf "%.3f", d }')
fi
mkdir -p "$(dirname "$HF_OUT")"
# Include an audio stream so `cgsm-hyperframes` must detect and strip it via `has_audio_in`.
"$HF_FFMPEG" -hide_banner -nostdin -y -v error \
  -f lavfi -i "testsrc2=size=320x180:rate=${HF_FPS%%/*}:duration=${dur}" \
  -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=${dur}" \
  -vf "setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p" \
  -c:v libx264 -preset ultrafast -color_range tv -color_primaries bt709 -color_trc bt709 -colorspace bt709 \
  -c:a aac -threads 1 "$HF_OUT"
"#,
        ),
    );

    let run_build = |eng: &std::path::Path,
                     name: &str,
                     plan: serde_json::Value|
     -> (std::process::Output, std::path::PathBuf) {
        let p = d.join(format!("{name}-plan.json"));
        let out_dir = d.join(format!("{name}-out"));
        std::fs::write(&p, plan.to_string()).unwrap();
        let mut cmd = Command::new(tool_bin);
        cmd.env("CGSM_ENGINE", eng).args([
            "build",
            "--plan",
            p.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ]);
        if !crate::common::bwrap_sandbox() {
            cmd.env("CGSM_SANDBOX", "none");
        }
        (cmd.output().unwrap(), out_dir)
    };

    // 1. Stills mode normalizes `-0.0` -> `at-0s.png` alongside `at-1.25s.png`.
    let (out_stills, stills_dir) = run_build(
        &eng_ok,
        "stills",
        json!({
            "mode": "stills",
            "width": 320,
            "height": 180,
            "fps": 30,
            "seconds": 2.0,
            "cadenceStep": 1,
            "quality": "delivery",
            "at": [-0.0, 1.25],
            "files": { "index.html": { "text": "<body><div id=\"film\"></div></body>" } }
        }),
    );
    assert!(
        out_stills.status.success(),
        "{}",
        String::from_utf8_lossy(&out_stills.stderr)
    );
    assert!(stills_dir.join("at-0s.png").is_file());
    assert!(stills_dir.join("at-1.25s.png").is_file());

    // 2. Draft + span strips the injected audio stream cleanly and verifies BT.709 video.
    let (out_draft, draft_dir) = run_build(
        &eng_ok,
        "draft-span",
        json!({
            "mode": "render",
            "width": 320,
            "height": 180,
            "fps": 30,
            "seconds": 2.0,
            "cadenceStep": 1,
            "quality": "draft",
            "span": [0.5, 1.5],
            "files": { "index.html": { "text": "<body><div id=\"film\"></div></body>" } }
        }),
    );
    assert!(
        out_draft.status.success(),
        "{}",
        String::from_utf8_lossy(&out_draft.stderr)
    );
    let film = draft_dir.join("film.mp4");
    let sandbox = crate::common::bwrap_sandbox();
    assert!(!cgsm::measure::has_audio_in(&film, sandbox).unwrap());
    let pic = cgsm::measure::picture_in(&film, sandbox).unwrap();
    assert_eq!((pic.width, pic.height, pic.frames), (320, 180, 30));
    assert_eq!(pic.space, "bt709");

    // 3. Wrong geometry or missing BT.709 color tags from engine must be refused.
    let eng_bad = d.join("eng-bad-fmt");
    crate::common::write_stand_in_engine(
        &eng_bad,
        None,
        Some(
            r#"
mkdir -p "$(dirname "$HF_OUT")"
"$HF_FFMPEG" -hide_banner -nostdin -y -v error -f lavfi -i "testsrc2=size=160x90:rate=24:duration=1" -pix_fmt yuv420p -c:v libx264 -preset ultrafast -threads 1 "$HF_OUT"
"#,
        ),
    );
    let (out_bad, _) = run_build(
        &eng_bad,
        "bad-fmt",
        json!({
            "mode": "render",
            "width": 320,
            "height": 180,
            "fps": 30,
            "seconds": 1.0,
            "cadenceStep": 1,
            "quality": "delivery",
            "files": { "index.html": { "text": "<body><div id=\"film\"></div></body>" } }
        }),
    );
    assert!(!out_bad.status.success());
    let err = String::from_utf8_lossy(&out_bad.stderr);
    assert!(
        err.contains("unavailable") && err.contains("unexpected format"),
        "expected unexpected format refusal, got: {err}"
    );
}

/// Whether the process of this pid file is gone (a zombie waits only for its reaper).
fn gone(pid_file: &std::path::Path) -> bool {
    let pid = std::fs::read_to_string(pid_file).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim())).unwrap_or_default();
    stat.is_empty() || stat.contains(") Z ")
}

#[test]
fn a_program_that_hangs_is_stopped_with_its_children() {
    let started = Instant::now();
    let pid_file = dir("hang").join("pid");
    // `setsid`: a child that left the process group, as `bwrap` and browsers do.
    let script = format!(
        "setsid sh -c 'echo $$ > {}; exec sleep 60' & sleep 60",
        pid_file.display()
    );
    let refusal = process::run(
        Command::new("sh").args(["-c", &script]),
        Duration::from_secs(1),
    )
    .err()
    .unwrap();
    assert!(refusal.reason.contains("did not end"), "{refusal}");
    assert!(started.elapsed() < Duration::from_secs(30));
    assert!(gone(&pid_file));
}

#[test]
fn a_helper_left_behind_does_not_outlive_the_call() {
    let pid_file = dir("leftover").join("pid");
    let script = format!(
        "setsid sh -c 'echo $$ > {}; exec sleep 60' >/dev/null 2>&1 & sleep 0.3",
        pid_file.display()
    );
    process::checked(
        Command::new("sh").args(["-c", &script]),
        Duration::from_secs(20),
    )
    .unwrap();
    assert!(gone(&pid_file));
}

#[test]
fn the_committed_schema_is_the_brief() {
    let path = repository("schema/motion.film.brief.json");
    let text = serde_json::to_string_pretty(&program::brief_schema()).unwrap() + "\n";
    if std::env::var_os("CGSM_WRITE_SCHEMA").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        text,
        "CGSM_WRITE_SCHEMA=1 writes it"
    );
    let validator = jsonschema::validator_for(&program::brief_schema()).unwrap();
    let brief = serde_json::to_value(
        Folder::read(&repository("examples/hello"))
            .unwrap()
            .brief()
            .unwrap(),
    )
    .unwrap();
    assert!(validator.is_valid(&brief));
}

#[test]
fn generator_exposes_mistakes_list() {
    let body = Motion::new()
        .mistakes()
        .unwrap()
        .expect("mistakes() must return skill/mistakes.md");
    assert!(body.contains("what goes wrong"));
    assert!(body.contains("how to spot it"));
    assert!(body.contains("what to do"));
}

#[test]
fn folder_brief_validates_rights() {
    let d = dir("blank-rights");
    std::fs::write(
        d.join("film.json"),
        r#"{"title":"T","alt":{"en":"A"},"width":320,"height":180,"fps":30,"seconds":1,"poster":0,"rights":{"holder":"","license":"","territories":[],"audience":""}}"#,
    )
    .unwrap();
    std::fs::write(d.join("index.html"), "<body><div id=\"film\"></div></body>").unwrap();
    std::fs::write(d.join("words.js"), "window.WORDS = {};\n").unwrap();
    let folder = Folder::read(&d).unwrap();
    assert!(
        folder.brief().is_err(),
        "Folder::brief() must reject blank BriefRights"
    );
}
