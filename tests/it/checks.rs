//! Every check against a finished film that must fail it, and one that passes.

use std::collections::BTreeMap;

use cgs::kit::{Finding, Generator, Made, MadeCaption, MadeOutput};
use cgs::noun::{By, Rights};
use cgs::store::{OrderState, Store};
use serde_json::{Map, Value, json};

use crate::common::{
    StaticDoor, World, brief, bwrap_sandbox, dir, entry_from_toml, ffmpeg, motion, order, test_film,
};

/// Runs one check on a film file for a brief.
fn check(
    id: &str,
    over: Value,
    film: Option<&std::path::Path>,
    captions: &str,
    settings: Value,
) -> Finding {
    let order = order("motion.film", brief(over), json!([]), None);
    let made = Made {
        outputs: film
            .map(|path| MadeOutput {
                role: "film".to_owned(),
                bytes: std::fs::read(path).unwrap(),
                media_type: "video/mp4".to_owned(),
                pixels: None,
                duration_ms: None,
            })
            .into_iter()
            .collect(),
        alt: BTreeMap::new(),
        captions: (!captions.is_empty())
            .then(|| MadeCaption {
                language: "en".to_owned(),
                bytes: captions.as_bytes().to_vec(),
            })
            .into_iter()
            .collect(),
        language: None,
        rights: Rights {
            holder: "t".to_owned(),
            license: "t".to_owned(),
            territories: Vec::new(),
            audience: "general".to_owned(),
            third_party: Vec::new(),
        },
        people: Vec::new(),
        settings: settings.as_object().cloned().unwrap_or_else(Map::new),
        prompt: None,
        seed: None,
        by: By::CODE,
        used_fields: BTreeMap::new(),
        not_followed: Vec::new(),
        adjustments: Vec::new(),
        check_results: Vec::new(),
        marks: Vec::new(),
    };
    cgsm::checks::evaluate_in(
        id,
        &order,
        &BTreeMap::new(),
        &[],
        false,
        &made,
        bwrap_sandbox(),
    )
}

fn eval(
    id: &str,
    order: &cgs::noun::Order,
    entries: &BTreeMap<String, cgs::descriptions::EntryView>,
    words: &[cgs::noun::PersonNote],
    rough: bool,
    made: &Made,
) -> Finding {
    cgsm::checks::evaluate_in(id, order, entries, words, rough, made, bwrap_sandbox())
}

fn fails(finding: Finding) -> bool {
    matches!(finding, Finding::Fail { .. })
        || matches!(finding, Finding::Faults(ref f) if !f.is_empty())
}

#[test]
fn rules_and_page_read_the_notes_of_the_round() {
    let none = json!({ "rules": [], "page": [] });
    let some = json!({
        "rules": [{ "file": "a.js", "line": 3, "message": "a timer" }],
        "page": [{ "area": "layout", "code": "overflow", "message": "out" }]
    });
    for id in ["m.rules", "m.page"] {
        assert_eq!(check(id, json!({}), None, "", none.clone()), Finding::Pass);
        assert!(fails(check(id, json!({}), None, "", some.clone())));
        // Nothing noted is not a pass.
        assert!(fails(check(id, json!({}), None, "", json!({}))));
    }
}

#[test]
fn picture_duration_and_empty_look_at_the_film() {
    let dir = dir("picture");
    let good = dir.join("good.mp4");
    test_film(&good, 320, 180, 30, 2.0, false);
    let small = dir.join("small.mp4");
    test_film(&small, 160, 90, 30, 2.0, false);
    let slow = dir.join("slow.mp4");
    test_film(&slow, 320, 180, 25, 2.0, false);
    let untagged = dir.join("untagged.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=320x180:rate=30:duration=2",
        "-pix_fmt",
        "yuv420p",
        untagged.to_str().unwrap(),
    ]);
    let short = dir.join("short.mp4");
    test_film(&short, 320, 180, 30, 1.9, false);
    let empty = dir.join("empty.mp4");
    test_film(&empty, 320, 180, 30, 2.0, true);
    let on = |id, film: &std::path::Path| check(id, json!({}), Some(film), "", json!({}));
    for id in ["m.picture", "m.duration", "m.empty"] {
        assert_eq!(on(id, &good), Finding::Pass, "{id}");
        assert!(
            fails(check(id, json!({}), None, "", json!({}))),
            "{id} without a film"
        );
    }
    assert!(fails(on("m.picture", &small)));
    assert!(fails(on("m.picture", &slow)));
    assert!(fails(on("m.picture", &untagged)));
    assert!(fails(on("m.duration", &short)));
    assert!(fails(on("m.empty", &empty)));
}

