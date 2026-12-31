//! Sound tests: `sound[].at`, fades longer than what is heard, and loudness leveling on a steady
//! tone, clicks over a tone, and sparse hits over silence.

use cgs::reason::ReasonCode;
use cgs::store::{OrderState, Store};
use cgsm::measure;
use serde_json::json;

use crate::common::{Fault, World, brief, bwrap_sandbox, dir, ffmpeg, order};

#[test]
fn sound_at_places_multiple_hits_and_validates_bounds() {
    let world = World::new("sound-at");
    let tap = world.sound("tap", "sine=frequency=880:duration=0.2");

    // Multiple hits from a single sound entry with fade longer than heard.
    let good = order(
        "motion.film",
        brief(json!({
            "seconds": 4,
            "sound": [{ "role": "tap", "at": [0.2, 1.5, 3.0], "fadeIn": 5.0, "fadeOut": 5.0 }],
            "loudness": -22
        })),
        json!([tap.clone()]),
        None,
    );
    let outcome = world.run(Fault::None, &good).unwrap();
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "{:?}",
        world.store.rounds(good.order)
    );
    let at = outcome.creations[0];
    let recipe = world.store.recipe(at.creation, at.version).unwrap();
    assert!(recipe.rounds[0].made.settings["soundGainDb"].is_f64());

    // Empty `at` and out-of-range `at` are refused.
    for bad_at in [json!([]), json!([-0.1]), json!([4.0]), json!([0.5, 5.0])] {
        let bad = order(
            "motion.film",
            brief(json!({
                "seconds": 4,
                "sound": [{ "role": "tap", "at": bad_at }]
            })),
            json!([tap.clone()]),
            None,
        );
        assert!(world.run(Fault::None, &bad).is_err(), "{bad_at}");
    }
}

#[test]
fn fade_longer_than_heard_is_clamped_cleanly() {
    let d = dir("fade-clamp");
    let src = d.join("short.wav");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:duration=1",
        src.to_str().unwrap(),
    ]);
    let entry: cgsm::program::SoundEntry = serde_json::from_value(json!({
        "role": "music",
        "at": [0.0],
        "fadeIn": 5.0,
        "fadeOut": 5.0
    }))
    .unwrap();
    let mix = d.join("mix.wav");
    cgsm::sound::mix_in(&[(entry, src)], 2.0, &mix, bwrap_sandbox()).unwrap();
    let loud = measure::loudness_in(&mix, bwrap_sandbox()).unwrap();
    assert!(loud.integrated.is_some(), "mix should not be silent");
}

#[test]
fn loudness_steady_tone_reaches_target_and_records_gain() {
    let world = World::new("loud-steady");
    let tone = world.sound("music", "sine=frequency=440:duration=6");
    let ord = order(
        "motion.film",
        brief(json!({
            "seconds": 6,
            "sound": [{ "role": "music" }],
            "loudness": -14
        })),
        json!([tone]),
        None,
    );
    let outcome = world.run(Fault::None, &ord).unwrap();
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "{:?}",
        world.store.rounds(ord.order)
    );
    let at = outcome.creations[0];
    let settings = &world.store.recipe(at.creation, at.version).unwrap().rounds[0]
        .made
        .settings;
    let i = settings["loudness"]["integrated"].as_f64().unwrap();
    let tp = settings["loudness"]["truePeak"].as_f64().unwrap();
    let gain = settings["soundGainDb"].as_f64().unwrap();
    assert!((i + 14.0).abs() <= 1.0, "I={i}");
    assert!(tp <= -1.0, "TP={tp}");
    assert!(gain > 4.0, "expected positive gain, got {gain}");
    assert_eq!(settings["soundKeptPeak"], false);
}

