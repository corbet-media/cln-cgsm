//! Whole orders through the kit.

use cgs::reason::ReasonCode;
use cgs::store::{OrderState, Store, VersionQuery};
use cgsm::measure;
use serde_json::{Value, json};

use crate::common::{Fault, World, brief, bwrap_sandbox, dir, order};

const CUES: &str = "WEBVTT\n\n00:00.200 --> 00:01.800\nHello\n";

fn abandoned(name: &str, fault: Fault, over: Value) -> Vec<(String, ReasonCode)> {
    let world = World::new(name);
    let order = order("motion.film", brief(over), json!([]), None);
    let outcome = world.run(fault, &order).unwrap();
    assert_eq!(outcome.state, OrderState::Abandoned);
    let recipe = world.store.rounds(order.order).unwrap().unwrap();
    recipe.rounds[0]
        .verdict
        .reasons
        .iter()
        .map(|r| (r.check.clone(), r.code))
        .collect()
}

fn names(reasons: &[(String, ReasonCode)]) -> Vec<&str> {
    reasons.iter().map(|r| r.0.as_str()).collect()
}

#[test]
fn a_good_film_is_made_with_poster_and_sheet() {
    let world = World::new("good");
    let outcome = world
        .run(
            Fault::None,
            &order(
                "motion.film",
                brief(json!({ "captions": { "en": CUES } })),
                json!([]),
                None,
            ),
        )
        .unwrap();
    assert_eq!(outcome.state, OrderState::Made);
    let at = outcome.creations[0];
    let info = world
        .store
        .info(at.creation, VersionQuery::Version(at.version))
        .unwrap();
    let roles: Vec<_> = info
        .outputs
        .iter()
        .map(|o| (o.role.as_str(), o.descriptor.media_type.as_str()))
        .collect();
    assert_eq!(roles, [("film", "video/mp4"), ("poster", "image/png")]);
    assert_eq!(info.outputs[0].duration_ms, Some(2000));
    assert_eq!(info.captions.len(), 1);
    let settings = &world.store.recipe(at.creation, at.version).unwrap().rounds[0]
        .made
        .settings;
    assert_eq!(settings["engine"]["name"], "hyperframes");
    assert_eq!(settings["workers"], 3);
}

#[test]
fn the_sheet_has_the_colours_of_the_film() {
    let out = dir("colour");
    let film = out.join("red.mp4");
    let to = film.to_str().unwrap();
    crate::common::ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=0xc6402b:size=64x64:rate=30:duration=1",
        "-vf",
        "scale=out_color_matrix=bt709,format=yuv420p,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709",
        to,
    ]);
    let poster = out.join("poster.png");
    cgsm::generator::tile_in(&film, &[0], 1, None, &poster, bwrap_sandbox()).unwrap();
    let sheet = out.join("sheet.jpg");
    cgsm::generator::tile_in(&film, &[0, 1], 2, None, &sheet, bwrap_sandbox()).unwrap();
    let sample = |path: &std::path::Path| {
        std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-vf", "format=rgb24,crop=1:1:30:30", "-f", "rawvideo", "-"])
            .output()
            .unwrap()
            .stdout
    };
    let want = sample(&poster);
    let got = sample(&sheet);
    for (g, w) in got.iter().zip(&want) {
        assert!(g.abs_diff(*w) <= 4, "sheet={got:?} poster={want:?}");
    }
}

#[test]
fn sound_is_mixed_to_the_target_and_a_like_order_keeps_what_it_does_not_say() {
    let world = World::new("sound");
    let tone = world.sound("music", "sine=frequency=440:duration=3");
    let sound = json!([{ "role": "music", "gain": -3, "fadeIn": 0.2, "fadeOut": 0.5 }]);
    let first = order(
        "motion.film",
        brief(json!({ "sound": sound, "loudness": -16 })),
        json!([tone]),
        None,
    );
    let outcome = world.run(Fault::None, &first).unwrap();
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "{:?}",
        world.store.rounds(first.order)
    );
    let at = outcome.creations[0];
    let recipe = world.store.recipe(at.creation, at.version).unwrap();
    let measured = recipe.rounds[0].made.settings["loudness"]["integrated"]
        .as_f64()
        .unwrap();
    assert!((measured + 16.0).abs() <= 1.0, "{measured}");

    // The same film with other words: everything else, the sound input too, is the first one's.
    let words = json!({ "words": { "hello": "Grüezi" } });
    let second = order(
        "motion.film",
        words.as_object().unwrap().clone(),
        json!([]),
        Some(at),
    );
    let again = world.run(Fault::None, &second).unwrap();
    assert_eq!(again.state, OrderState::Made);
    assert_ne!(again.creations[0].creation, at.creation);
}

