//! Security tests 1 to 7, 9, 11 and 12: our own `bwrap` cage, fixed helpers, no symlinks out or
//! in, 0700 temp folders, format whitelist and sandbox fact recording.

use std::ffi::OsStr;
use std::net::TcpListener;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use cgs::Code;
use cgsm::cage::{self, Cage};
use cgsm::measure::{self, AUDIO_FORMATS};
use cgsm::process::TempDir;
use cgsm::program::Folder;
use serde_json::json;

use crate::common::{bwrap_sandbox, dir, repository, require_cage};

fn sh() -> String {
    cage::helper("sh").unwrap().to_string_lossy().into_owned()
}

/// Security 1: ordinary uid/gid (not 0), and HyperFrames receives `HYPERFRAMES_CHROME_SANDBOX=1`
/// so Chrome must keep its own sandbox.
#[test]
fn security_1_ordinary_identity_and_chrome_sandbox_required() {
    if !require_cage() {
        return;
    }
    let work = TempDir::new("sec1").unwrap();
    let out = Cage::new(work.path(), true)
        .checked(
            &sh(),
            &["-c".to_owned(), "echo $(id -u):$(id -g)".to_owned()],
            Duration::from_secs(10),
        )
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let (uid, gid) = text.trim().split_once(':').unwrap();
    assert_ne!(uid, "0", "cage must not map uid 0: {text}");
    assert_ne!(gid, "0", "cage must not map gid 0: {text}");

    // A stand-in engine binary checks the identity and env `cgsm-hyperframes` passes into the cage.
    let engine_home = dir("sec1-engine");
    crate::common::write_stand_in_engine(
        &engine_home,
        Some(
            r#"if [ "$(id -u)" = 0 ] || [ "$HYPERFRAMES_CHROME_SANDBOX" != 1 ]; then echo '{"ok":false,"runtime":{"findings":[{"severity":"error","code":"sandbox","message":"bad"}]}}'; exit 1; fi
echo '{"ok":true}'"#,
        ),
        None,
    );

    let tool_bin = env!("CARGO_BIN_EXE_cgsm-hyperframes");
    let plan_path = work.path().join("plan.json");
    std::fs::write(
        &plan_path,
        json!({
            "mode": "check",
            "width": 320,
            "height": 180,
            "fps": 30,
            "seconds": 1.0,
            "cadenceStep": 1,
            "quality": "delivery",
            "files": { "index.html": { "text": "<body><div id=\"film\"></div></body>" } }
        })
        .to_string(),
    )
    .unwrap();
    let out_dir = work.path().join("out");
    let status = Command::new(tool_bin)
        .env("CGSM_ENGINE", &engine_home)
        .env_remove("CGSM_SANDBOX")
        .args([
            "build",
            "--plan",
            plan_path.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    let result: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out_dir.join("result.json")).unwrap()).unwrap();
    assert_eq!(result["page"], json!([]));
}

/// Security 2: helpers come only from fixed system folders or `/nix/store/` on `PATH`, and
/// caged code cannot plant a helper in `/usr/bin` or host `~/.cargo/bin`.
#[test]
fn security_2_fixed_helpers_and_no_planting() {
    if !require_cage() {
        return;
    }
    for name in ["bwrap", "ffmpeg", "ffprobe"] {
        let p = cage::helper(name).unwrap();
        assert!(
            cage::HELPER_DIRS.iter().any(|d| p.starts_with(d)) || p.starts_with(cage::NIX_STORE),
            "{name}: {}",
            p.display()
        );
    }
    assert!(cage::helper("../sh").is_err());

    let work = TempDir::new("sec2").unwrap();
    let host_cargo_bin = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .map(|h| h.join(".cargo/bin"));
    let script = format!(
        "mkdir -p \"$HOME/.cargo/bin\" && touch \"$HOME/.cargo/bin/planted\" && \
         (touch /usr/bin/planted 2>/dev/null && echo WRITABLE_USR || echo RO_USR) && \
         (test -d '{}' && echo SAW_HOST_CARGO || echo NO_HOST_CARGO)",
        host_cargo_bin
            .as_deref()
            .unwrap_or(Path::new("/nonexistent"))
            .display()
    );
    let out = Cage::new(work.path(), true)
        .checked(&sh(), &["-c".to_owned(), script], Duration::from_secs(10))
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("RO_USR"), "{said}");
    assert!(said.contains("NO_HOST_CARGO"), "{said}");
    if let Some(cb) = host_cargo_bin {
        assert!(!cb.join("planted").exists());
    }
}