#[test]
fn loudness_clicks_over_tone_reaches_target_within_peak_limit() {
    let world = World::new("loud-clicks");
    let clicks = world.sound(
        "music",
        r"aevalsrc=0.25*sin(2*PI*220*t)+0.55*lt(mod(t\,0.5)\,0.004)*sin(2*PI*4000*t):d=6:s=48000",
    );
    let ord = order(
        "motion.film",
        brief(json!({
            "seconds": 6,
            "sound": [{ "role": "music" }],
            "loudness": -14
        })),
        json!([clicks]),
        None,
    );
    let outcome = world.run(Fault::None, &ord).unwrap();
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "{:?}",
        world.store.rounds(ord.order)
    );
    let at = outcome.creations[0];
    let settings = &world.store.recipe(at.creation, at.version).unwrap().rounds[0]
        .made
        .settings;
    let i = settings["loudness"]["integrated"].as_f64().unwrap();
    let tp = settings["loudness"]["truePeak"].as_f64().unwrap();
    assert!((i + 14.0).abs() <= 1.0, "I={i}");
    assert!(tp <= -1.0, "TP={tp}");
    assert!(settings["soundGainDb"].is_f64());
    assert_eq!(settings["soundKeptPeak"], false);
}

#[test]
fn loudness_sparse_hits_over_silence_keeps_peak_at_high_target_and_passes_at_lower_target() {
    let world = World::new("loud-hits");
    let hits = world.sound(
        "hits",
        r"aevalsrc=0.9*lt(mod(t\,1.0)\,0.005)*sin(2*PI*1000*t):d=6:s=48000",
    );

    // At -14 LUFS the target cannot be reached without the limiter audibly crushing the hits:
    // peak is kept and `m.loudness` reports what it measured.
    let high = order(
        "motion.film",
        brief(json!({
            "seconds": 6,
            "sound": [{ "role": "hits" }],
            "loudness": -14
        })),
        json!([hits.clone()]),
        None,
    );
    let outcome = world.run(Fault::None, &high).unwrap();
    assert_eq!(outcome.state, OrderState::Abandoned);
    assert!(
        outcome
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Loudness),
        "{:?}",
        outcome.reasons
    );
    let rounds = world.store.rounds(high.order).unwrap().unwrap();
    let settings = &rounds.rounds[0].made.settings;
    assert_eq!(settings["soundKeptPeak"], true);
    let tp = settings["loudness"]["truePeak"].as_f64().unwrap();
    assert!(tp <= -1.0, "peak must stay safe: {tp}");
    assert!(settings["soundGainDb"].is_f64());

    // At -22 LUFS the same sparse hits reach the target cleanly.
    let low = order(
        "motion.film",
        brief(json!({
            "seconds": 6,
            "sound": [{ "role": "hits" }],
            "loudness": -22
        })),
        json!([hits]),
        None,
    );
    let ok = world.run(Fault::None, &low).unwrap();
    assert_eq!(
        ok.state,
        OrderState::Made,
        "{:?}",
        world.store.rounds(low.order)
    );
}