#[test]
fn a_sound_without_its_input_is_refused() {
    let world = World::new("missing");
    let order = order(
        "motion.film",
        brief(json!({ "sound": [{ "role": "music" }] })),
        json!([]),
        None,
    );
    let refusal = world.run(Fault::None, &order).unwrap_err();
    assert!(
        refusal.reason.contains("exactly one audio input"),
        "{refusal}"
    );
}

#[test]
fn a_brief_outside_its_schema_or_rules_is_refused() {
    let world = World::new("brief");
    for over in [
        json!({ "surprise": 1 }),
        json!({ "width": 321 }),
        json!({ "fps": 29 }),
        json!({ "seconds": 2.01 }),
    ] {
        let order = order("motion.film", brief(over.clone()), json!([]), None);
        assert!(world.run(Fault::None, &order).is_err(), "{over}");
    }
}

#[test]
fn each_fault_of_a_film_abandons_the_order_with_its_check() {
    let found = abandoned("page", Fault::PageProblem, json!({}));
    assert_eq!(
        found,
        [
            ("cgs.format".to_owned(), ReasonCode::Format),
            ("m.page".to_owned(), ReasonCode::TextUnreadable),
        ]
    );
    assert_eq!(
        names(&abandoned("size", Fault::WrongSize, json!({}))),
        ["m.picture"]
    );
    assert_eq!(
        names(&abandoned("short", Fault::Short, json!({}))),
        ["m.duration"]
    );
    assert_eq!(
        names(&abandoned("empty", Fault::Empty, json!({}))),
        ["m.empty"]
    );
    let late = json!({ "captions": { "en": "WEBVTT\n\n00:00.200 --> 00:05.000\nlate\n" } });
    assert_eq!(
        names(&abandoned("captions", Fault::None, late)),
        ["m.captions"]
    );
}

#[test]
fn a_scene_that_breaks_our_rules_is_abandoned_even_when_it_cannot_be_drawn() {
    let program = json!({ "program": {
        "index.html": { "text": "<body><div id=\"film\"></div><script>window.film = { seek(t) { Math.random(); } };</script></body>" }
    } });
    assert_eq!(
        names(&abandoned("rules", Fault::None, program.clone())),
        ["cgs.format", "m.rules"]
    );
    let found = abandoned("undrawable", Fault::CannotDraw, program);
    assert!(names(&found).contains(&"m.rules"), "{found:?}");
    // Without a finding, an engine that cannot draw is a refusal.
    let world = World::new("broken");
    let order = order("motion.film", brief(json!({})), json!([]), None);
    assert!(world.run(Fault::CannotDraw, &order).is_err());
}

#[test]
fn a_silent_sound_is_abandoned() {
    let world = World::new("silent");
    let nothing = world.sound("music", "anullsrc=duration=3");
    let order = order(
        "motion.film",
        brief(json!({ "sound": [{ "role": "music" }] })),
        json!([nothing]),
        None,
    );
    let outcome = world.run(Fault::None, &order).unwrap();
    assert_eq!(outcome.state, OrderState::Abandoned);
    assert!(
        outcome
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Silence),
        "{:?}",
        outcome.reasons
    );
}