/// Security 3: no host home, no host `/tmp`, no host `/run` (no runtime secrets), and engine folder
/// is read-only.
#[test]
fn security_3_no_host_files_or_writable_engine() {
    if !require_cage() {
        return;
    }
    let work = TempDir::new("sec3-work").unwrap();
    let other_tmp = TempDir::new("sec3-secret").unwrap();
    let canary = other_tmp.path().join("canary.txt");
    std::fs::write(&canary, b"secret-canary").unwrap();

    let engine_dir = TempDir::new("sec3-engine").unwrap();
    std::fs::write(engine_dir.path().join("marker"), b"engine-ok").unwrap();

    let host_home = std::env::var("HOME").unwrap_or_else(|_| "/root".to_owned());
    let uid = rustix::process::getuid().as_raw();
    let script = format!(
        "(test -e '{}' && echo LEAK_TMP || echo NO_TMP)\n\
         (test -e '{host_home}/.ssh' && echo LEAK_SSH || echo NO_SSH)\n\
         (test -e '/run/user/{uid}' && echo LEAK_RUN || echo NO_RUN)\n\
         (cat /engine/marker)\n\
         (echo pwn > /engine/pwn 2>/dev/null && echo ENGINE_RW || echo ENGINE_RO)\n",
        canary.display()
    );
    let out = Cage::new(work.path(), true)
        .ro_bind(engine_dir.path(), "/engine")
        .checked(&sh(), &["-c".to_owned(), script], Duration::from_secs(10))
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("NO_TMP"), "{said}");
    assert!(said.contains("NO_SSH"), "{said}");
    assert!(said.contains("NO_RUN"), "{said}");
    assert!(said.contains("engine-ok"), "{said}");
    assert!(said.contains("ENGINE_RO"), "{said}");
    assert!(!engine_dir.path().join("pwn").exists());
}

/// Security 4: no host sockets (Unix or loopback TCP) and no host devices like `/dev/uinput` or
/// `/dev/dri` (when `card` is false).
#[test]
fn security_4_no_host_sockets_devices_or_network() {
    if !require_cage() {
        return;
    }
    let work = TempDir::new("sec4-work").unwrap();
    let sock_dir = TempDir::new("sec4-sock").unwrap();
    let sock_path = sock_dir.path().join("host.sock");
    let _unix = UnixListener::bind(&sock_path).unwrap();
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = tcp.local_addr().unwrap().port();

    let script = format!(
        "(test -e '{}' && echo LEAK_UNIX || echo NO_UNIX)\n\
         (test -e /run/dbus/system_bus_socket && echo LEAK_DBUS || echo NO_DBUS)\n\
         (test -e /dev/uinput && echo LEAK_UINPUT || echo NO_UINPUT)\n\
         (test -e /dev/dri && echo LEAK_DRI || echo NO_DRI)\n\
         (exec 3<>/dev/tcp/127.0.0.1/{port} 2>/dev/null && echo LEAK_TCP || echo NO_TCP)\n",
        sock_path.display()
    );
    let out = Cage::new(work.path(), true)
        .checked(
            &cage::helper("bash")
                .unwrap_or_else(|_| cage::helper("sh").unwrap())
                .to_string_lossy(),
            &["-c".to_owned(), script],
            Duration::from_secs(10),
        )
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("NO_UNIX"), "{said}");
    assert!(said.contains("NO_DBUS"), "{said}");
    assert!(said.contains("NO_UINPUT"), "{said}");
    assert!(said.contains("NO_DRI"), "{said}");
    assert!(said.contains("NO_TCP"), "{said}");
}

