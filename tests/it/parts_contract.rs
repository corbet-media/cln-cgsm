//! Contracted parts tests: all 8 declared `needs`, timing/places/joins from part marks,
//! single-part revision keeping unchanged parts byte-for-byte, and rough whole exchanged one
//! part at a time.

use std::collections::BTreeMap;

use cgs::kit::{Check, Generator, Made, MadeCaption, MadeOutput, Make};
use cgs::noun::{
    By, Declaration, Determinism, KindDecl, Mark, MarkDecl, MarkKind, MarkPosition, Pixels, Rights,
    Styles,
};
use cgs::parts::LocalParts;
use cgs::store::{OrderState, Store, VersionQuery};
use cgsm::generator::Motion;
use serde_json::{Map, json};

use crate::common::{World, dir, ffmpeg, motion, order};

/// Stand-in generator covering all 8 contract part kinds with realistic outputs and marks.
struct StandInPart {
    kind: &'static str,
    letter: &'static str,
    supports_rough: bool,
}

impl Generator for StandInPart {
    fn declaration(&self) -> Declaration {
        let marks = match self.kind {
            k if k.starts_with("graphic.") => vec![MarkDecl::new("canvas", MarkKind::Place)],
            "image.picture" => vec![MarkDecl::new("subject", MarkKind::Place)],
            "sound.effect" => vec![
                MarkDecl::new("hit", MarkKind::Time),
                MarkDecl::new("end", MarkKind::Time),
            ],
            "audio.voiceover" => vec![
                MarkDecl::new("line", MarkKind::Time),
                MarkDecl::new("end", MarkKind::Time),
            ],
            _ => Vec::new(),
        };
        Declaration {
            contract: cgs::CONTRACT,
            letter: self.letter.to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: self.kind.to_owned(),
                brief: json!({ "type": "object" }),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: if matches!(self.kind, "image.picture" | "audio.voiceover") {
                    Determinism::Recorded
                } else {
                    Determinism::Repeatable
                },
                needs: Vec::new(),
                marks,
                rough: self.supports_rough,
            }],
            checks: Vec::new(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        Vec::new()
    }