#[test]
fn draft_strip_stills_and_check_work_from_a_folder() {
    let out = dir("commands");
    let folder = out.join("hello");
    std::fs::create_dir_all(folder.join("sound")).unwrap();
    for name in ["index.html", "look.css", "scene.js", "words.js"] {
        std::fs::copy(
            crate::common::repository("examples/hello").join(name),
            folder.join(name),
        )
        .unwrap();
    }
    let film = json!({
        "title": "Hello", "alt": { "en": "x" }, "width": 320, "height": 180, "fps": 30, "seconds": 2,
        "poster": 1, "sound": [{ "role": "music" }],
        "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
    });
    std::fs::write(folder.join("film.json"), film.to_string()).unwrap();
    crate::common::ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=duration=2",
        folder.join("sound/music.wav").to_str().unwrap(),
    ]);

    let cgsm_bin = env!("CARGO_BIN_EXE_cgsm");
    let eng_dir = out.join("eng");
    crate::common::write_stand_in_engine(&eng_dir, None, None);

    let folder = folder.to_str().unwrap().to_owned();
    let run = |args: &[&str]| {
        let mut cmd = std::process::Command::new(cgsm_bin);
        cmd.env("CGSM_ENGINE", &eng_dir)
            .env(
                "CGSM_TOOL_HYPERFRAMES",
                env!("CARGO_BIN_EXE_cgsm-hyperframes"),
            )
            .args(args);
        if !bwrap_sandbox() {
            cmd.env("CGSM_SANDBOX", "none");
        }
        let out = cmd.output().unwrap();
        (
            out.status.code().unwrap_or(1) as u8,
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let file = |name: &str| out.join(name).to_str().unwrap().to_owned();

    assert_eq!(run(&["check", &folder]).0, 0);
    assert_eq!(
        run(&["stills", &folder, "--at", "0,1.5", "--out", &file("stills")]).0,
        0
    );
    assert!(out.join("stills/at-1.5s.png").is_file());
    let (code, _, err) = run(&[
        "strip",
        &folder,
        "--from",
        "0.5",
        "--to",
        "1",
        "--out",
        &file("strip.png"),
    ]);
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = run(&[
        "draft",
        &folder,
        "--from",
        "0.5",
        "--to",
        "1.5",
        "--out",
        &file("draft.mp4"),
    ]);
    assert_eq!(code, 0, "{err}");
    let draft = out.join("draft.mp4");
    let picture = measure::picture_in(&draft, bwrap_sandbox()).unwrap();
    assert_eq!(
        (picture.width, picture.height, picture.frames),
        (160, 90, 30)
    );
    assert!(measure::has_audio_in(&draft, bwrap_sandbox()).unwrap());
    assert_eq!(run(&["pack", &folder, "--out", &file("order.json")]).0, 0);
    let order: cgs::noun::Order =
        serde_json::from_slice(&std::fs::read(file("order.json")).unwrap()).unwrap();
    assert!(order.brief["program"]["sound/music.wav"].is_null());
    assert_eq!(order.brief["words"]["hello"], "Hello");
    assert_eq!(run(&["check"]).0, 2);
}

#[test]
fn invented_second_tool_and_candidates_comparison_work_without_changing_src() {
    use cgs::kit::Generator;
    use cgs::tools::{ToolBuilt, ToolCatalog, ToolFacts};

    let default_toml = include_str!("../../tools/default.toml");
    let hf_toml = include_str!("../../tools/hyperframes/tool.toml");
    let inv_toml = r#"
contract = 1
name = "invented"
version = "2.3.4"
license = "MIT"
state = "ready"
needs = []
kinds = ["motion.film"]

[uses.further]

[uses.less_far]
"#;

    struct WithInventedTool {
        inner: cgsm::generator::Motion,
        catalog: ToolCatalog,
    }
    impl Generator for WithInventedTool {
        fn takes_files(&self) -> bool {
            true
        }
        fn declaration(&self) -> cgs::noun::Declaration {
            self.inner.declaration()
        }
        fn corrects_itself(&self) -> bool {
            self.inner.corrects_itself()
        }
        fn uses(&self) -> cgsm::Result<Option<cgs::descriptions::Uses>> {
            self.inner.uses()
        }
        fn tools(&self) -> cgsm::Result<Option<ToolCatalog>> {
            Ok(Some(self.catalog.clone()))
        }
        fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
            self.inner.checks()
        }
        fn build_commit(&self) -> Option<&'static str> {
            self.inner.build_commit()
        }
        fn assemble(&self, make: &cgs::kit::Make<'_>) -> cgsm::Result<cgs::kit::Made> {
            self.inner.assemble(make)
        }
    }

    let catalog = ToolCatalog::from_texts(
        default_toml,
        &[("hyperframes", hf_toml), ("invented", inv_toml)],
    )
    .unwrap();
    let generator = WithInventedTool {
        inner: cgsm::generator::Motion::new().with_sandbox(bwrap_sandbox()),
        catalog,
    };

    let render_stub = |label: &'static str| {
        move |plan_val: &Value, out_dir: &std::path::Path| -> cgsm::Result<ToolBuilt> {
            std::fs::create_dir_all(out_dir).unwrap();
            let plan: cgsm::plan::MotionPlan = serde_json::from_value(plan_val.clone()).unwrap();
            let result = match plan.mode {
                cgsm::plan::PlanMode::Check | cgsm::plan::PlanMode::Stills => {
                    json!({ "page": [], "stills": [] })
                }
                cgsm::plan::PlanMode::Render => {
                    let mp4 = out_dir.join("film.mp4");
                    crate::common::test_film_cadence(
                        &mp4,
                        plan.width,
                        plan.height,
                        plan.fps,
                        plan.seconds,
                        false,
                        plan.cadence_step,
                    );
                    json!({ "page": [], "filmPath": "film.mp4", "note": label })
                }
            };
            std::fs::write(out_dir.join("result.json"), result.to_string()).unwrap();
            Ok(ToolBuilt {
                result,
                out_dir: out_dir.to_owned(),
            })
        }
    };

    let tools = cgs::tools::LocalTools::new()
        .register(
            "hyperframes",
            Ok(ToolFacts {
                name: "hyperframes".to_owned(),
                version: "0.10.78".to_owned(),
                extra: Default::default(),
            }),
            render_stub("hf"),
        )
        .register(
            "invented",
            Ok(ToolFacts {
                name: "invented".to_owned(),
                version: "2.3.4".to_owned(),
                extra: Default::default(),
            }),
            render_stub("inv"),
        );

    let world = World::new("invented-tool");

    // 1. Order explicitly asking for the invented second tool.
    let mut ord_inv = order("motion.film", brief(json!({})), json!([]), None);
    ord_inv.tool = Some("invented".to_owned());
    let out_inv = world.run_with_tools(&generator, &tools, &ord_inv).unwrap();
    assert_eq!(out_inv.state, OrderState::Made, "{:?}", out_inv.reasons);
    let at_inv = out_inv.creations[0];
    let info_inv = world
        .store
        .info(
            at_inv.creation,
            cgs::store::VersionQuery::Version(at_inv.version),
        )
        .unwrap();
    assert_eq!(
        info_inv.tool.as_ref().map(|t| t.name.as_str()),
        Some("invented")
    );

    // 2. Order comparing `tools: ["hyperframes", "invented"]` with `candidates: 2`.
    let mut ord_cmp = order("motion.film", brief(json!({})), json!([]), None);
    ord_cmp.tools = vec!["hyperframes".to_owned(), "invented".to_owned()];
    ord_cmp.candidates = Some(2);
    let out_cmp = world.run_with_tools(&generator, &tools, &ord_cmp).unwrap();
    assert_eq!(
        out_cmp.state,
        OrderState::NeedsChoice,
        "{:?}",
        out_cmp.reasons
    );
    let cand_tools: Vec<String> = out_cmp
        .candidates
        .iter()
        .filter_map(|c| {
            world
                .store
                .info(c.creation, cgs::store::VersionQuery::Version(c.version))
                .ok()
                .and_then(|i| i.tool.map(|t| t.name))
        })
        .collect();
    assert!(
        cand_tools.iter().any(|t| t == "hyperframes"),
        "{cand_tools:?}"
    );
    assert!(cand_tools.iter().any(|t| t == "invented"), "{cand_tools:?}");
}

#[test]
fn the_page_is_given_the_designs_faces_as_files() {
    let design = crate::common::with_fonts(&json!({
        "contract": 1,
        "query": { "kind": "motion.film" },
        "layers": [],
        "pieces": [],
        "entries": {}
    }));
    let fonts = cgs::faces::Fonts::new(&design, &Default::default()).unwrap();
    let html = "<!doctype html><html><head><style>body{}</style></head><body><div id=\"film\"></div></body></html>";
    let mut files =
        std::collections::BTreeMap::from([("index.html".to_owned(), html.as_bytes().to_vec())]);
    cgsm::program::add_faces(&mut files, &fonts).unwrap();
    // index.html and the three faces.
    assert_eq!(files.len(), 4);
    let page = String::from_utf8(files["index.html"].clone()).unwrap();
    assert!(page.contains("<head><style>\n@font-face"), "{page}");
    assert!(page.contains("font-family:\"Noto Sans Mono\""), "{page}");
    for path in files.keys().filter(|path| *path != "index.html") {
        assert!(path.starts_with("design-fonts/"), "{path}");
        assert!(page.contains(path.as_str()), "{path}");
    }
}