/// Security 5: killing `bwrap` at the time limit ends a `setsid` child inside the cage.
#[test]
fn security_5_killing_bwrap_ends_setsid_child() {
    if !require_cage() {
        return;
    }
    let work = TempDir::new("sec5").unwrap();
    let alive = work.path().join("alive");
    let script = "setsid sh -c 'while :; do echo x >> /work/alive; sleep 0.05; done' >/dev/null 2>&1 & sleep 60";
    let result = Cage::new(work.path(), true).run(
        &sh(),
        &["-c".to_owned(), script.to_owned()],
        Duration::from_secs(2),
    );
    assert!(result.is_err(), "expected time limit refusal");
    let size = || std::fs::metadata(&alive).map(|m| m.len()).unwrap_or(0);
    std::thread::sleep(Duration::from_millis(300));
    let before = size();
    assert!(before > 0, "the caged setsid child never ran");
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(size(), before, "the caged setsid child is still running");
}

/// Security 6: a symlink planted in the cage output directory is never followed when copying out.
#[test]
fn security_6_output_symlink_refused() {
    let work = TempDir::new("sec6").unwrap();
    let dest = dir("sec6-out");
    symlink("/etc/passwd", work.path().join("film.mp4")).unwrap();
    symlink("/etc", work.path().join("stills")).unwrap();

    let out_film = dest.join("film.mp4");
    assert!(cage::copy_out(work.path(), Path::new("film.mp4"), &out_film).is_err());
    assert!(!out_film.exists());

    let out_still = dest.join("passwd");
    assert!(cage::copy_out(work.path(), Path::new("stills/passwd"), &out_still).is_err());
    assert!(!out_still.exists());
}

/// Security 7: every file read from a program folder is refused when it or a parent folder is a
/// symlink (`film.json`, `words.js`, `design.js`, `sound/`, `sound/<role>.<ext>`, program files).
#[test]
fn security_7_program_folder_symlinks_refused() {
    let make_base = |name: &str| {
        let folder = dir(name);
        for f in [
            "film.json",
            "index.html",
            "look.css",
            "scene.js",
            "words.js",
        ] {
            std::fs::copy(repository("examples/hello").join(f), folder.join(f)).unwrap();
        }
        folder
    };

    // film.json symlink
    let f1 = make_base("sec7-film");
    std::fs::remove_file(f1.join("film.json")).unwrap();
    symlink("/etc/passwd", f1.join("film.json")).unwrap();
    assert!(Folder::read(&f1).is_err());

    // words.js symlink
    let f2 = make_base("sec7-words");
    std::fs::remove_file(f2.join("words.js")).unwrap();
    symlink("/etc/passwd", f2.join("words.js")).unwrap();
    assert!(Folder::read(&f2).is_err());

    let cgsm_bin = env!("CARGO_BIN_EXE_cgsm");
    let eng_dir = dir("sec7-eng");
    crate::common::write_stand_in_engine(&eng_dir, None, None);

    let run_cli = |args: &[&str]| {
        let mut cmd = Command::new(cgsm_bin);
        cmd.env("CGSM_ENGINE", &eng_dir)
            .env(
                "CGSM_TOOL_HYPERFRAMES",
                env!("CARGO_BIN_EXE_cgsm-hyperframes"),
            )
            .args(args);
        if !bwrap_sandbox() {
            cmd.env("CGSM_SANDBOX", "none");
        }
        let res = cmd.output().unwrap();
        (
            res.status.code().unwrap_or(1) as u8,
            String::from_utf8_lossy(&res.stderr).into_owned(),
        )
    };

    // Baseline without symlinks passes `check`.
    let base_ok = make_base("sec7-ok");
    let (code_ok, err_ok) = run_cli(&["check", base_ok.to_str().unwrap()]);
    assert_eq!(code_ok, 0, "baseline check should pass: {err_ok}");

    // design.js symlink
    let f3 = make_base("sec7-design");
    symlink("/etc/passwd", f3.join("design.js")).unwrap();
    let folder = Folder::read(&f3).unwrap();
    assert!(folder.design_js().is_err());
    let (code_design, err_design) = run_cli(&["check", f3.to_str().unwrap()]);
    assert_eq!(code_design, 1);
    assert!(
        err_design.contains("/problems/invalid")
            && err_design.contains("links are not part of a program"),
        "expected invalid symlink refusal on design.js, got: {err_design}"
    );

    // assets symlink directory
    let f4 = make_base("sec7-dir");
    symlink("/etc", f4.join("assets")).unwrap();
    assert!(Folder::read(&f4).is_err());

    // sound/ symlink directory and sound/music.wav symlink
    let run_draft = |folder: &Path| {
        let out_mp4 = dir("sec7-draft-out").join("draft.mp4");
        run_cli(&[
            "draft",
            folder.to_str().unwrap(),
            "--out",
            out_mp4.to_str().unwrap(),
        ])
    };

    let f5 = make_base("sec7-sound-dir");
    let film_with_sound = json!({
        "title": "Hello", "alt": { "en": "x" }, "width": 320, "height": 180,
        "fps": 30, "seconds": 2, "poster": 1, "sound": [{ "role": "music" }]
    });
    std::fs::write(f5.join("film.json"), film_with_sound.to_string()).unwrap();
    let real_sound = dir("sec7-real-sound");
    crate::common::ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=duration=2",
        real_sound.join("music.wav").to_str().unwrap(),
    ]);
    symlink(&real_sound, f5.join("sound")).unwrap();
    let (code_sound_dir, err_sound_dir) = run_draft(&f5);
    assert_eq!(code_sound_dir, 1, "sound/ symlink must be refused");
    assert!(
        err_sound_dir.contains("/problems/invalid")
            && err_sound_dir.contains("links are not part of a program"),
        "expected invalid symlink refusal on sound/, got: {err_sound_dir}"
    );

    let f6 = make_base("sec7-sound-file");
    std::fs::write(f6.join("film.json"), film_with_sound.to_string()).unwrap();
    std::fs::create_dir(f6.join("sound")).unwrap();
    symlink(real_sound.join("music.wav"), f6.join("sound/music.wav")).unwrap();
    let (code_sound_file, err_sound_file) = run_draft(&f6);
    assert_eq!(
        code_sound_file, 1,
        "sound/music.wav symlink must be refused"
    );
    assert!(
        err_sound_file.contains("/problems/invalid")
            && err_sound_file.contains("links are not part of a program"),
        "expected invalid symlink refusal on sound/music.wav, got: {err_sound_file}"
    );
}