#[test]
fn cdsz_attack_release_and_dynamics_shape_rendered_audio() {
    let d = dir("cdsz-shape");
    let src = d.join("tone.wav");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=2",
        "-c:a",
        "pcm_s16le",
        src.to_str().unwrap(),
    ]);

    let entry: cgsm::program::SoundEntry =
        serde_json::from_value(json!({ "role": "m", "at": [0.0] })).unwrap();

    // Swell attack (0.6s) fades initial 0.2s far quieter than immediate attack (0s).
    let mix_imm = d.join("imm.wav");
    let mix_swell = d.join("swell.wav");
    let sandbox = bwrap_sandbox();
    cgsm::sound::mix_with_defaults_in(
        &[(entry.clone(), src.clone())],
        2.0,
        0.0,
        0.0,
        &mix_imm,
        sandbox,
    )
    .unwrap();
    cgsm::sound::mix_with_defaults_in(
        &[(entry.clone(), src.clone())],
        2.0,
        0.6,
        0.0,
        &mix_swell,
        sandbox,
    )
    .unwrap();
    let head_lufs = |wav: &std::path::Path| {
        let cut = wav.with_extension("head.wav");
        ffmpeg(&[
            "-i",
            wav.to_str().unwrap(),
            "-t",
            "0.5",
            cut.to_str().unwrap(),
        ]);
        measure::loudness_in(&cut, sandbox)
            .unwrap()
            .integrated
            .unwrap()
    };
    assert!(
        head_lufs(&mix_swell) + 5.0 < head_lufs(&mix_imm),
        "swell attack must fade early audio"
    );

    // Fade-out release (0.5s) attenuates tail 0.5s vs ring-out (0s).
    let mix_fadeout = d.join("fadeout.wav");
    cgsm::sound::mix_with_defaults_in(&[(entry, src)], 2.0, 0.0, 0.5, &mix_fadeout, sandbox)
        .unwrap();
    let tail_lufs = |wav: &std::path::Path| {
        let cut = wav.with_extension("tail.wav");
        ffmpeg(&[
            "-ss",
            "1.5",
            "-i",
            wav.to_str().unwrap(),
            cut.to_str().unwrap(),
        ]);
        measure::loudness_in(&cut, sandbox)
            .unwrap()
            .integrated
            .unwrap()
    };
    assert!(
        tail_lufs(&mix_fadeout) + 5.0 < tail_lufs(&mix_imm),
        "fade-out release must attenuate tail audio"
    );

    // Dynamics mode `wide` (1.5 dB limit budget) keeps peak on moderate transients whereas
    // `flat` (6.0 dB budget) limits cleanly toward target without `kept_peak`.
    let silent = d.join("silent.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=#111111:s=160x90:r=30:d=2",
        "-pix_fmt",
        "yuv420p",
        "-c:v",
        "libx264",
        silent.to_str().unwrap(),
    ]);
    let dyn_wav = d.join("dyn.wav");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        r"aevalsrc=0.15*sin(2*PI*220*t)+0.55*lt(mod(t\,0.5)\,0.015)*sgn(sin(2*PI*1000*t)):d=2:s=48000",
        "-c:a",
        "pcm_s16le",
        dyn_wav.to_str().unwrap(),
    ]);
    let lufs = measure::loudness_in(&dyn_wav, sandbox).unwrap();
    // Pick a target placing `in_tp - in_i + target = +2.0 dB`: exceeds `wide` (`+0.0 dB` threshold)
    // but stays inside `flat` (`+3.5 dB` threshold).
    let target = lufs.integrated.unwrap() - lufs.true_peak.unwrap() + 2.0;
    let out_wide = d.join("out-wide.mp4");
    let out_flat = d.join("out-flat.mp4");
    let rep_wide = cgsm::sound::join_styled_in(
        &silent,
        Some((&dyn_wav, target)),
        cgsm::style::StereoWidth::Wide,
        cgsm::style::DynamicsMode::Wide,
        &out_wide,
        sandbox,
    )
    .unwrap()
    .unwrap();
    let rep_flat = cgsm::sound::join_styled_in(
        &silent,
        Some((&dyn_wav, target)),
        cgsm::style::StereoWidth::Wide,
        cgsm::style::DynamicsMode::Flat,
        &out_flat,
        sandbox,
    )
    .unwrap()
    .unwrap();
    assert!(
        rep_wide.kept_peak,
        "wide dynamics must keep peak: {rep_wide:?}"
    );
    assert!(
        !rep_flat.kept_peak,
        "flat dynamics must limit without keeping peak: {rep_flat:?}"
    );
    assert!((rep_wide.gain_db - rep_flat.gain_db).abs() > 0.5);
}