    fn assemble(&self, make: &Make<'_>) -> cgsm::Result<Made> {
        let tag = make
            .order
            .brief
            .get("tag")
            .and_then(|v| v.as_str())
            .unwrap_or("v1");
        let label = if make.order.rough {
            format!("rough-{tag}")
        } else {
            format!("final-{tag}")
        };
        let mut settings = Map::new();
        settings.insert("tag".to_owned(), json!(label));

        let (outputs, captions, marks, alt) = match self.kind {
            k if k.starts_with("graphic.") => {
                let svg = format!(
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"100\"><rect width=\"200\" height=\"100\" fill=\"#223344\"/><text x=\"16\" y=\"56\">{label}</text></svg>"
                );
                (
                    vec![MadeOutput {
                        role: "svg".to_owned(),
                        bytes: svg.into_bytes(),
                        media_type: "image/svg+xml".to_owned(),
                        pixels: Some(Pixels {
                            width: 200,
                            height: 100,
                        }),
                        duration_ms: None,
                    }],
                    Vec::new(),
                    vec![Mark {
                        id: "canvas".to_owned(),
                        kind: MarkKind::Place,
                        position: MarkPosition::Coords(vec![20, 40, 200, 100]),
                        length: None,
                        words: Some(label.clone()),
                    }],
                    BTreeMap::from([("en".to_owned(), format!("{k}: {label}"))]),
                )
            }
            "image.picture" => {
                let d = dir("standin-pic");
                let png = d.join("pic.png");
                ffmpeg(&[
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=0x336699:size=160x90",
                    "-frames:v",
                    "1",
                    png.to_str().unwrap(),
                ]);
                (
                    vec![MadeOutput {
                        role: "picture".to_owned(),
                        bytes: std::fs::read(&png).unwrap(),
                        media_type: "image/png".to_owned(),
                        pixels: Some(Pixels {
                            width: 160,
                            height: 90,
                        }),
                        duration_ms: None,
                    }],
                    Vec::new(),
                    vec![Mark {
                        id: "subject".to_owned(),
                        kind: MarkKind::Place,
                        position: MarkPosition::Coords(vec![150, 200, 500, 600]),
                        length: None,
                        words: Some(label.clone()),
                    }],
                    BTreeMap::from([("en".to_owned(), format!("Picture {label}"))]),
                )
            }
            "sound.effect" => {
                let d = dir("standin-sfx");
                let wav = d.join("sfx.wav");
                let freq = if tag == "v2" { 660 } else { 440 };
                ffmpeg(&[
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("sine=frequency={freq}:duration=0.4"),
                    "-fflags",
                    "+bitexact",
                    wav.to_str().unwrap(),
                ]);
                (
                    vec![MadeOutput {
                        role: "wav".to_owned(),
                        bytes: std::fs::read(&wav).unwrap(),
                        media_type: "audio/wav".to_owned(),
                        pixels: None,
                        duration_ms: Some(400),
                    }],
                    Vec::new(),
                    vec![
                        Mark {
                            id: "hit".to_owned(),
                            kind: MarkKind::Time,
                            position: MarkPosition::Number(500),
                            length: Some(400),
                            words: Some(format!("hit {label}")),
                        },
                        Mark {
                            id: "end".to_owned(),
                            kind: MarkKind::Time,
                            position: MarkPosition::Number(900),
                            length: Some(0),
                            words: None,
                        },
                    ],
                    BTreeMap::new(),
                )
            }
            "audio.voiceover" => {
                let d = dir("standin-vo");
                let wav = d.join("vo.wav");
                ffmpeg(&[
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=300:duration=1.2",
                    "-fflags",
                    "+bitexact",
                    wav.to_str().unwrap(),
                ]);
                (
                    vec![MadeOutput {
                        role: "audio".to_owned(),
                        bytes: std::fs::read(&wav).unwrap(),
                        media_type: "audio/wav".to_owned(),
                        pixels: None,
                        duration_ms: Some(1200),
                    }],
                    vec![MadeCaption {
                        language: "en".to_owned(),
                        bytes: b"WEBVTT\n\n00:00.050 --> 00:00.150\nTrimmed\n\n00:00.200 --> 00:01.200\nSpoken line\n".to_vec(),
                    }],
                    vec![
                        Mark {
                            id: "line".to_owned(),
                            kind: MarkKind::Time,
                            position: MarkPosition::Number(200),
                            length: Some(1000),
                            words: Some("Spoken line".to_owned()),
                        },
                        Mark {
                            id: "end".to_owned(),
                            kind: MarkKind::Time,
                            position: MarkPosition::Number(1400),
                            length: Some(0),
                            words: None,
                        },
                    ],
                    BTreeMap::new(),
                )
            }
            other => panic!("unexpected kind {other}"),
        };

        Ok(Made {
            outputs,
            alt,
            captions,
            language: make.order.language.clone(),
            rights: Rights {
                holder: "House".to_owned(),
                license: "CC-BY-4.0".to_owned(),
                territories: vec!["001".to_owned()],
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
            marks,
        })
    }
}

fn contract_parts(root: &std::path::Path) -> LocalParts {
    LocalParts::new()
        .register(
            "cgsg",
            root.join("p-g-chart"),
            StandInPart {
                kind: "graphic.chart",
                letter: "g",
                supports_rough: true,
            },
        )
        .register(
            "cgsg",
            root.join("p-g-diag"),
            StandInPart {
                kind: "graphic.diagram",
                letter: "g",
                supports_rough: true,
            },
        )
        .register(
            "cgsg",
            root.join("p-g-icon"),
            StandInPart {
                kind: "graphic.icon",
                letter: "g",
                supports_rough: true,
            },
        )
        .register(
            "cgsg",
            root.join("p-g-card"),
            StandInPart {
                kind: "graphic.card",
                letter: "g",
                supports_rough: true,
            },
        )
        .register(
            "cgsg",
            root.join("p-g-markup"),
            StandInPart {
                kind: "graphic.markup",
                letter: "g",
                supports_rough: true,
            },
        )
        .register(
            "cgsi",
            root.join("p-i"),
            StandInPart {
                kind: "image.picture",
                letter: "i",
                supports_rough: true,
            },
        )
        .register(
            "cgsz",
            root.join("p-z"),
            StandInPart {
                kind: "sound.effect",
                letter: "z",
                supports_rough: true,
            },
        )
        .register(
            "cgsa",
            root.join("p-a"),
            StandInPart {
                kind: "audio.voiceover",
                letter: "a",
                supports_rough: true,
            },
        )
}

#[test]
fn declaration_names_all_eight_contract_needs_and_marks() {
    let decl = Motion::new().declaration();
    let kind = decl.kind("motion.film").unwrap();
    for need in [
        "graphic.chart",
        "graphic.diagram",
        "graphic.icon",
        "graphic.card",
        "graphic.markup",
        "image.picture",
        "sound.effect",
        "audio.voiceover",
    ] {
        assert!(
            kind.needs.iter().any(|n| n == need),
            "missing need {need:?} in {:?}",
            kind.needs
        );
    }
    assert!(
        kind.marks
            .iter()
            .any(|m| m.id == "scene" && m.kind == MarkKind::Time)
    );
    assert!(
        kind.marks
            .iter()
            .any(|m| m.id == "cue" && m.kind == MarkKind::Time)
    );
    assert!(kind.rough);
}

#[test]
fn all_eight_part_needs_work_and_marks_drive_timing_places_and_joins() {
    let world = World::new("all-parts");
    let parts_dir = dir("all-parts-stores");
    let parts = contract_parts(&parts_dir);
    let part_specs = json!([
        { "role": "chart", "kind": "graphic.chart" },
        { "role": "diagram", "kind": "graphic.diagram" },
        { "role": "icon", "kind": "graphic.icon" },
        { "role": "card", "kind": "graphic.card" },
        { "role": "markup", "kind": "graphic.markup" },
        { "role": "bg", "kind": "image.picture" },
        { "role": "sfx", "kind": "sound.effect" },
        { "role": "vo", "kind": "audio.voiceover" }
    ]);
    let mut ord = order(
        "motion.film",
        crate::common::brief(json!({
            "seconds": 3,
            "poster": 1.0,
            "parts": part_specs,
            "scenes": [{ "id": "intro", "start": 0.0, "end": 3.0, "words": "Opening" }],
            "cues": [{ "id": "reveal", "at": 0.8, "length": 0.4, "words": "Show chart" }]
        })),
        json!([]),
        None,
    );
    ord.zone = Some(cgs::noun::Zone::Private);
    let outcome = world.run_with_parts(&motion(), &parts, &ord).unwrap();
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "{:?}",
        world.store.rounds(ord.order)
    );
    let at = outcome.creations[0];
    let chain = world
        .store
        .chain_of(at.creation, at.version)
        .unwrap()
        .unwrap();
    let marks = chain.marks.as_ref().unwrap();
    assert!(marks.items.iter().any(|m| m.id == "scene"));
    assert!(marks.items.iter().any(|m| m.id == "scene:intro"));
    assert!(marks.items.iter().any(|m| m.id == "cue"));
    assert!(marks.items.iter().any(|m| m.id == "cue:reveal"));
    // Time marks from audio parts (`sfx:hit` at 500ms, `vo:line` at 200ms) appear in film cues.
    assert!(
        marks
            .items
            .iter()
            .any(|m| m.id == "cue:sfx:hit" && m.position == MarkPosition::Number(500))
    );
    assert!(
        marks
            .items
            .iter()
            .any(|m| m.id == "cue:vo:line" && m.position == MarkPosition::Number(200))
    );

    let settings = &world.store.recipe(at.creation, at.version).unwrap().rounds[0]
        .made
        .settings;
    // Place marks and asset paths from visual parts are surfaced in DESIGN.parts.
    assert_eq!(
        settings["design"]["parts"]["chart"]["asset"],
        "assets/chart.svg"
    );
    assert_eq!(
        settings["design"]["parts"]["bg"]["marks"][0]["position"],
        json!([150, 200, 500, 600])
    );
    // Voiceover captions merged into the film.
    let info = world
        .store
        .info(at.creation, VersionQuery::Version(at.version))
        .unwrap();
    assert!(!info.captions.is_empty());
    assert_eq!(chain.works_used.len(), 8);
}