#[test]
fn loudness_and_silence_listen_to_the_film() {
    let dir = dir("loudness");
    let with = |name: &str, filter: &str| {
        let path = dir.join(name);
        ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x180:rate=30:duration=2",
            "-f",
            "lavfi",
            "-i",
            filter,
            "-shortest",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:a",
            "aac",
            path.to_str().unwrap(),
        ]);
        path
    };
    // A full-scale sine is about -3 LUFS; ffmpeg's `sine` is at 1/8, about -21 LUFS.
    let quiet = with("quiet.mp4", "sine=frequency=997:duration=2,volume=-20dB");
    let right = with("right.mp4", "sine=frequency=997:duration=2,volume=7dB");
    let loud = with("loud.mp4", "sine=frequency=997:duration=2,volume=17dB");
    let silent = with("silent.mp4", "anullsrc=duration=2");
    let mute = dir.join("mute.mp4");
    test_film(&mute, 320, 180, 30, 2.0, false);
    let sound = json!({ "sound": [{ "role": "music" }] });
    let on = |id, film: &std::path::Path| check(id, sound.clone(), Some(film), "", json!({}));
    assert_eq!(on("m.loudness", &right), Finding::Pass);
    assert!(fails(on("m.loudness", &quiet)));
    assert!(fails(on("m.loudness", &loud)));
    assert_eq!(on("m.silence", &right), Finding::Pass);
    assert!(fails(on("m.silence", &silent)));
    assert!(fails(on("m.silence", &mute)));
    // Without ordered sound there is nothing to hear.
    assert_eq!(
        check("m.silence", json!({}), Some(&mute), "", json!({})),
        Finding::Pass
    );
}

#[test]
fn captions_are_webvtt_inside_the_film() {
    let on = |text: &str| check("m.captions", json!({}), None, text, json!({}));
    assert_eq!(
        on("WEBVTT\n\nNOTE x\n\n1\n00:00.000 --> 00:01.000 align:left\nHello\n"),
        Finding::Pass
    );
    for bad in [
        "00:00.000 --> 00:01.000\nno header\n",
        "WEBVTT\n",
        "WEBVTT\n\n00:01.000 --> 00:00.500\nbackwards\n",
        "WEBVTT\n\n00:00.000 --> 00:02.500\ntoo long\n",
        "WEBVTT\n\n00:00.000 --> 00:01.000\n",
        "WEBVTT\n\n0:00 --> 0:01\nbad times\n",
    ] {
        assert!(fails(on(bad)), "{bad:?}");
    }
}

#[test]
fn flicker_and_frame_jump_catch_one_frame_defects_and_pass_clean_films() {
    let d = dir("flicker-jump");
    let clean = d.join("clean.mp4");
    test_film(&clean, 320, 180, 30, 2.0, false);

    // Inject a 1-frame bright white flash at frame 20 (t = 20/30..21/30).
    let flash = d.join("flash.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=320x180:rate=30:duration=2",
        "-vf",
        "drawbox=c=white:t=fill:enable='eq(n\\,20)',setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-color_primaries",
        "bt709",
        "-color_trc",
        "bt709",
        "-colorspace",
        "bt709",
        flash.to_str().unwrap(),
    ]);

    assert_eq!(
        check("m.flicker", json!({}), Some(&clean), "", json!({})),
        Finding::Pass
    );
    assert_eq!(
        check("m.frame_jump", json!({}), Some(&clean), "", json!({})),
        Finding::Pass
    );
    assert!(fails(check(
        "m.flicker",
        json!({}),
        Some(&flash),
        "",
        json!({})
    )));
    assert!(fails(check(
        "m.frame_jump",
        json!({}),
        Some(&flash),
        "",
        json!({})
    )));
}