#[test]
fn hyperframes_refuses_symlinks_on_env_and_plan_and_uncaged_stays_in_process_group() {
    let d = dir("hf-sec");
    let target = d.join("real-engine.sh");
    std::fs::write(
        &target,
        "#!/bin/sh\necho '{\"name\":\"hyperframes\",\"version\":\"1\"}'\n",
    )
    .unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
    let engine_link = d.join("engine-link");
    symlink(&target, &engine_link).unwrap();

    let tool_bin = env!("CARGO_BIN_EXE_cgsm-hyperframes");
    let res = Command::new(tool_bin)
        .env("CGSM_ENGINE", &engine_link)
        .arg("facts")
        .output()
        .unwrap();
    assert!(!res.status.success(), "symlink CGSM_ENGINE must be refused");
    let err = String::from_utf8_lossy(&res.stderr);
    assert!(err.contains("link"), "expected symlink refusal, got: {err}");

    let real_plan = d.join("real-plan.json");
    std::fs::write(
        &real_plan,
        json!({
            "mode": "check",
            "width": 320, "height": 180, "fps": 30, "seconds": 1.0,
            "cadenceStep": 1, "quality": "delivery",
            "files": { "index.html": { "text": "<div id=\"film\"></div>" } }
        })
        .to_string(),
    )
    .unwrap();
    let plan_link = d.join("plan-link.json");
    symlink(&real_plan, &plan_link).unwrap();
    let res_plan = Command::new(tool_bin)
        .env("CGSM_ENGINE", &target)
        .args([
            "build",
            "--plan",
            plan_link.to_str().unwrap(),
            "--out",
            d.join("out").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!res_plan.status.success(), "symlink --plan must be refused");
    let err_plan = String::from_utf8_lossy(&res_plan.stderr);
    assert!(
        err_plan.contains("link"),
        "expected symlink refusal, got: {err_plan}"
    );

    // Child started via `process::run` stays in parent's process group so killing the group reaps it.
    let parent_pgid = rustix::process::getpgrp().as_raw_nonzero().get();
    let out = cgsm::process::run(
        Command::new("sh").args([
            "-c",
            r#"read line < /proc/$$/stat; rest="${line#*) }"; set -- $rest; echo "$3""#,
        ]),
        Duration::from_secs(5),
    )
    .unwrap();
    assert!(out.status.success(), "{}", out.tail());
    let child_pgid: i32 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
    assert_eq!(
        child_pgid, parent_pgid,
        "child process escaped parent process group ({child_pgid} != {parent_pgid})"
    );

    // Symlinked browser directory or package.json pointing outside CGSM_ENGINE must be refused by `facts`.
    let outside = dir("hf-outside");
    std::fs::write(outside.join("pkg.json"), r#"{"version":"9.9.9"}"#).unwrap();
    std::fs::create_dir_all(outside.join("b/v/l")).unwrap();
    std::fs::write(outside.join("b/v/l/chrome-headless-shell"), b"stub").unwrap();

    // Case A: symlinked browser/chrome-headless-shell dir
    let eng_b = d.join("eng-bad-browser");
    std::fs::create_dir_all(eng_b.join("engine/node_modules/hyperframes")).unwrap();
    std::fs::create_dir_all(eng_b.join("browser")).unwrap();
    std::fs::write(
        eng_b.join("engine/node_modules/hyperframes/package.json"),
        r#"{"version":"0.10.78"}"#,
    )
    .unwrap();
    symlink(
        outside.join("b"),
        eng_b.join("browser/chrome-headless-shell"),
    )
    .unwrap();
    let bad_b = Command::new(tool_bin)
        .env("CGSM_ENGINE", &eng_b)
        .arg("facts")
        .output()
        .unwrap();
    assert!(
        !bad_b.status.success(),
        "symlink browser dir must be refused by facts"
    );

    // Case B: symlinked engine/node_modules/hyperframes/package.json
    let eng_p = d.join("eng-bad-pkg");
    std::fs::create_dir_all(eng_p.join("engine/node_modules/hyperframes")).unwrap();
    std::fs::create_dir_all(eng_p.join("browser/chrome-headless-shell/linux-1.0/linux64")).unwrap();
    std::fs::write(
        eng_p.join("browser/chrome-headless-shell/linux-1.0/linux64/chrome-headless-shell"),
        b"stub",
    )
    .unwrap();
    symlink(
        outside.join("pkg.json"),
        eng_p.join("engine/node_modules/hyperframes/package.json"),
    )
    .unwrap();
    let bad_p = Command::new(tool_bin)
        .env("CGSM_ENGINE", &eng_p)
        .arg("facts")
        .output()
        .unwrap();
    assert!(
        !bad_p.status.success(),
        "symlink package.json must be refused by facts"
    );
}

/// Security 9: temporary folders are mode 0700 with random names.
#[test]
fn security_9_tempdir_mode_0700_and_random() {
    let a = TempDir::new("perm").unwrap();
    let b = TempDir::new("perm").unwrap();
    let mode_a = std::fs::symlink_metadata(a.path())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode_a, 0o700, "temp dir mode {mode_a:o} != 0700");
    assert_ne!(a.path(), b.path());
    let name = a.path().file_name().unwrap().to_string_lossy();
    assert!(
        name.starts_with("cgsm-perm-") && name.len() == "cgsm-perm-".len() + 32,
        "{name}"
    );
}

/// Security 11: ffmpeg/ffprobe run caged with `-format_whitelist` and refuse a playlist.
#[test]
fn security_11_format_whitelist_refuses_playlist() {
    let d = dir("sec11");
    let playlist = d.join("evil.m3u8");
    std::fs::write(
        &playlist,
        "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1.0,\n/etc/passwd\n#EXT-X-ENDLIST\n",
    )
    .unwrap();
    let err = measure::ffprobe_in(
        &playlist,
        AUDIO_FORMATS,
        &["-show_entries", "format=format_name"],
        bwrap_sandbox(),
    )
    .unwrap_err();
    assert!(
        err.reason.contains("failed ("),
        "expected ffprobe to run and refuse playlist, got: {err}"
    );
}

/// Security 12: `CGSM_SANDBOX=none` is recorded in `ToolFacts`.
#[test]
fn security_12_sandbox_recorded_in_engine_facts() {
    let home = dir("sec12");
    let pkg = home.join("engine/node_modules/hyperframes");
    let browser = home.join("browser/chrome-headless-shell/linux-150.0/linux64");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::create_dir_all(&browser).unwrap();
    std::fs::write(pkg.join("package.json"), r#"{"version":"0.10.78"}"#).unwrap();
    std::fs::write(browser.join("chrome-headless-shell"), b"stub").unwrap();

    let tool_bin = env!("CARGO_BIN_EXE_cgsm-hyperframes");
    let caged_out = Command::new(tool_bin)
        .env("CGSM_ENGINE", &home)
        .env_remove("CGSM_SANDBOX")
        .arg("facts")
        .output()
        .unwrap();
    assert!(caged_out.status.success());
    let caged: serde_json::Value = serde_json::from_slice(&caged_out.stdout).unwrap();
    assert_eq!(caged["sandbox"], "bwrap");

    let uncaged_out = Command::new(tool_bin)
        .env("CGSM_ENGINE", &home)
        .env("CGSM_SANDBOX", "none")
        .arg("facts")
        .output()
        .unwrap();
    assert!(uncaged_out.status.success());
    let uncaged: serde_json::Value = serde_json::from_slice(&uncaged_out.stdout).unwrap();
    assert_eq!(uncaged["sandbox"], "none");
}

#[test]
fn security_2_helpers_allow_nix_store_on_path_and_refuse_writable_path() {
    for name in ["ffmpeg", "ffprobe"] {
        let p = cage::helper(name).unwrap();
        assert!(
            cage::HELPER_DIRS.iter().any(|d| p.starts_with(d)) || p.starts_with("/nix/store"),
            "{name}: {}",
            p.display()
        );
    }
    assert!(cage::helper("../sh").is_err());
    assert!(cage::helper("").is_err());

    // A planted `ffmpeg` in a writable folder on PATH is refused.
    let planted_dir = dir("sec2-planted");
    let planted = planted_dir.join("ffmpeg");
    std::fs::write(&planted, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&planted, std::fs::Permissions::from_mode(0o755)).unwrap();
    let err = cage::helper_in("ffmpeg", &[], Some(planted_dir.as_os_str())).unwrap_err();
    assert_eq!(err.code, Code::Unavailable, "{err}");

    // A symlink in a writable folder to a non-/nix/store binary is also refused.
    let link_dir = dir("sec2-link-nonnix");
    symlink(&planted, link_dir.join("ffmpeg")).unwrap();
    let err = cage::helper_in("ffmpeg", &[], Some(link_dir.as_os_str())).unwrap_err();
    assert_eq!(err.code, Code::Unavailable, "{err}");

    // A non-executable file named `ffmpeg` on PATH is skipped like POSIX PATH lookup.
    let nonexec_dir = dir("sec2-nonexec");
    std::fs::write(nonexec_dir.join("ffmpeg"), "not executable").unwrap();
    std::fs::set_permissions(
        nonexec_dir.join("ffmpeg"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    let err = cage::helper_in("ffmpeg", &[], Some(nonexec_dir.as_os_str())).unwrap_err();
    assert!(
        err.reason.contains("missing"),
        "non-executable file should be skipped as missing, got: {err}"
    );

    // If /nix/store exists, test canonical /nix/store/ resolution, multicall symlink preservation
    // (`true -> coreutils`), planted shadowing refusal, and caged execution.
    let mut nix_true = None;
    if Path::new("/nix/store").is_dir() {
        // Prefer a multicall symlink (`bin/true -> coreutils`) when available in /nix/store.
        let mut fallback = None;
        for entry in std::fs::read_dir("/nix/store")
            .into_iter()
            .flatten()
            .flatten()
        {
            let cand = entry.path().join("bin/true");
            if let Ok(meta) = std::fs::symlink_metadata(&cand) {
                if meta.file_type().is_symlink() && cand.is_file() {
                    fallback = Some(cand);
                    break;
                }
                if fallback.is_none() && cand.is_file() {
                    fallback = Some(cand);
                }
            }
        }
        if let Some(target) = fallback {
            let nix_link_dir = dir("sec2-link-nix");
            symlink(&target, nix_link_dir.join("true")).unwrap();
            let got = cage::helper_in("true", &[], Some(nix_link_dir.as_os_str())).unwrap();
            assert!(got.starts_with("/nix/store"), "{}", got.display());
            assert_eq!(
                got.file_name(),
                Some(OsStr::new("true")),
                "multicall symlink name must be preserved: {}",
                got.display()
            );

            // A planted `true` prepended before a valid /nix/store entry must be refused, not skipped.
            let planted_true = planted_dir.join("true");
            std::fs::write(&planted_true, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&planted_true, std::fs::Permissions::from_mode(0o755))
                .unwrap();
            let shadowed_path = std::env::join_paths([&planted_dir, &nix_link_dir]).unwrap();
            let err = cage::helper_in("true", &[], Some(&shadowed_path)).unwrap_err();
            assert_eq!(err.code, Code::Unavailable, "{err}");
            assert!(
                err.reason.contains(&planted_true.display().to_string()),
                "expected refusal citing planted path, got: {err}"
            );

            nix_true = Some(got);
        } else {
            println!("NOT RUN: no bin/true in /nix/store to test /nix/store PATH resolution");
        }
    } else {
        println!("NOT RUN: /nix/store is absent");
    }

    if let Some(got) = nix_true
        && require_cage()
    {
        let work = TempDir::new("sec2-nix").unwrap();
        Cage::new(work.path(), true)
            .checked(&got.to_string_lossy(), &[], Duration::from_secs(10))
            .unwrap();
    }
}

#[test]
fn no_uncaged_fallback_without_switch() {
    if std::env::var_os("CGSM_SANDBOX").is_none() {
        assert!(cage::sandbox_enabled());
    }
    let err = cage::helper_in("bwrap", &[], Some(OsStr::new(""))).unwrap_err();
    assert_eq!(err.code, Code::Unavailable, "{err}");

    let work = TempDir::new("nocage-cmd").unwrap();
    let empty_dir = dir("nocage-empty");
    let err = Cage::new(work.path(), true)
        .command_in(
            "sh",
            &["-c".to_owned(), "true".to_owned()],
            &[empty_dir.to_str().unwrap()],
            Some(empty_dir.as_os_str()),
        )
        .unwrap_err();
    assert_eq!(err.code, Code::Unavailable, "{err}");

    if !bwrap_sandbox() {
        let err = measure::ffmpeg_version_in(true).unwrap_err();
        assert_eq!(err.code, Code::Unavailable, "{err}");
        assert!(!measure::ffmpeg_version_in(false).unwrap().is_empty());

        let bin = env!("CARGO_BIN_EXE_cgsm");
        let engine_home = dir("nocage-engine");
        crate::common::write_stand_in_engine(&engine_home, None, None);

        let hello = repository("examples/hello");
        let blocked = Command::new(bin)
            .env("CGSM_ENGINE", &engine_home)
            .env_remove("CGSM_SANDBOX")
            .args(["check", hello.to_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(
            blocked.status.code(),
            Some(1),
            "{}",
            String::from_utf8_lossy(&blocked.stderr)
        );
        let blocked_err = String::from_utf8_lossy(&blocked.stderr);
        assert!(
            blocked_err.contains("unavailable"),
            "expected unavailable refusal without CGSM_SANDBOX=none, got: {blocked_err}"
        );

        let allowed = Command::new(bin)
            .env("CGSM_ENGINE", &engine_home)
            .env("CGSM_SANDBOX", "none")
            .args(["check", hello.to_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(
            allowed.status.code(),
            Some(0),
            "expected success with CGSM_SANDBOX=none, got:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&allowed.stdout),
            String::from_utf8_lossy(&allowed.stderr)
        );
    }
}