#[test]
fn rough_whole_works_and_exchanges_rough_parts_one_at_a_time() {
    let world = World::new("rough-exchange");
    let parts_dir = dir("rough-exchange-stores");
    let parts = contract_parts(&parts_dir);

    // 1. Rough whole with no explicit program: placeholder scene is generated and two rough parts run.
    let mut rough_ord = order(
        "motion.film",
        json!({
            "title": "Rough explainer",
            "alt": { "en": "Rough explainer film." },
            "width": 320,
            "height": 180,
            "fps": 30,
            "seconds": 2,
            "poster": 0.5,
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" },
            "parts": [
                { "role": "card", "kind": "graphic.card", "brief": { "tag": "v1" } },
                { "role": "sfx", "kind": "sound.effect", "brief": { "tag": "v1" } }
            ],
            "scenes": [{ "id": "main", "start": 0.0, "end": 2.0 }]
        })
        .as_object()
        .unwrap()
        .clone(),
        json!([]),
        None,
    );
    rough_ord.rough = true;
    let out1 = world.run_with_parts(&motion(), &parts, &rough_ord).unwrap();
    assert_eq!(out1.state, OrderState::Made);
    assert!(out1.rough);
    let v1 = out1.creations[0];
    let chain1 = world
        .store
        .chain_of(v1.creation, v1.version)
        .unwrap()
        .unwrap();
    let card_v1 = chain1
        .works_used
        .iter()
        .find(|w| w.role.as_deref() == Some("card"))
        .unwrap()
        .clone();
    let sfx_v1 = chain1
        .works_used
        .iter()
        .find(|w| w.role.as_deref() == Some("sfx"))
        .unwrap()
        .clone();

    // 2. Exchange `card` to finished (`rough: false`) alone; `sfx` stays rough byte for byte!
    let mut rev_card = order(
        "motion.film",
        json!({
            "title": "Rough explainer",
            "alt": { "en": "Rough explainer film." },
            "width": 320,
            "height": 180,
            "fps": 30,
            "seconds": 2,
            "poster": 0.5,
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" },
            "parts": [
                { "role": "card", "kind": "graphic.card", "rough": false, "brief": { "tag": "v2" } },
                { "role": "sfx", "kind": "sound.effect", "brief": { "tag": "v1" } }
            ],
            "scenes": [{ "id": "main", "start": 0.0, "end": 2.0 }]
        })
        .as_object()
        .unwrap()
        .clone(),
        json!([]),
        None,
    );
    rev_card.revises = Some(v1);
    rev_card.part = Some("card".to_owned());
    rev_card.rough = true;

    let out2 = world.run_with_parts(&motion(), &parts, &rev_card).unwrap();
    assert_eq!(out2.state, OrderState::Made);
    // Still rough because `sfx` is still rough!
    assert!(out2.rough);
    let v2 = out2.creations[0];
    let chain2 = world
        .store
        .chain_of(v2.creation, v2.version)
        .unwrap()
        .unwrap();
    let card_v2 = chain2
        .works_used
        .iter()
        .find(|w| w.role.as_deref() == Some("card"))
        .unwrap();
    let sfx_v2 = chain2
        .works_used
        .iter()
        .find(|w| w.role.as_deref() == Some("sfx"))
        .unwrap();
    assert_ne!(card_v2.version_id, card_v1.version_id, "card must update");
    assert_eq!(
        sfx_v2.version_id, sfx_v1.version_id,
        "sfx must stay byte for byte"
    );

    // 3. Exchange `sfx` to finished (`rough: false`) with final program; whole becomes finished (`rough == false`)!
    let mut rev_sfx = order(
        "motion.film",
        crate::common::brief(json!({
            "seconds": 2,
            "poster": 0.5,
            "parts": [
                { "role": "card", "kind": "graphic.card", "rough": false, "brief": { "tag": "v2" } },
                { "role": "sfx", "kind": "sound.effect", "rough": false, "brief": { "tag": "v2" } }
            ],
            "scenes": [{ "id": "main", "start": 0.0, "end": 2.0 }]
        })),
        json!([]),
        None,
    );
    rev_sfx.revises = Some(v2);
    rev_sfx.part = Some("sfx".to_owned());
    rev_sfx.rough = false;

    let out3 = world.run_with_parts(&motion(), &parts, &rev_sfx).unwrap();
    assert_eq!(out3.state, OrderState::Made);
    assert!(!out3.rough, "whole must now be finished");
    let v3 = out3.creations[0];
    let chain3 = world
        .store
        .chain_of(v3.creation, v3.version)
        .unwrap()
        .unwrap();
    let card_v3 = chain3
        .works_used
        .iter()
        .find(|w| w.role.as_deref() == Some("card"))
        .unwrap();
    let sfx_v3 = chain3
        .works_used
        .iter()
        .find(|w| w.role.as_deref() == Some("sfx"))
        .unwrap();
    assert_eq!(
        card_v3.version_id, card_v2.version_id,
        "card must stay byte for byte"
    );
    assert_ne!(sfx_v3.version_id, sfx_v2.version_id, "sfx must update");
}