#[test]
fn cadence_aspect_canvas_width_and_stereo_width_answer_cdsq() {
    let decl = motion().declaration();
    let answered: Vec<_> = decl
        .checks
        .iter()
        .flat_map(|c| {
            c.answers
                .iter()
                .map(|a| (a.category.as_str(), a.field.as_str(), a.measure.as_deref()))
        })
        .collect();
    assert!(answered.contains(&("motion", "whole", Some("video.encoded_stream"))));
    assert!(answered.contains(&("motion", "whole", Some("video.flicker"))));
    assert!(answered.contains(&("motion", "whole", Some("video.frame_jump"))));
    assert!(answered.contains(&("motion", "cadence", Some("video.cadence"))));
    assert!(answered.contains(&("graphic", "aspect", Some("image.aspect"))));
    assert!(answered.contains(&("graphic", "canvas-width", Some("layout.canvas_width"))));
    assert!(answered.contains(&("sound", "stereo-width", Some("audio.stereo_width"))));

    let d = dir("cdsq-checks");
    let ones_film = d.join("ones.mp4");
    test_film(&ones_film, 320, 180, 30, 2.0, false);

    let twos_film = d.join("twos.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=320x180:rate=30:duration=2",
        "-vf",
        "fps=15,fps=30,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        twos_film.to_str().unwrap(),
    ]);

    let world = World::new("cdsq-run");
    let motion = entry_from_toml(
        "cdsm",
        "motion",
        "twos-entry",
        "contract = 1\nabout = \"twos\"\n[fields]\ncadence = \"twos\"\n",
    );
    let graphic = entry_from_toml(
        "cdsg",
        "graphic",
        "hd",
        "contract = 1\nabout = \"16:9\"\n[fields]\ncanvas-width = 320\naspect = \"16:9\"\n",
    );
    let sound_ent = entry_from_toml(
        "cdsz",
        "sound",
        "mono-s",
        "contract = 1\nabout = \"mono\"\n[fields]\nstereo-width = \"mono\"\n",
    );
    let mut entries = Map::new();
    entries.insert("motion".to_owned(), motion);
    entries.insert("graphic".to_owned(), graphic);
    entries.insert("sound".to_owned(), sound_ent);
    let door = StaticDoor(json!({
        "contract": 1,
        "query": { "kind": "motion.film" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [{ "kind": "own", "source": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
        "pieces": [{ "piece": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
        "rules": {},
        "provenance": {},
        "entries": entries
    }));

    // Create a stereo tone with different L and R channels, ordered with stereo-width = "mono":
    // cgsm collapses L/R to mono and m.stereo_width passes!
    let stereo_src = world.sound(
        "music",
        "aevalsrc=0.3*sin(2*PI*440*t)|0.3*sin(2*PI*660*t):d=2:s=48000",
    );
    let ord = order(
        "motion.film",
        brief(json!({ "sound": [{ "role": "music" }], "loudness": -14 })),
        json!([stereo_src]),
        None,
    );
    let out = world.run_with_door(&door, &ord).unwrap();
    assert_eq!(
        out.state,
        OrderState::Made,
        "{:?}",
        world.store.rounds(ord.order)
    );

    // Checking `ones_film` against `cadence = "twos"` must fail `m.cadence`.
    let twos_view = crate::common::entry_view_from_toml(
        "cdsm",
        "motion",
        "twos-entry",
        "contract = 1\nabout = \"twos\"\n[fields]\ncadence = \"twos\"\n",
    );
    let ev_map = BTreeMap::from([("motion".to_owned(), twos_view)]);
    let empty_order = order("motion.film", brief(json!({})), json!([]), None);
    let made_ones = Made {
        outputs: vec![MadeOutput {
            role: "film".to_owned(),
            bytes: std::fs::read(&ones_film).unwrap(),
            media_type: "video/mp4".to_owned(),
            pixels: None,
            duration_ms: None,
        }],
        alt: BTreeMap::new(),
        captions: Vec::new(),
        language: None,
        rights: Rights {
            holder: "t".to_owned(),
            license: "t".to_owned(),
            territories: Vec::new(),
            audience: "general".to_owned(),
            third_party: Vec::new(),
        },
        people: Vec::new(),
        settings: Map::new(),
        prompt: None,
        seed: None,
        by: By::CODE,
        used_fields: BTreeMap::new(),
        not_followed: Vec::new(),
        adjustments: Vec::new(),
        check_results: Vec::new(),
        marks: Vec::new(),
    };
    let made_twos = Made {
        outputs: vec![MadeOutput {
            role: "film".to_owned(),
            bytes: std::fs::read(&twos_film).unwrap(),
            media_type: "video/mp4".to_owned(),
            pixels: None,
            duration_ms: None,
        }],
        ..made_ones.clone()
    };
    assert!(fails(eval(
        "m.cadence",
        &empty_order,
        &ev_map,
        &[],
        false,
        &made_ones
    )));
    assert_eq!(
        eval("m.cadence", &empty_order, &ev_map, &[], false, &made_twos),
        Finding::Pass
    );
}

fn is_unproven(f: &Finding) -> bool {
    matches!(f, Finding::Unproven { .. })
}

#[test]
fn cadence_ones_fours_and_short_or_static_clips_behave_strictly() {
    let d = dir("cadence-strict");
    let ones_entry = crate::common::entry_view_from_toml(
        "cdsm",
        "motion",
        "ones-entry",
        "contract = 1\nabout = \"ones\"\n[fields]\ncadence = \"ones\"\n",
    );
    let twos_entry = crate::common::entry_view_from_toml(
        "cdsm",
        "motion",
        "twos-entry",
        "contract = 1\nabout = \"twos\"\n[fields]\ncadence = \"twos\"\n",
    );
    let ev_ones = BTreeMap::from([("motion".to_owned(), ones_entry)]);
    let ev_twos = BTreeMap::from([("motion".to_owned(), twos_entry)]);
    let ord = order("motion.film", brief(json!({})), json!([]), None);

    let make_from = |path: &std::path::Path| Made {
        outputs: vec![MadeOutput {
            role: "film".to_owned(),
            bytes: std::fs::read(path).unwrap(),
            media_type: "video/mp4".to_owned(),
            pixels: None,
            duration_ms: None,
        }],
        alt: BTreeMap::new(),
        captions: Vec::new(),
        language: None,
        rights: Rights {
            holder: "t".to_owned(),
            license: "t".to_owned(),
            territories: Vec::new(),
            audience: "general".to_owned(),
            third_party: Vec::new(),
        },
        people: Vec::new(),
        settings: Map::new(),
        prompt: None,
        seed: None,
        by: By::CODE,
        used_fields: BTreeMap::new(),
        not_followed: Vec::new(),
        adjustments: Vec::new(),
        check_results: Vec::new(),
        marks: Vec::new(),
    };

    let twos_film = d.join("twos.mp4");
    crate::common::test_film_cadence(&twos_film, 160, 90, 30, 2.0, false, 2);
    let fours_film = d.join("fours.mp4");
    crate::common::test_film_cadence(&fours_film, 160, 90, 30, 2.0, false, 4);

    // Ordering `ones` must FAIL on a stepped `twos` or `fours` film.
    assert!(fails(eval(
        "m.cadence",
        &ord,
        &ev_ones,
        &[],
        false,
        &make_from(&twos_film)
    )));
    // Ordering `twos` must FAIL on a `fours` film (exact step cadence, not merely <= cadence_step).
    assert!(fails(eval(
        "m.cadence",
        &ord,
        &ev_twos,
        &[],
        false,
        &make_from(&fours_film)
    )));

    // Static film -> m.cadence returns Unproven (not Pass).
    let static_film = d.join("static.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=blue:size=160x90:rate=30:duration=2",
        "-vf",
        "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        static_film.to_str().unwrap(),
    ]);
    assert!(is_unproven(&eval(
        "m.cadence",
        &ord,
        &ev_twos,
        &[],
        false,
        &make_from(&static_film)
    )));

    // Very short clip (2 frames) -> m.flicker, m.frame_jump, and m.cadence return Unproven.
    let tiny = d.join("tiny.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=160x90:rate=30:duration=0.07",
        "-vf",
        "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p",
        "-frames:v",
        "2",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        tiny.to_str().unwrap(),
    ]);
    let tiny_made = make_from(&tiny);
    for id in ["m.flicker", "m.frame_jump", "m.cadence"] {
        assert!(
            is_unproven(&eval(id, &ord, &ev_twos, &[], false, &tiny_made)),
            "{id} should be Unproven on 2-frame clip"
        );
    }
}

#[test]
fn aspect_canvas_stereo_picture_optional_sound_and_entry_checks_fail_and_unproven() {
    let d = dir("strict-checks");

    let film_4_3 = d.join("4x3.mp4");
    test_film(&film_4_3, 240, 180, 30, 1.0, false);
    let film_16_9_small = d.join("160.mp4");
    test_film(&film_16_9_small, 160, 90, 30, 1.0, false);

    let pc_range = d.join("untagged.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=#224466:s=320x180:r=30:d=1",
        "-pix_fmt",
        "yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        pc_range.to_str().unwrap(),
    ]);
    let pc_pic = cgsm::measure::picture_in(&pc_range, bwrap_sandbox()).unwrap();
    assert_eq!(pc_pic.pixel_format, "yuv420p");
    assert_ne!(pc_pic.range, "tv");

    // Non-uniform PTS (skipped frames on a 30fps stream).
    let bad_pts = d.join("bad_pts.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=320x180:rate=30:duration=1",
        "-vf",
        "setpts='if(eq(N\\,10)\\,PTS+2048\\,PTS)',setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p",
        "-fps_mode",
        "passthrough",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        bad_pts.to_str().unwrap(),
    ]);

    let make_from = |path: &std::path::Path, has_sound: Option<bool>| {
        let mut settings = Map::new();
        if let Some(hs) = has_sound {
            settings.insert("hasSound".to_owned(), json!(hs));
        }
        Made {
            outputs: vec![MadeOutput {
                role: "film".to_owned(),
                bytes: std::fs::read(path).unwrap(),
                media_type: "video/mp4".to_owned(),
                pixels: None,
                duration_ms: None,
            }],
            alt: BTreeMap::new(),
            captions: Vec::new(),
            language: None,
            rights: Rights {
                holder: "t".to_owned(),
                license: "t".to_owned(),
                territories: Vec::new(),
                audience: "general".to_owned(),
                third_party: Vec::new(),
            },
            people: Vec::new(),
            settings,
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields: BTreeMap::new(),
            not_followed: Vec::new(),
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks: Vec::new(),
        }
    };

    // m.picture rejects non-tv range (pc/yuvj420p) and non-uniform PTS spacing.
    assert!(fails(check(
        "m.picture",
        json!({}),
        Some(&pc_range),
        "",
        json!({})
    )));
    assert!(fails(check(
        "m.picture",
        json!({}),
        Some(&bad_pts),
        "",
        json!({})
    )));

    // m.aspect & m.canvas_width: fail when mismatched & derived; Unproven when brief overrides.
    let g_view = crate::common::entry_view_from_toml(
        "cdsg",
        "graphic",
        "hd",
        "contract = 1\nabout = \"hd\"\n[fields]\ncanvas-width = 320\naspect = \"16:9\"\n",
    );
    let ev_g = BTreeMap::from([("graphic".to_owned(), g_view)]);
    let mut b_derived = brief(json!({ "seconds": 1.0, "poster": 0.5 }));
    b_derived.remove("width");
    b_derived.remove("height");
    let ord_derived = order("motion.film", b_derived, json!([]), None);
    assert!(fails(eval(
        "m.aspect",
        &ord_derived,
        &ev_g,
        &[],
        false,
        &make_from(&film_4_3, None)
    )));
    assert!(fails(eval(
        "m.canvas_width",
        &ord_derived,
        &ev_g,
        &[],
        false,
        &make_from(&film_16_9_small, None)
    )));

    let ord_override = order(
        "motion.film",
        brief(json!({ "width": 240, "height": 180, "seconds": 1.0, "poster": 0.5 })),
        json!([]),
        None,
    );
    let m_4_3 = make_from(&film_4_3, None);
    assert!(is_unproven(&eval(
        "m.aspect",
        &ord_override,
        &ev_g,
        &[],
        false,
        &m_4_3
    )));
    assert!(is_unproven(&eval(
        "m.canvas_width",
        &ord_override,
        &ev_g,
        &[],
        false,
        &m_4_3
    )));

    // m.stereo_width: wide ordered must FAIL pure mono MP4; wide + "mono audio" words enforces mono!
    let mono_mp4 = d.join("mono.mp4");
    let stereo_mp4 = d.join("stereo.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=160x90:rate=30:duration=1",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=1",
        "-ac",
        "2",
        "-shortest",
        mono_mp4.to_str().unwrap(),
    ]);
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=160x90:rate=30:duration=1",
        "-f",
        "lavfi",
        "-i",
        "aevalsrc=0.3*sin(2*PI*440*t)|0.3*sin(2*PI*660*t):d=1:s=48000",
        "-shortest",
        stereo_mp4.to_str().unwrap(),
    ]);

    let s_wide = BTreeMap::from([(
        "sound".to_owned(),
        crate::common::entry_view_from_toml(
            "cdsz",
            "sound",
            "wide",
            "contract = 1\nabout = \"wide\"\n[fields]\nstereo-width = \"wide\"\n",
        ),
    )]);
    let s_mono = BTreeMap::from([(
        "sound".to_owned(),
        crate::common::entry_view_from_toml(
            "cdsz",
            "sound",
            "mono",
            "contract = 1\nabout = \"mono\"\n[fields]\nstereo-width = \"mono\"\n",
        ),
    )]);
    let ord_with_sound = order(
        "motion.film",
        brief(json!({ "sound": [{ "role": "m" }], "seconds": 1.0, "poster": 0.5 })),
        json!([]),
        None,
    );
    assert!(fails(eval(
        "m.stereo_width",
        &ord_with_sound,
        &s_wide,
        &[],
        false,
        &make_from(&mono_mp4, Some(true))
    )));
    assert!(fails(eval(
        "m.stereo_width",
        &ord_with_sound,
        &s_mono,
        &[],
        false,
        &make_from(&stereo_mp4, Some(true))
    )));
    let mono_word: cgs::noun::PersonNote = serde_json::from_value(json!({
        "at": "2027-01-01T00:00:00Z",
        "kind": "order",
        "text": "mono audio"
    }))
    .unwrap();
    assert!(fails(eval(
        "m.stereo_width",
        &ord_with_sound,
        &s_wide,
        &[mono_word],
        false,
        &make_from(&stereo_mp4, Some(true))
    )));

    // Absent optional audio part (`hasSound: false`) passes m.silence / m.loudness.
    let ord_opt_part = order(
        "motion.film",
        brief(json!({
            "seconds": 1.0,
            "poster": 0.5,
            "parts": [{ "role": "vo", "kind": "audio.voiceover", "optional": true }]
        })),
        json!([]),
        None,
    );
    assert_eq!(
        eval(
            "m.silence",
            &ord_opt_part,
            &BTreeMap::new(),
            &[],
            false,
            &make_from(&film_16_9_small, Some(false))
        ),
        Finding::Pass
    );

    // End-to-end `evaluate_offered_entry_checks` via real `cdsq/checks/sound.toml` (Pass, Fail, Unproven).
    let cdsq_dir = dir("cdsq-sound");
    std::fs::create_dir_all(cdsq_dir.join("checks")).unwrap();
    std::fs::write(
        cdsq_dir.join("checks/sound.toml"),
        "contract = 1\ncategory = \"sound\"\n[[check]]\nfield = \"loudness\"\nwho = \"code\"\nhow = \"Run ITU-R BS.1770 / EBU R 128 gated integrated loudness metering via cgsq measure.\"\nmeasure = \"audio.loudness\"\ntool = \"cgsq measure\"\nkept = \"Measured integratedLufs is within +/-0.5 LU of the entry's LUFS target.\"\nreason = \"loudness\"\n",
    )
    .unwrap();
    let world_ec = World::new("ec-loudness");
    let sound_ent_ec = crate::common::entry_from_toml(
        "cdsz",
        "sound",
        "loud-ec",
        "contract = 1\nabout = \"ec\"\n[fields]\nloudness = -14.0\n",
    );
    let door_ec = StaticDoor(json!({
        "contract": 1,
        "query": { "kind": "motion.film" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [{ "kind": "own", "source": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
        "pieces": [{ "piece": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
        "rules": {},
        "provenance": {},
        "entries": { "sound": sound_ent_ec }
    }));
    let wav_ec = world_ec.sound("music", "sine=frequency=440:duration=2");
    let ord_ec = order(
        "motion.film",
        brief(json!({ "sound": [{ "role": "music" }], "loudness": -14 })),
        json!([wav_ec]),
        None,
    );
    let out_ec = world_ec
        .run_with_door_and_cdsq(&motion(), &door_ec, &cdsq_dir, &ord_ec)
        .unwrap();
    assert_eq!(out_ec.state, OrderState::Made, "{:?}", out_ec.reasons);
    let chain_ec = world_ec
        .store
        .chain_of(out_ec.creations[0].creation, out_ec.creations[0].version)
        .unwrap()
        .unwrap();
    let ec_passed = chain_ec
        .step
        .iter()
        .filter_map(|s| match s {
            cgs::chain::Step::Check { checks, .. } => Some(checks),
            _ => None,
        })
        .flatten()
        .find(|c| c.check == "cdsq.sound.loudness")
        .expect("cdsq.sound.loudness must be recorded in chain step checks");
    assert_eq!(
        ec_passed.status,
        Some(cgs::reason::CheckStatus::Passed),
        "{ec_passed:?}"
    );

    // Sparse hits fail peak-limited loudness target and record failing cdsq.sound.loudness reason.
    let ord_ec_fail = order(
        "motion.film",
        brief(json!({ "sound": [{ "role": "music" }], "loudness": -14 })),
        json!([world_ec.sound(
            "music",
            r"aevalsrc=0.9*lt(mod(t\,1.0)\,0.005)*sin(2*PI*1000*t):d=2:s=48000",
        )]),
        None,
    );
    let out_ec_fail = world_ec
        .run_with_door_and_cdsq(&motion(), &door_ec, &cdsq_dir, &ord_ec_fail)
        .unwrap();
    assert_eq!(out_ec_fail.state, OrderState::Abandoned);
    let rounds_fail = world_ec.store.rounds(ord_ec_fail.order).unwrap().unwrap();
    assert!(
        rounds_fail.rounds[0].verdict.reasons.iter().any(
            |r| r.check == "cdsq.sound.loudness" && r.code == cgs::reason::ReasonCode::Loudness
        ),
        "expected failing cdsq.sound.loudness verdict reason, got: {:?}",
        rounds_fail.rounds[0].verdict.reasons
    );

    // Film without audio leaves cdsq.sound.loudness Unproven and records it in chain checks.
    let ord_ec_silent = order("motion.film", brief(json!({})), json!([]), None);
    let out_ec_silent = world_ec
        .run_with_door_and_cdsq(&motion(), &door_ec, &cdsq_dir, &ord_ec_silent)
        .unwrap();
    assert_eq!(
        out_ec_silent.state,
        OrderState::Made,
        "{:?}",
        out_ec_silent.reasons
    );
    let chain_silent = world_ec
        .store
        .chain_of(
            out_ec_silent.creations[0].creation,
            out_ec_silent.creations[0].version,
        )
        .unwrap()
        .unwrap();
    let ec_unproven = chain_silent
        .step
        .iter()
        .filter_map(|s| match s {
            cgs::chain::Step::Check { checks, .. } => Some(checks),
            _ => None,
        })
        .flatten()
        .find(|c| c.check == "cdsq.sound.loudness")
        .expect("cdsq.sound.loudness must be recorded in chain step checks when silent");
    assert_eq!(
        ec_unproven.status,
        Some(cgs::reason::CheckStatus::Unproven),
        "{ec_unproven:?}"
    );
    assert!(
        chain_silent
            .unproven_checks
            .iter()
            .any(|u| u.check == "cdsq.sound.loudness"),
        "{:?}",
        chain_silent.unproven_checks
    );
}

#[test]
fn tone_checks_inspect_brief_words_scope_language_tag_and_respect_tool_less_far() {
    use cgs::tools::{ToolBuilt, ToolCatalog, ToolFacts};

    // 1. `brief.words` (`window.WORDS`) with `!!` fails `m.exclamation_marks` when tone says `never`.
    let tone_bangs = BTreeMap::from([(
        "tone".to_owned(),
        crate::common::entry_view_from_toml(
            "cdst",
            "tone",
            "no-bangs",
            "contract = 1\nabout = \"no bangs\"\n[fields]\nexclamation-marks = \"never\"\n",
        ),
    )]);
    let mut ord_words = order(
        "motion.film",
        brief(json!({
            "words": { "headline": "Ship now!!", "nested": ["Still loud!"] }
        })),
        json!([]),
        None,
    );
    ord_words.rough = true;
    ord_words
        .entries
        .insert("tone".to_owned(), "no-bangs".to_owned());
    let dummy_made = cgs::kit::Made {
        outputs: Vec::new(),
        alt: BTreeMap::new(),
        captions: Vec::new(),
        language: None,
        rights: cgs::noun::Rights {
            holder: "House".to_owned(),
            license: "CC-BY-4.0".to_owned(),
            territories: vec!["001".to_owned()],
            audience: "general".to_owned(),
            third_party: Vec::new(),
        },
        people: Vec::new(),
        settings: serde_json::Map::new(),
        prompt: None,
        seed: None,
        by: cgs::noun::By::CODE,
        used_fields: BTreeMap::new(),
        not_followed: Vec::new(),
        adjustments: Vec::new(),
        check_results: Vec::new(),
        marks: Vec::new(),
    };
    assert!(
        fails(eval(
            "m.exclamation_marks",
            &ord_words,
            &tone_bangs,
            &[],
            true,
            &dummy_made
        )),
        "m.exclamation_marks must catch bangs inside brief.words"
    );

    // 2. Multi-language `alt` (`de-CH` + `de-DE`) with `order.language = "de-CH"` must NOT fail `m.language_tag` on `de-DE` `Straße`.
    let mut ord_de = order(
        "motion.film",
        brief(json!({
            "title": "Fahrt",
            "alt": { "de-CH": "Eine Strasse in Zürich.", "de-DE": "Eine Straße in Berlin." }
        })),
        json!([]),
        None,
    );
    ord_de.rough = true;
    ord_de.language = Some("de-CH".to_owned());
    let finding = eval(
        "m.language_tag",
        &ord_de,
        &BTreeMap::new(),
        &[],
        true,
        &dummy_made,
    );
    assert!(
        !fails(finding.clone()),
        "de-CH order.language must not fail m.language_tag on sibling de-DE track: {finding:?}"
    );

    // 3. Second tool declaring `[uses.less_far] "motion.cadence"` keeps `m.cadence` Unproven and passes `ones` render.
    let inv_toml = r#"
contract = 1
name = "onesonly"
version = "1.0.0"
license = "MIT"
state = "ready"
needs = []
kinds = ["motion.film"]

[uses.further]

[uses.less_far]
"motion.cadence" = "renders on ones only"
"#;
    let catalog = ToolCatalog::from_texts(
        include_str!("../../tools/default.toml"),
        &[
            (
                "hyperframes",
                include_str!("../../tools/hyperframes/tool.toml"),
            ),
            ("onesonly", inv_toml),
        ],
    )
    .unwrap();
    struct OnesGen(cgsm::generator::Motion, ToolCatalog);
    impl cgs::kit::Generator for OnesGen {
        fn declaration(&self) -> cgs::noun::Declaration {
            self.0.declaration()
        }
        fn corrects_itself(&self) -> bool {
            self.0.corrects_itself()
        }
        fn uses(&self) -> cgsm::Result<Option<cgs::descriptions::Uses>> {
            self.0.uses()
        }
        fn tools(&self) -> cgsm::Result<Option<ToolCatalog>> {
            Ok(Some(self.1.clone()))
        }
        fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
            self.0.checks()
        }
        fn build_commit(&self) -> Option<&'static str> {
            self.0.build_commit()
        }
        fn assemble(&self, make: &cgs::kit::Make<'_>) -> cgsm::Result<cgs::kit::Made> {
            self.0.assemble(make)
        }
    }
    let tools = cgs::tools::LocalTools::new().register(
        "onesonly",
        Ok(ToolFacts {
            name: "onesonly".to_owned(),
            version: "1.0.0".to_owned(),
            extra: Default::default(),
        }),
        |plan_val, out_dir| {
            std::fs::create_dir_all(out_dir).unwrap();
            let plan: cgsm::plan::MotionPlan = serde_json::from_value(plan_val.clone()).unwrap();
            let result = match plan.mode {
                cgsm::plan::PlanMode::Check | cgsm::plan::PlanMode::Stills => {
                    json!({ "page": [], "stills": [] })
                }
                cgsm::plan::PlanMode::Render => {
                    assert_eq!(
                        plan.cadence_step, 1,
                        "tool with less_far motion.cadence should get cadenceStep=1"
                    );
                    let mp4 = out_dir.join("film.mp4");
                    crate::common::test_film_cadence(
                        &mp4,
                        plan.width,
                        plan.height,
                        plan.fps,
                        plan.seconds,
                        false,
                        1,
                    );
                    json!({ "page": [], "filmPath": "film.mp4" })
                }
            };
            std::fs::write(out_dir.join("result.json"), result.to_string()).unwrap();
            Ok(ToolBuilt {
                result,
                out_dir: out_dir.to_owned(),
            })
        },
    );
    let door_twos = crate::common::StaticDoor(json!({
        "contract": 1,
        "query": { "kind": "motion.film" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [{ "kind": "own", "source": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
        "pieces": [{ "piece": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
        "rules": {},
        "provenance": {},
        "entries": { "motion": crate::common::entry_from_toml("cdsm", "motion", "twos", "contract = 1\nabout = \"twos\"\n[fields]\ncadence = \"twos\"\n") }
    }));
    let mut ord_less = order("motion.film", brief(json!({})), json!([]), None);
    ord_less.tool = Some("onesonly".to_owned());
    ord_less
        .entries
        .insert("motion".to_owned(), "twos".to_owned());
    let world = World::new("less-far-cadence");
    let ones_gen = OnesGen(motion(), catalog);
    let ctx = cgs::cal::convention::agent::Context {
        actor: cgs::cal::convention::envelope::Actor::rule("cgs.m.test"),
        cause: cgs::cal::convention::envelope::Cause::Outside(
            cgs::cal::convention::external::External::new(
                "test",
                "run",
                &ord_less.order.to_string(),
            )
            .unwrap(),
        ),
        run: None,
        key: cgs::cal::convention::agent::IdempotencyKey::new(&format!("test/{}", ord_less.order))
            .unwrap(),
    };
    let sink = cgs::sink::MemorySink::default();
    let parts = crate::common::default_parts(&dir("lf-parts"));
    let mut env = cgs::kit::Env::new(&world.store, &sink, &door_twos, ctx);
    env.parts = Some(&parts);
    env.tools = Some(&tools);
    let out = cgs::kit::run(&ones_gen, &ord_less, &env).unwrap();
    assert_eq!(out.state, OrderState::Made, "{:?}", out.reasons);
    let chain = world
        .store
        .chain_of(out.creations[0].creation, out.creations[0].version)
        .unwrap()
        .unwrap();
    assert!(
        chain.unproven_checks.iter().any(|u| u.check == "m.cadence"),
        "expected m.cadence Unproven for less_far tool: {:?}",
        chain.unproven_checks
    );

    // 4. Ordinary order with `alt: { "en": "..." }` and neither `order.language` nor `tone.language-tag`
    //    must Pass `m.language_tag` (not record `m.language_tag` as Unproven!).
    let ord_plain = order(
        "motion.film",
        brief(json!({ "alt": { "en": "Clean motion film." } })),
        json!([]),
        None,
    );
    let plain_made = cgs::kit::Made {
        outputs: Vec::new(),
        alt: BTreeMap::new(),
        captions: Vec::new(),
        language: None,
        rights: cgs::noun::Rights {
            holder: "House".to_owned(),
            license: "CC-BY-4.0".to_owned(),
            territories: vec!["001".to_owned()],
            audience: "general".to_owned(),
            third_party: Vec::new(),
        },
        people: Vec::new(),
        settings: serde_json::Map::new(),
        prompt: None,
        seed: None,
        by: cgs::noun::By::CODE,
        used_fields: BTreeMap::new(),
        not_followed: Vec::new(),
        adjustments: Vec::new(),
        check_results: Vec::new(),
        marks: Vec::new(),
    };
    assert_eq!(
        eval(
            "m.language_tag",
            &ord_plain,
            &BTreeMap::new(),
            &[],
            false,
            &plain_made
        ),
        Finding::Pass,
        "plain order with no order.language and no tone.language-tag must pass m.language_tag"
    );

    // 5. Order with `order.language = None` and `tone.language-tag` set via Example must emit
    //    the example Unproven reason rather than falling back to `alt`'s language key.
    let mut tone_ex = crate::common::entry_view_from_toml(
        "cdst",
        "tone",
        "ex-lang",
        "contract = 1\nabout = \"example\"\n",
    );
    tone_ex.fields.push(cgs::door::ResolvedField {
        id: "language-tag".to_owned(),
        value: None,
        unit: None,
        category: None,
        level: "ex-lang".to_owned(),
        about: "language-tag".to_owned(),
        value_about: None,
        example: Some(cgs::door::ExampleOverride {
            id: "ex-sample".to_owned(),
            level: "ex-lang".to_owned(),
            note: "see sample".to_owned(),
        }),
    });
    let mut ord_ex = order(
        "motion.film",
        brief(json!({ "alt": { "en": "Hello." } })),
        json!([]),
        None,
    );
    ord_ex
        .entries
        .insert("tone".to_owned(), "ex-lang".to_owned());
    let f_ex = eval(
        "m.language_tag",
        &ord_ex,
        &BTreeMap::from([("tone".to_owned(), tone_ex)]),
        &[],
        false,
        &plain_made,
    );
    match f_ex {
        Finding::Unproven { note } => assert!(
            note.contains("example"),
            "expected example unproven note, got: {note}"
        ),
        other => panic!("expected Unproven from language-tag example, got: {other:?}"),
    }
}