#[test]
fn end_to_end_motion_order_honors_cdsz_attack_release_and_dynamics() {
    let world = World::new("cdsz-e2e");
    let sound_door = |toml: &str| {
        let sound_ent = crate::common::entry_from_toml("cdsz", "sound", "cfg", toml);
        crate::common::StaticDoor(json!({
            "contract": 1,
            "query": { "kind": "motion.film" },
            "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
            "layers": [{ "kind": "own", "source": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
            "pieces": [{ "piece": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
            "rules": {},
            "provenance": {},
            "entries": { "sound": sound_ent }
        }))
    };

    let tone1 = world.sound("m", "sine=frequency=440:duration=2");
    let tone2 = world.sound("m", "sine=frequency=440:duration=2");
    let tone3 = world.sound("m", "sine=frequency=440:duration=2");
    let ord_imm = order(
        "motion.film",
        brief(json!({ "seconds": 2, "sound": [{ "role": "m", "at": [0.0] }], "loudness": -14 })),
        json!([tone1]),
        None,
    );
    let ord_swell = order(
        "motion.film",
        brief(json!({ "seconds": 2, "sound": [{ "role": "m", "at": [0.0] }], "loudness": -14 })),
        json!([tone2]),
        None,
    );
    let ord_fade = order(
        "motion.film",
        brief(json!({ "seconds": 2, "sound": [{ "role": "m", "at": [0.0] }], "loudness": -14 })),
        json!([tone3]),
        None,
    );

    let out_imm = world
        .run_with_door(
            &sound_door("contract = 1\nabout = \"imm\"\n[fields]\nattack = \"immediate\"\nrelease = \"ring-out\"\n"),
            &ord_imm,
        )
        .unwrap();
    let out_swell = world
        .run_with_door(
            &sound_door("contract = 1\nabout = \"swell\"\n[fields]\nattack = \"swell\"\nrelease = \"ring-out\"\n"),
            &ord_swell,
        )
        .unwrap();
    let out_fade = world
        .run_with_door(
            &sound_door("contract = 1\nabout = \"fade\"\n[fields]\nattack = \"immediate\"\nrelease = \"fade-out\"\n"),
            &ord_fade,
        )
        .unwrap();
    assert_eq!(out_imm.state, OrderState::Made);
    assert_eq!(out_swell.state, OrderState::Made);
    assert_eq!(out_fade.state, OrderState::Made);

    let d = dir("cdsz-e2e-probe");
    let extract_lufs = |name: &str, out: &cgs::kit::Outcome, args: &[&str]| -> f64 {
        let info = world
            .store
            .info(
                out.creations[0].creation,
                cgs::store::VersionQuery::Version(out.creations[0].version),
            )
            .unwrap();
        let bytes = world
            .store
            .read_blob(&info.outputs[0].descriptor.digest, 0, None)
            .unwrap();
        let mp4 = d.join(format!("{name}.mp4"));
        let wav = d.join(format!("{name}.wav"));
        std::fs::write(&mp4, bytes).unwrap();
        let mut cmd_args = Vec::new();
        cmd_args.extend_from_slice(args);
        cmd_args.extend_from_slice(&["-i", mp4.to_str().unwrap(), wav.to_str().unwrap()]);
        ffmpeg(&cmd_args);
        measure::loudness_in(&wav, bwrap_sandbox())
            .unwrap()
            .integrated
            .unwrap()
    };

    let head_imm = extract_lufs("head-imm", &out_imm, &["-t", "0.5"]);
    let head_swell = extract_lufs("head-swell", &out_swell, &["-t", "0.5"]);
    assert!(
        head_swell + 4.0 < head_imm,
        "end-to-end swell attack must attenuate opening: imm={head_imm}, swell={head_swell}"
    );

    let tail_imm = extract_lufs("tail-imm", &out_imm, &["-ss", "1.5"]);
    let tail_fade = extract_lufs("tail-fade", &out_fade, &["-ss", "1.5"]);
    assert!(
        tail_fade + 4.0 < tail_imm,
        "end-to-end fade-out release must attenuate ending: imm={tail_imm}, fade={tail_fade}"
    );

    // Wide vs Flat dynamics through full `Motion` assembly with distinct sound inputs.
    let spike_expr = r"aevalsrc=0.15*sin(2*PI*220*t)+0.55*lt(mod(t\,0.5)\,0.002)*sgn(sin(2*PI*1000*t)):d=2:s=48000";
    let probe_wav = d.join("probe.wav");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        spike_expr,
        "-ac",
        "2",
        "-c:a",
        "pcm_s16le",
        probe_wav.to_str().unwrap(),
    ]);
    let lufs = measure::loudness_in(&probe_wav, bwrap_sandbox()).unwrap();
    let target =
        ((lufs.integrated.unwrap() - lufs.true_peak.unwrap() + 1.0) * 100.0).round() / 100.0;

    let spike_a = world.sound("hits", spike_expr);
    let spike_b = world.sound("hits", spike_expr);
    let ord_dw = order(
        "motion.film",
        brief(
            json!({ "seconds": 2, "sound": [{ "role": "hits", "at": [0.0] }], "loudness": target }),
        ),
        json!([spike_a]),
        None,
    );
    let ord_df = order(
        "motion.film",
        brief(
            json!({ "seconds": 2, "sound": [{ "role": "hits", "at": [0.0] }], "loudness": target }),
        ),
        json!([spike_b]),
        None,
    );
    let out_dw = world
        .run_with_door(
            &sound_door("contract = 1\nabout = \"wide\"\n[fields]\ndynamics = \"wide\"\n"),
            &ord_dw,
        )
        .unwrap();
    let out_df = world
        .run_with_door(
            &sound_door("contract = 1\nabout = \"flat\"\n[fields]\ndynamics = \"flat\"\n"),
            &ord_df,
        )
        .unwrap();
    // Wide keeps transient peak (leaving integrated loudness short of target -> Abandoned with
    // soundKeptPeak = true), whereas Flat limits within 6 dB and reaches target -> Made with
    // soundKeptPeak = false.
    assert_eq!(out_dw.state, OrderState::Abandoned, "{:?}", out_dw.reasons);
    assert_eq!(out_df.state, OrderState::Made, "{:?}", out_df.reasons);
    let r_dw = &world.store.rounds(ord_dw.order).unwrap().unwrap().rounds[0]
        .made
        .settings;
    let r_df = &world
        .store
        .recipe(out_df.creations[0].creation, out_df.creations[0].version)
        .unwrap()
        .rounds[0]
        .made
        .settings;
    assert_eq!(r_dw["soundKeptPeak"], json!(true), "{r_dw:?}");
    assert_eq!(r_df["soundKeptPeak"], json!(false), "{r_df:?}");
    assert_ne!(r_dw["soundGainDb"], r_df["soundGainDb"]);
}

#[test]
fn wav_loudness_and_stereo_measure_match_cstt_cut_directly() {
    let d = dir("wav-cstt-direct");
    let wav = d.join("stereo.wav");
    let sr = 48_000_u32;
    let frames = sr as usize * 2;
    let mut samples = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let t = i as f64 / f64::from(sr);
        samples.push(0.25 * (2.0 * std::f64::consts::PI * 440.0 * t).sin());
        samples.push(0.0);
    }
    let bytes =
        cstt_cut::wav::encode_bytes(sr, 2, cstt_cut::wav::SampleFormat::Pcm24, &samples).unwrap();
    std::fs::write(&wav, bytes).unwrap();

    let expected = cstt_cut::facts::measure_file(&wav).unwrap();
    let got = measure::loudness_in(&wav, bwrap_sandbox()).unwrap();
    assert!(
        (got.integrated.unwrap() - expected.integrated_lufs.unwrap()).abs() < 1e-6,
        "loudness mismatch: got={got:?}, expected={expected:?}"
    );
    assert!(
        (got.true_peak.unwrap() - expected.true_peak_dbtp.unwrap()).abs() < 1e-6,
        "true peak mismatch: got={got:?}, expected={expected:?}"
    );
    let ratio = measure::stereo_side_to_mid_ratio_in(&wav, bwrap_sandbox())
        .unwrap()
        .expect("hard-panned WAV has stereo side/mid ratio");
    assert!((ratio - 1.0).abs() < 1e-3, "ratio={ratio}");
}

#[test]
fn sample_exact_clamping_handles_odd_wav_lengths_mp3_late_hits_and_24fps_draft_trim() {
    let d = dir("sample-exact");
    let sandbox = bwrap_sandbox();

    // 1. 47,980-frame 48 kHz WAV (0.999583 s) with from=0, at=[0.0], seconds=2.0 must not exceed source end.
    let odd_wav = d.join("odd47980.wav");
    let odd_samples = vec![0.1_f64; 47_980 * 2];
    let encoded =
        cstt_cut::wav::encode_bytes(48_000, 2, cstt_cut::wav::SampleFormat::Pcm16, &odd_samples)
            .unwrap();
    std::fs::write(&odd_wav, encoded).unwrap();
    let entry_odd: cgsm::program::SoundEntry =
        serde_json::from_value(json!({ "role": "m", "at": [0.0] })).unwrap();
    let odd_mix = d.join("odd-mix.wav");
    cgsm::sound::mix_in(&[(entry_odd, odd_wav)], 2.0, &odd_mix, sandbox).unwrap();
    let info_odd = cstt_cut::wav::WavReader::open(&odd_mix)
        .unwrap()
        .info()
        .clone();
    assert_eq!(info_odd.total_frames, 96_000);

    // 2. Non-WAV MP3 whose container duration differs from decoded PCM frames mixes cleanly without exceeding source end.
    let mp3 = d.join("tone.mp3");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=44100:duration=0.999",
        "-c:a",
        "libmp3lame",
        mp3.to_str().unwrap(),
    ]);
    let entry_mp3: cgsm::program::SoundEntry =
        serde_json::from_value(json!({ "role": "m", "at": [0.0] })).unwrap();
    let mp3_mix = d.join("mp3-mix.wav");
    cgsm::sound::mix_in(&[(entry_mp3, mp3)], 2.0, &mp3_mix, sandbox).unwrap();
    let info_mp3 = cstt_cut::wav::WavReader::open(&mp3_mix)
        .unwrap()
        .info()
        .clone();
    assert_eq!(info_mp3.total_frames, 96_000);

    // 3. Late hit `at = 1.9995` on `seconds = 2.0` must stay at exact 96,000 frames (never stretched to 2.001 s).
    let long_wav = d.join("long.wav");
    let long_samples = vec![0.1_f64; 48_000 * 2];
    std::fs::write(
        &long_wav,
        cstt_cut::wav::encode_bytes(48_000, 2, cstt_cut::wav::SampleFormat::Pcm16, &long_samples)
            .unwrap(),
    )
    .unwrap();
    let late_entry: cgsm::program::SoundEntry =
        serde_json::from_value(json!({ "role": "m", "at": [1.9995] })).unwrap();
    let late_mix = d.join("late-mix.wav");
    cgsm::sound::mix_in(&[(late_entry, long_wav.clone())], 2.0, &late_mix, sandbox).unwrap();
    let info_late = cstt_cut::wav::WavReader::open(&late_mix)
        .unwrap()
        .info()
        .clone();
    assert_eq!(
        info_late.total_frames, 96_000,
        "late hit stretched mix duration"
    );

    // 4. `cgsm draft --from 0 --to 0.6666667` on a 24 fps 16-frame film (32,000 samples) must not fail cstt-cut trim.
    let folder = d.join("draft24");
    std::fs::create_dir_all(folder.join("sound")).unwrap();
    for name in ["index.html", "look.css", "scene.js", "words.js"] {
        std::fs::copy(
            crate::common::repository("examples/hello").join(name),
            folder.join(name),
        )
        .unwrap();
    }
    let film = json!({
        "title": "24fps", "alt": { "en": "x" }, "width": 320, "height": 180, "fps": 24,
        "seconds": 0.6666667, "poster": 0.0, "sound": [{ "role": "music" }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    });
    std::fs::write(folder.join("film.json"), film.to_string()).unwrap();
    std::fs::copy(&long_wav, folder.join("sound/music.wav")).unwrap();

    let eng_dir = d.join("eng");
    crate::common::write_stand_in_engine(&eng_dir, None, None);
    let out_mp4 = d.join("draft24.mp4");
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_cgsm"));
    cmd.env("CGSM_ENGINE", &eng_dir)
        .env(
            "CGSM_TOOL_HYPERFRAMES",
            env!("CARGO_BIN_EXE_cgsm-hyperframes"),
        )
        .args([
            "draft",
            folder.to_str().unwrap(),
            "--from",
            "0",
            "--to",
            "0.6666667",
            "--out",
            out_mp4.to_str().unwrap(),
        ]);
    if !sandbox {
        cmd.env("CGSM_SANDBOX", "none");
    }
    let res = cmd.output().unwrap();
    assert!(
        res.status.success(),
        "draft --from 0 --to 0.6666667 failed: {}",
        String::from_utf8_lossy(&res.stderr)
    );
}