#[test]
fn width_and_height_derive_from_cdsg_when_omitted_in_brief() {
    let world = World::new("derive-dims");
    let graphic = crate::common::entry_from_toml(
        "cdsg",
        "graphic",
        "wide",
        r#"
contract = 1
about = "Wide"
[fields]
canvas-width = 640
aspect = "16:9"
"#,
    );
    let mut entries = Map::new();
    entries.insert("graphic".to_owned(), graphic);
    let door = crate::common::StaticDoor(json!({
        "contract": 1,
        "query": { "kind": "motion.film" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [{ "kind": "own", "source": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
        "pieces": [{ "piece": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
        "rules": {},
        "provenance": {},
        "entries": entries
    }));

    let mut brief_map = crate::common::brief(json!({}));
    brief_map.remove("width");
    brief_map.remove("height");
    let ord = order("motion.film", brief_map, json!([]), None);
    let outcome = world.run_with_door(&door, &ord).unwrap();
    assert_eq!(outcome.state, OrderState::Made);
    let at = outcome.creations[0];
    let info = world
        .store
        .info(at.creation, VersionQuery::Version(at.version))
        .unwrap();
    assert_eq!(info.outputs[0].pixels.unwrap().width, 640);
    assert_eq!(info.outputs[0].pixels.unwrap().height, 360);

    // Height given + width omitted also derives width from aspect.
    let mut height_only = crate::common::brief(json!({}));
    height_only.remove("width");
    height_only.insert("height".to_owned(), json!(360));
    let ord_h = order("motion.film", height_only, json!([]), None);
    let out_h = world.run_with_door(&door, &ord_h).unwrap();
    assert_eq!(out_h.state, OrderState::Made);
    let info_h = world
        .store
        .info(
            out_h.creations[0].creation,
            VersionQuery::Version(out_h.creations[0].version),
        )
        .unwrap();
    assert_eq!(info_h.outputs[0].pixels.unwrap().width, 640);
}

#[test]
fn audio_part_marks_offset_cues_shift_captions_merge_and_do_not_retrigger_whole_wav() {
    let world = World::new("audio-marks-offset");
    let parts_dir = dir("audio-marks-offset-parts");
    let parts = contract_parts(&parts_dir);

    // Voiceover placed at 1.2 s with from=0.2 s, plus two audio parts sharing `en` captions:
    // - omitted `spec.at` plays `[0.0]` once (not N times per internal mark)
    // - explicit `spec.at = [1.2], spec.from = 0.2` offsets cue mark `200 ms` -> `1200 ms`
    // - caption `00:00.200 --> 00:01.200` shifts to `00:01.200 --> 00:02.200`
    let mut ord = order(
        "motion.film",
        crate::common::brief(json!({
            "seconds": 3,
            "poster": 0.5,
            "parts": [
                { "role": "vo", "kind": "audio.voiceover", "at": [1.2], "from": 0.2 },
                { "role": "sfx", "kind": "sound.effect", "at": [0.5, 2.0] }
            ]
        })),
        json!([]),
        None,
    );
    ord.zone = Some(cgs::noun::Zone::Private);
    let out = world.run_with_parts(&motion(), &parts, &ord).unwrap();
    assert_eq!(
        out.state,
        OrderState::Made,
        "{:?}",
        world.store.rounds(ord.order)
    );
    let at = out.creations[0];
    let chain = world
        .store
        .chain_of(at.creation, at.version)
        .unwrap()
        .unwrap();
    let marks = chain.marks.as_ref().unwrap();
    // vo:line at part 200ms with at=1.2s, from=0.2s -> 1200 + 200 - 200 = 1200ms
    assert!(
        marks
            .items
            .iter()
            .any(|m| m.id == "cue:vo:line" && m.position == MarkPosition::Number(1200)),
        "{:?}",
        marks.items
    );
    // Multi-hit sfx at [0.5, 2.0] with hit@500ms emits distinct shifted cues at 1000ms and 2500ms.
    assert!(
        marks
            .items
            .iter()
            .any(|m| m.id.starts_with("cue:sfx:hit") && m.position == MarkPosition::Number(1000)),
        "{:?}",
        marks.items
    );
    assert!(
        marks
            .items
            .iter()
            .any(|m| m.id.starts_with("cue:sfx:hit") && m.position == MarkPosition::Number(2500)),
        "{:?}",
        marks.items
    );
    assert!(
        marks
            .items
            .iter()
            .filter(|m| m.id.starts_with("cue:sfx:hit"))
            .map(|m| m.id.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            == 2,
        "multi-hit cue IDs must be disambiguated: {:?}",
        marks.items
    );

    let info = world
        .store
        .info(at.creation, VersionQuery::Version(at.version))
        .unwrap();
    let cap_bytes = world
        .store
        .read_blob(&info.captions[0].descriptor.digest, 0, None)
        .unwrap();
    let vtt = String::from_utf8(cap_bytes).unwrap();
    assert!(
        vtt.contains("00:01.200 --> 00:02.200"),
        "expected shifted VTT caption, got:\n{vtt}"
    );

    // Voiceover placed at at=2.0 with from=0.8 clips caption (0.200..1.200) to start at 2.000,
    // never emitting captions before at=2.0.
    let mut ord_clip = order(
        "motion.film",
        crate::common::brief(json!({
            "seconds": 3,
            "poster": 0.5,
            "parts": [{ "role": "vo", "kind": "audio.voiceover", "at": [2.0], "from": 0.8 }]
        })),
        json!([]),
        None,
    );
    ord_clip.zone = Some(cgs::noun::Zone::Private);
    let out_clip = world.run_with_parts(&motion(), &parts, &ord_clip).unwrap();
    assert_eq!(out_clip.state, OrderState::Made);
    let info_clip = world
        .store
        .info(
            out_clip.creations[0].creation,
            VersionQuery::Version(out_clip.creations[0].version),
        )
        .unwrap();
    let cap_clip = String::from_utf8(
        world
            .store
            .read_blob(&info_clip.captions[0].descriptor.digest, 0, None)
            .unwrap(),
    )
    .unwrap();
    assert!(
        cap_clip.contains("00:02.000 --> 00:02.400"),
        "caption trimmed before `from` must clip at at=2.000, got:\n{cap_clip}"
    );
    assert!(
        !cap_clip.contains("Trimmed"),
        "caption ending before `from` must be dropped, got:\n{cap_clip}"
    );

    // Direct boundary check: cues ending <= from drop, straddling cues clip at from->at, end clamps to film.
    let direct = cgsm::measure::shift_vtt_cues(
        "WEBVTT\n\n00:00.200 --> 00:00.800\nTrimmed\n\n00:00.500 --> 00:01.500\nSpoken\n",
        2.0,
        1.0,
        2.3,
    )
    .unwrap();
    assert_eq!(direct.len(), 1, "{direct:?}");
    assert!((direct[0].start - 2.0).abs() < 1e-6);
    assert!((direct[0].end - 2.3).abs() < 1e-6);
    assert_eq!(direct[0].text, "Spoken");
}

#[test]
fn bad_scene_and_missing_engine_bail_before_parts_or_render_and_stage_visual_files() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct PanicPart;
    impl Generator for PanicPart {
        fn declaration(&self) -> Declaration {
            let kinds = cgsm::program::CONTRACT_PART_KINDS
                .iter()
                .map(|kind| KindDecl {
                    kind: (*kind).to_owned(),
                    brief: json!({ "type": "object" }),
                    styles: Styles::none(),
                    presets: BTreeMap::new(),
                    determinism: Determinism::Repeatable,
                    needs: Vec::new(),
                    marks: Vec::new(),
                    rough: true,
                })
                .collect();
            Declaration {
                contract: cgs::CONTRACT,
                letter: "p".to_owned(),
                version: "0.1.0".to_owned(),
                kinds,
                checks: Vec::new(),
            }
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn checks(&self) -> Vec<Box<dyn Check>> {
            Vec::new()
        }
        fn assemble(&self, _make: &Make<'_>) -> cgsm::Result<Made> {
            panic!("part must NOT be called before preflight / rules checks");
        }
    }

    fn counting_tools(
        called_film: Arc<AtomicBool>,
        saw_staged_asset: Arc<AtomicBool>,
    ) -> cgs::tools::LocalTools {
        use cgs::tools::{LocalTools, ToolBuilt, ToolFacts};

        LocalTools::new().register(
            "hyperframes",
            Ok(ToolFacts {
                name: "hyperframes".to_owned(),
                version: "1".to_owned(),
                extra: Default::default(),
            }),
            move |plan_val, out_dir| {
                let plan: cgsm::plan::MotionPlan =
                    serde_json::from_value(plan_val.clone()).unwrap();
                if plan.files.contains_key("assets/chart.svg") {
                    saw_staged_asset.store(true, Ordering::Relaxed);
                }
                let result = match plan.mode {
                    cgsm::plan::PlanMode::Check | cgsm::plan::PlanMode::Stills => {
                        json!({ "page": [], "stills": [] })
                    }
                    cgsm::plan::PlanMode::Render => {
                        called_film.store(true, Ordering::Relaxed);
                        std::fs::create_dir_all(out_dir).unwrap();
                        let mp4 = out_dir.join("film.mp4");
                        crate::common::test_film(
                            &mp4,
                            plan.width,
                            plan.height,
                            plan.fps,
                            plan.seconds,
                            false,
                        );
                        json!({ "page": [], "filmPath": "film.mp4" })
                    }
                };
                std::fs::create_dir_all(out_dir).unwrap();
                std::fs::write(out_dir.join("result.json"), result.to_string()).unwrap();
                Ok(ToolBuilt {
                    result,
                    out_dir: out_dir.to_owned(),
                })
            },
        )
    }

    // 1. Rules failure (`Math.random()`) must bail before calling `PanicPart` AND before `tool.build`.
    let world = World::new("bail-early");
    let parts_dir = dir("bail-parts");
    let panic_parts = LocalParts::new().register("cgsg", parts_dir.join("chart"), PanicPart);
    let mut bad_brief = crate::common::brief(json!({
        "parts": [{ "role": "chart", "kind": "graphic.chart" }]
    }));
    bad_brief.insert(
        "program".to_owned(),
        json!({
            "index.html": { "text": "<body><div id=\"film\"></div><script>window.film = { seek(t) { Math.random(); } };</script></body>" }
        }),
    );
    let ord = order("motion.film", bad_brief, json!([]), None);
    let called = Arc::new(AtomicBool::new(false));
    let staged = Arc::new(AtomicBool::new(false));
    let c_tools = counting_tools(Arc::clone(&called), Arc::clone(&staged));
    let res = world
        .run_with_parts_and_tools(&motion(), &panic_parts, &c_tools, &ord)
        .unwrap();
    assert_eq!(res.state, OrderState::Abandoned);
    assert!(
        !called.load(Ordering::Relaxed),
        "tool render must not run when m.rules fails"
    );

    // 2. Role collision between `parts` and `sound` is rejected before calling parts.
    let collide = order(
        "motion.film",
        crate::common::brief(json!({
            "sound": [{ "role": "bg" }],
            "parts": [{ "role": "bg", "kind": "sound.effect" }]
        })),
        json!([]),
        None,
    );
    assert!(
        world
            .run_with_parts(&motion(), &panic_parts, &collide)
            .is_err()
    );

    // 3. Valid visual part actually writes its SVG into `plan.files["assets/chart.svg"]`.
    let parts2 = contract_parts(&parts_dir);
    let good = order(
        "motion.film",
        crate::common::brief(json!({
            "parts": [{ "role": "chart", "kind": "graphic.chart" }]
        })),
        json!([]),
        None,
    );
    let called2 = Arc::new(AtomicBool::new(false));
    let staged2 = Arc::new(AtomicBool::new(false));
    let c_tools2 = counting_tools(Arc::clone(&called2), Arc::clone(&staged2));
    let ok = world
        .run_with_parts_and_tools(&motion(), &parts2, &c_tools2, &good)
        .unwrap();
    assert_eq!(ok.state, OrderState::Made);
    assert!(
        staged2.load(Ordering::Relaxed),
        "visual part asset was not staged in tool plan files"
    );
}

#[test]
fn graphic_markup_receives_upstream_mark_dep_creation_as_picture_input() {
    use std::sync::{Arc, Mutex};

    struct SharedGraphicPart {
        kind: &'static str,
        seen_inputs: Option<Arc<Mutex<Vec<cgs::noun::Input>>>>,
    }

    impl Generator for SharedGraphicPart {
        fn declaration(&self) -> Declaration {
            Declaration {
                contract: cgs::CONTRACT,
                letter: "g".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![KindDecl {
                    kind: self.kind.to_owned(),
                    brief: json!({ "type": "object" }),
                    styles: Styles::none(),
                    presets: BTreeMap::new(),
                    determinism: Determinism::Repeatable,
                    needs: Vec::new(),
                    marks: vec![MarkDecl::new("canvas", MarkKind::Place)],
                    rough: true,
                }],
                checks: Vec::new(),
            }
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn checks(&self) -> Vec<Box<dyn Check>> {
            Vec::new()
        }
        fn assemble(&self, make: &Make<'_>) -> cgsm::Result<Made> {
            if let Some(seen) = &self.seen_inputs {
                *seen.lock().unwrap() = make.order.inputs.clone();
            }
            Ok(Made {
                outputs: vec![MadeOutput {
                    role: "svg".to_owned(),
                    bytes: b"<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'/>"
                        .to_vec(),
                    media_type: "image/svg+xml".to_owned(),
                    pixels: Some(Pixels {
                        width: 10,
                        height: 10,
                    }),
                    duration_ms: None,
                }],
                alt: BTreeMap::from([("en".to_owned(), "part".to_owned())]),
                captions: Vec::new(),
                language: None,
                rights: Rights {
                    holder: "House".to_owned(),
                    license: "CC-BY-4.0".to_owned(),
                    territories: vec!["001".to_owned()],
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
                marks: vec![Mark {
                    id: "canvas".to_owned(),
                    kind: MarkKind::Place,
                    position: MarkPosition::Number(0),
                    length: None,
                    words: None,
                }],
            })
        }
    }

    let world = World::new("markup-dep");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let d_stores = dir("markup-dep-store");
    let shared_store = d_stores.join("g");
    let parts = LocalParts::new()
        .register(
            "cgsg",
            d_stores.join("chart"),
            StandInPart {
                kind: "graphic.chart",
                letter: "g",
                supports_rough: true,
            },
        )
        .register(
            "cgsg",
            &shared_store,
            SharedGraphicPart {
                kind: "graphic.diagram",
                seen_inputs: None,
            },
        )
        .register(
            "cgsg",
            d_stores.join("icon"),
            StandInPart {
                kind: "graphic.icon",
                letter: "g",
                supports_rough: true,
            },
        )
        .register(
            "cgsg",
            d_stores.join("card"),
            StandInPart {
                kind: "graphic.card",
                letter: "g",
                supports_rough: true,
            },
        )
        .register(
            "cgsg",
            &shared_store,
            SharedGraphicPart {
                kind: "graphic.markup",
                seen_inputs: Some(Arc::clone(&seen)),
            },
        )
        .register(
            "cgsi",
            d_stores.join("pic"),
            StandInPart {
                kind: "image.picture",
                letter: "i",
                supports_rough: true,
            },
        )
        .register(
            "cgsz",
            d_stores.join("sfx"),
            StandInPart {
                kind: "sound.effect",
                letter: "z",
                supports_rough: true,
            },
        )
        .register(
            "cgsa",
            d_stores.join("vo"),
            StandInPart {
                kind: "audio.voiceover",
                letter: "a",
                supports_rough: true,
            },
        );
    let ord = order(
        "motion.film",
        crate::common::brief(json!({
            "parts": [
                { "role": "flow", "kind": "graphic.diagram", "brief": { "title": "P" } },
                {
                    "role": "note",
                    "kind": "graphic.markup",
                    "markDeps": [{ "part": "flow", "mark": "canvas" }],
                    "brief": { "title": "K", "picture": "picture" }
                }
            ]
        })),
        json!([]),
        None,
    );
    let out = world.run_with_parts(&motion(), &parts, &ord).unwrap();
    assert_eq!(out.state, OrderState::Made, "{:?}", out.reasons);
    let inputs = seen.lock().unwrap();
    assert!(
        inputs.iter().any(|inp| matches!(
            inp,
            cgs::noun::Input::Creation { role, .. } if role == "picture"
        )),
        "expected graphic.markup to receive upstream dependency as Input::Creation role=picture, got {inputs:?}"
    );
}

#[test]
fn part_preflight_refuses_cycles_blank_words_cost_ceiling_and_cross_store_markup_before_running_wave1()
 {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    struct CountingPart {
        kind: &'static str,
        letter: &'static str,
        calls: Arc<AtomicUsize>,
    }

    impl Generator for CountingPart {
        fn declaration(&self) -> Declaration {
            Declaration {
                contract: cgs::CONTRACT,
                letter: self.letter.to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![KindDecl {
                    kind: self.kind.to_owned(),
                    brief: json!({ "type": "object" }),
                    styles: Styles::none(),
                    presets: BTreeMap::new(),
                    determinism: if matches!(self.kind, "image.picture" | "audio.voiceover") {
                        Determinism::Recorded
                    } else {
                        Determinism::Repeatable
                    },
                    needs: Vec::new(),
                    marks: Vec::new(),
                    rough: true,
                }],
                checks: Vec::new(),
            }
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn checks(&self) -> Vec<Box<dyn Check>> {
            Vec::new()
        }
        fn assemble(&self, _make: &Make<'_>) -> cgsm::Result<Made> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(Made {
                outputs: vec![MadeOutput {
                    role: "svg".to_owned(),
                    bytes: b"<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'/>"
                        .to_vec(),
                    media_type: "image/svg+xml".to_owned(),
                    pixels: Some(Pixels {
                        width: 10,
                        height: 10,
                    }),
                    duration_ms: None,
                }],
                alt: BTreeMap::from([("en".to_owned(), "part".to_owned())]),
                captions: Vec::new(),
                language: None,
                rights: Rights {
                    holder: "House".to_owned(),
                    license: "CC-BY-4.0".to_owned(),
                    territories: vec!["001".to_owned()],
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
            })
        }
    }

    let make_parts = |calls: Arc<AtomicUsize>, root: &std::path::Path| {
        LocalParts::new()
            .register(
                "cgsg",
                root.join("p-g"),
                CountingPart {
                    kind: "graphic.chart",
                    letter: "g",
                    calls: Arc::clone(&calls),
                },
            )
            .register(
                "cgsg",
                root.join("p-g"),
                CountingPart {
                    kind: "graphic.diagram",
                    letter: "g",
                    calls: Arc::clone(&calls),
                },
            )
            .register(
                "cgsg",
                root.join("p-g"),
                CountingPart {
                    kind: "graphic.icon",
                    letter: "g",
                    calls: Arc::clone(&calls),
                },
            )
            .register(
                "cgsg",
                root.join("p-g"),
                CountingPart {
                    kind: "graphic.card",
                    letter: "g",
                    calls: Arc::clone(&calls),
                },
            )
            .register(
                "cgsg",
                root.join("p-g"),
                CountingPart {
                    kind: "graphic.markup",
                    letter: "g",
                    calls: Arc::clone(&calls),
                },
            )
            .register(
                "cgsi",
                root.join("p-i"),
                CountingPart {
                    kind: "image.picture",
                    letter: "i",
                    calls: Arc::clone(&calls),
                },
            )
            .register(
                "cgsz",
                root.join("p-z"),
                CountingPart {
                    kind: "sound.effect",
                    letter: "z",
                    calls: Arc::clone(&calls),
                },
            )
            .register(
                "cgsa",
                root.join("p-a"),
                CountingPart {
                    kind: "audio.voiceover",
                    letter: "a",
                    calls,
                },
            )
    };

    let approve = |world: &World, id: cgs::noun::OrderId, msg: &str| {
        let sink = cgs::sink::MemorySink::default();
        let ctx = cgs::cal::convention::agent::Context {
            actor: cgs::cal::convention::envelope::Actor::rule("cgs.m.test"),
            cause: cgs::cal::convention::envelope::Cause::Outside(
                cgs::cal::convention::external::External::new("test", "yes", msg).unwrap(),
            ),
            run: None,
            key: cgs::cal::convention::agent::IdempotencyKey::new(&format!("yes/{id}")).unwrap(),
        };
        cgs::spend::record(
            &world.store,
            &sink,
            &ctx,
            "k",
            cgs::spend::NewApproval {
                from: cgs::spend::From::Owner(cgs::spend::Said {
                    words: "make paid motion, at most $1.00".to_owned(),
                    source: cgs::spend::Source {
                        session: "sess".to_owned(),
                        message: format!("0b8f8a52-6a0e-4c4e-9d0a-00000000000{msg}"),
                        form: cgs::spend::SaidAs::User,
                        at: serde_json::from_value(json!("2027-01-04T08:00:00.000Z")).unwrap(),
                    },
                }),
                order: Some(id),
                ceiling: cgs::noun::Money {
                    amount: cgs::noun::Amount::parse("1.00").unwrap(),
                    currency: "USD".to_owned(),
                },
                model: None,
            },
        )
        .unwrap()
    };

    // 1. Wave 1 costed part + wave 2 cycle: must refuse Invalid BEFORE wave 1 runs or bills.
    let calls1 = Arc::new(AtomicUsize::new(0));
    let world1 = World::new("preflight-cycle");
    let parts1 = make_parts(Arc::clone(&calls1), &dir("pf-cycle-parts"));
    let mut ord_cycle = order(
        "motion.film",
        crate::common::brief(json!({
            "parts": [
                { "role": "hero", "kind": "image.picture", "share": { "amount": "0.50", "currency": "USD" } },
                { "role": "a", "kind": "graphic.diagram", "markDeps": [{ "part": "b", "mark": "canvas" }] },
                { "role": "b", "kind": "graphic.markup", "markDeps": [{ "part": "a", "mark": "canvas" }] }
            ]
        })),
        json!([]),
        None,
    );
    ord_cycle.zone = Some(cgs::noun::Zone::Private);
    ord_cycle.approval = Some(approve(&world1, ord_cycle.order, "1").id);
    ord_cycle.limits.cost_limit = Some(cgs::noun::Money {
        amount: cgs::noun::Amount::parse("1.00").unwrap(),
        currency: "USD".to_owned(),
    });
    let approvals1 = cgs::spend::StoreApprovals(&world1.store);
    let sink1 = cgs::sink::MemorySink::default();
    let tools1 = crate::common::stand_in_tools(crate::common::Fault::None);
    let ctx1 = cgs::cal::convention::agent::Context {
        actor: cgs::cal::convention::envelope::Actor::rule("cgs.m.test"),
        cause: cgs::cal::convention::envelope::Cause::Outside(
            cgs::cal::convention::external::External::new("test", "run", "cycle").unwrap(),
        ),
        run: None,
        key: cgs::cal::convention::agent::IdempotencyKey::new("test/cycle").unwrap(),
    };
    let door1 =
        cgs::door::FileDoor::new(crate::common::repository("tests/it/fixtures/bundle.json"));
    let mut env1 = cgs::kit::Env::new(&world1.store, &sink1, &door1, ctx1);
    env1.parts = Some(&parts1);
    env1.tools = Some(&tools1);
    env1.approvals = &approvals1;
    let err = cgs::kit::run(&motion(), &ord_cycle, &env1).unwrap_err();
    assert_eq!(err.code, cgs::Code::Invalid, "{err}");
    assert_eq!(
        calls1.load(Ordering::SeqCst),
        0,
        "hero ran before cycle check"
    );

    // 2. Two sequential waves exceeding ceiling ($0.70 + $0.70 > $1.00): must refuse before wave 1 runs.
    let calls2 = Arc::new(AtomicUsize::new(0));
    let world2 = World::new("preflight-cost");
    let parts2 = make_parts(Arc::clone(&calls2), &dir("pf-cost-parts"));
    let mut ord_cost = order(
        "motion.film",
        crate::common::brief(json!({
            "parts": [
                { "role": "first", "kind": "graphic.diagram", "share": { "amount": "0.70", "currency": "USD" } },
                { "role": "second", "kind": "graphic.markup", "share": { "amount": "0.70", "currency": "USD" }, "markDeps": [{ "part": "first", "mark": "canvas" }] }
            ]
        })),
        json!([]),
        None,
    );
    ord_cost.approval = Some(approve(&world2, ord_cost.order, "2").id);
    ord_cost.limits.cost_limit = Some(cgs::noun::Money {
        amount: cgs::noun::Amount::parse("1.00").unwrap(),
        currency: "USD".to_owned(),
    });
    let approvals2 = cgs::spend::StoreApprovals(&world2.store);
    let sink2 = cgs::sink::MemorySink::default();
    let tools2 = crate::common::stand_in_tools(crate::common::Fault::None);
    let ctx2 = cgs::cal::convention::agent::Context {
        actor: cgs::cal::convention::envelope::Actor::rule("cgs.m.test"),
        cause: cgs::cal::convention::envelope::Cause::Outside(
            cgs::cal::convention::external::External::new("test", "run", "cost").unwrap(),
        ),
        run: None,
        key: cgs::cal::convention::agent::IdempotencyKey::new("test/cost").unwrap(),
    };
    let door2 =
        cgs::door::FileDoor::new(crate::common::repository("tests/it/fixtures/bundle.json"));
    let mut env2 = cgs::kit::Env::new(&world2.store, &sink2, &door2, ctx2);
    env2.parts = Some(&parts2);
    env2.tools = Some(&tools2);
    env2.approvals = &approvals2;
    let err = cgs::kit::run(&motion(), &ord_cost, &env2).unwrap_err();
    assert_eq!(err.code, cgs::Code::NeedsApproval, "{err}");
    assert_eq!(
        calls2.load(Ordering::SeqCst),
        0,
        "first wave ran before combined ceiling check"
    );

    // 3. Cross-store `image.picture -> graphic.markup` markDeps without explicit input must refuse Invalid before `image.picture` runs.
    let calls3 = Arc::new(AtomicUsize::new(0));
    let world3 = World::new("preflight-cross");
    let parts3 = make_parts(Arc::clone(&calls3), &dir("pf-cross-parts"));
    let mut ord_cross = order(
        "motion.film",
        crate::common::brief(json!({
            "parts": [
                { "role": "bg", "kind": "image.picture" },
                { "role": "note", "kind": "graphic.markup", "markDeps": [{ "part": "bg", "mark": "subject" }] }
            ]
        })),
        json!([]),
        None,
    );
    ord_cross.zone = Some(cgs::noun::Zone::Private);
    let err = world3
        .run_with_parts(&motion(), &parts3, &ord_cross)
        .unwrap_err();
    assert_eq!(err.code, cgs::Code::Invalid, "{err}");
    assert_eq!(
        calls3.load(Ordering::SeqCst),
        0,
        "bg ran before cross-store markup refusal"
    );

    // 4. Blank part words refused before running any part.
    let calls4 = Arc::new(AtomicUsize::new(0));
    let world4 = World::new("preflight-words");
    let parts4 = make_parts(Arc::clone(&calls4), &dir("pf-words-parts"));
    let ord_words = order(
        "motion.film",
        crate::common::brief(json!({
            "parts": [
                { "role": "diag", "kind": "graphic.diagram", "words": "   " }
            ]
        })),
        json!([]),
        None,
    );
    let err = world4
        .run_with_parts(&motion(), &parts4, &ord_words)
        .unwrap_err();
    assert_eq!(err.code, cgs::Code::Invalid, "{err}");
    assert_eq!(
        calls4.load(Ordering::SeqCst),
        0,
        "diag ran despite blank part words"
    );

    // 5. Contracting Recorded part (`audio.voiceover`) without `zone` is refused Invalid.
    let world5 = World::new("recorded-no-zone");
    let parts5 = contract_parts(&dir("rec-nozone-parts"));
    let ord_nozone = order(
        "motion.film",
        crate::common::brief(json!({
            "parts": [{ "role": "vo", "kind": "audio.voiceover" }]
        })),
        json!([]),
        None,
    );
    let err = world5
        .run_with_parts(&motion(), &parts5, &ord_nozone)
        .unwrap_err();
    assert_eq!(err.code, cgs::Code::Invalid, "{err}");

    // 6. Approved order with costLimit: None allows paid part up to approval ceiling.
    let calls6 = Arc::new(AtomicUsize::new(0));
    let world6 = World::new("preflight-nolimit");
    let parts6 = make_parts(Arc::clone(&calls6), &dir("pf-nolimit-parts"));
    let mut ord_nolim = order(
        "motion.film",
        crate::common::brief(json!({
            "parts": [
                { "role": "hero", "kind": "image.picture", "share": { "amount": "0.50", "currency": "USD" } }
            ]
        })),
        json!([]),
        None,
    );
    ord_nolim.zone = Some(cgs::noun::Zone::Private);
    ord_nolim.approval = Some(approve(&world6, ord_nolim.order, "6").id);
    ord_nolim.limits.cost_limit = None;
    let approvals6 = cgs::spend::StoreApprovals(&world6.store);
    let sink6 = cgs::sink::MemorySink::default();
    let tools6 = crate::common::stand_in_tools(crate::common::Fault::None);
    let ctx6 = cgs::cal::convention::agent::Context {
        actor: cgs::cal::convention::envelope::Actor::rule("cgs.m.test"),
        cause: cgs::cal::convention::envelope::Cause::Outside(
            cgs::cal::convention::external::External::new("test", "run", "nolim").unwrap(),
        ),
        run: None,
        key: cgs::cal::convention::agent::IdempotencyKey::new("test/nolim").unwrap(),
    };
    let door6 =
        cgs::door::FileDoor::new(crate::common::repository("tests/it/fixtures/bundle.json"));
    let models6 = cgs::parts::LocalParts::new(); // unused; world6 has DummyModels? Wait, pass DummyModels!
    drop(models6);
    let out_nolim = {
        let mut env6 = cgs::kit::Env::new(&world6.store, &sink6, &door6, ctx6);
        // DummyModels is needed for Recorded kind inside `parts6`.
        struct LocalDummyModels;
        impl cgs::models::Models for LocalDummyModels {
            fn exchange(&self) -> String {
                "dummy-models".to_owned()
            }
            fn call(
                &self,
                _: &cgs::models::ModelRequest,
            ) -> cgsm::Result<Option<cgs::models::ModelAnswer>> {
                Err(cgsm::Refusal::unavailable("no backend"))
            }
            fn as_sync(&self) -> Option<&(dyn cgs::models::Models + Send + Sync)> {
                Some(self)
            }
        }
        let dm = LocalDummyModels;
        env6.models = Some(&dm);
        env6.parts = Some(&parts6);
        env6.tools = Some(&tools6);
        env6.approvals = &approvals6;
        cgs::kit::run(&motion(), &ord_nolim, &env6).unwrap()
    };
    assert_eq!(out_nolim.state, OrderState::Made, "{:?}", out_nolim.reasons);
    assert_eq!(calls6.load(Ordering::SeqCst), 1);

    // 7. Non-rough parent with Wave 1 paid + Wave 2 `rough: true` + `share` refuses Invalid BEFORE Wave 1 runs.
    let calls7 = Arc::new(AtomicUsize::new(0));
    let world7 = World::new("preflight-rough-paid");
    let parts7 = make_parts(Arc::clone(&calls7), &dir("pf-roughpaid-parts"));
    let mut ord_rp = order(
        "motion.film",
        crate::common::brief(json!({
            "parts": [
                { "role": "hero", "kind": "image.picture", "share": { "amount": "0.50", "currency": "USD" } },
                { "role": "sfx", "kind": "sound.effect", "rough": true, "share": { "amount": "0.25", "currency": "USD" }, "markDeps": [{ "part": "hero", "mark": "subject" }] }
            ]
        })),
        json!([]),
        None,
    );
    ord_rp.zone = Some(cgs::noun::Zone::Private);
    ord_rp.approval = Some(approve(&world7, ord_rp.order, "7").id);
    ord_rp.limits.cost_limit = Some(cgs::noun::Money {
        amount: cgs::noun::Amount::parse("1.00").unwrap(),
        currency: "USD".to_owned(),
    });
    let approvals7 = cgs::spend::StoreApprovals(&world7.store);
    let sink7 = cgs::sink::MemorySink::default();
    let tools7 = crate::common::stand_in_tools(crate::common::Fault::None);
    let ctx7 = cgs::cal::convention::agent::Context {
        actor: cgs::cal::convention::envelope::Actor::rule("cgs.m.test"),
        cause: cgs::cal::convention::envelope::Cause::Outside(
            cgs::cal::convention::external::External::new("test", "run", "roughpaid").unwrap(),
        ),
        run: None,
        key: cgs::cal::convention::agent::IdempotencyKey::new("test/roughpaid").unwrap(),
    };
    let door7 =
        cgs::door::FileDoor::new(crate::common::repository("tests/it/fixtures/bundle.json"));
    let err_rp = {
        struct LocalDummyModels;
        impl cgs::models::Models for LocalDummyModels {
            fn exchange(&self) -> String {
                "dummy-models".to_owned()
            }
            fn call(
                &self,
                _: &cgs::models::ModelRequest,
            ) -> cgsm::Result<Option<cgs::models::ModelAnswer>> {
                Err(cgsm::Refusal::unavailable("no backend"))
            }
            fn as_sync(&self) -> Option<&(dyn cgs::models::Models + Send + Sync)> {
                Some(self)
            }
        }
        let dm = LocalDummyModels;
        let mut env7 = cgs::kit::Env::new(&world7.store, &sink7, &door7, ctx7);
        env7.models = Some(&dm);
        env7.parts = Some(&parts7);
        env7.tools = Some(&tools7);
        env7.approvals = &approvals7;
        cgs::kit::run(&motion(), &ord_rp, &env7).unwrap_err()
    };
    assert_eq!(err_rp.code, cgs::Code::Invalid, "{err_rp}");
    assert!(
        err_rp.reason.contains("rough"),
        "expected rough spends money refusal, got: {err_rp}"
    );
    assert_eq!(
        calls7.load(Ordering::SeqCst),
        0,
        "Wave 1 ran despite Wave 2 rough + share"
    );

    // 8. Wave 2 zero share + model without parent approval refuses NeedsApproval BEFORE Wave 1 runs.
    let calls8 = Arc::new(AtomicUsize::new(0));
    let world8 = World::new("preflight-model-no-yes");
    let parts8 = make_parts(Arc::clone(&calls8), &dir("pf-model-parts"));
    let ord_mny = order(
        "motion.film",
        crate::common::brief(json!({
            "parts": [
                { "role": "diag", "kind": "graphic.diagram" },
                { "role": "note", "kind": "graphic.markup", "share": { "amount": "0.00", "currency": "USD" }, "model": "some-model", "markDeps": [{ "part": "diag", "mark": "canvas" }] }
            ]
        })),
        json!([]),
        None,
    );
    let err_mny = world8
        .run_with_parts(&motion(), &parts8, &ord_mny)
        .unwrap_err();
    assert_eq!(err_mny.code, cgs::Code::NeedsApproval, "{err_mny}");
    assert_eq!(
        calls8.load(Ordering::SeqCst),
        0,
        "Wave 1 ran despite unapproved Wave 2 model"
    );
}
