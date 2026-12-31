//! A stand-in engine that writes a small film with ffmpeg, a maker of sounds and a world to run
//! orders in.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use cgs::cal::convention::agent::{Context, IdempotencyKey};
use cgs::cal::convention::envelope::{Actor, Cause};
use cgs::cal::convention::external::External;
use cgs::descriptions::EntryView;
use cgs::door::{Bundle, Door, EntryState, FileDoor, Query, ResolvedField};
use cgs::kit::{self, Check, Env, Generator, Made, MadeCaption, MadeOutput, Make, Outcome};
use cgs::noun::{
    By, Declaration, Determinism, Digest, KindDecl, Mark, MarkDecl, MarkKind, MarkPosition, Order,
    OrderId, Pixels, Rights, Styles, VersionRef,
};
use cgs::parts::{LocalParts, Parts};
use cgs::sink::MemorySink;
use cgs::store::FsStore;
use cgs::tools::{LocalTools, ToolBuilt, ToolFacts, ToolsPort};
use cgsm::Result;
use cgsm::generator::Motion;
use cgsm::plan::{MotionPlan, PlanMode, Problem};
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fault {
    #[default]
    None,
    PageProblem,
    WrongSize,
    Short,
    Empty,
    CannotDraw,
}

/// Builds a `LocalTools` stand-in mimicking `hyperframes` (plus `invented` optional) with ffmpeg.
pub fn stand_in_tools(fault: Fault) -> LocalTools {
    let mut extra = Map::new();
    extra.insert("browser".to_owned(), json!("none"));
    extra.insert("raster".to_owned(), json!("cpu"));
    extra.insert("sandbox".to_owned(), json!("none"));
    extra.insert("workers".to_owned(), json!(3));

    LocalTools::new().register(
        "hyperframes",
        Ok(ToolFacts {
            name: "hyperframes".to_owned(),
            version: "1".to_owned(),
            extra,
        }),
        move |plan_val, out_dir| {
            let plan: MotionPlan = serde_json::from_value(plan_val.clone()).unwrap();
            let result = match plan.mode {
                PlanMode::Check => {
                    let page = if fault == Fault::PageProblem {
                        vec![Problem {
                            area: "contrast".to_owned(),
                            code: "contrast_low".to_owned(),
                            message: "hard to read".to_owned(),
                            selector: Some("#hello".to_owned()),
                            second: Some(1.0),
                        }]
                    } else {
                        Vec::new()
                    };
                    json!({ "page": page })
                }
                PlanMode::Stills => {
                    std::fs::create_dir_all(out_dir).unwrap();
                    let mut stills = Vec::with_capacity(plan.at.len());
                    for t in &plan.at {
                        let name = format!("at-{t}s.png");
                        let path = out_dir.join(&name);
                        let source = format!("testsrc2=size={}x{}", plan.width, plan.height);
                        ffmpeg(&[
                            "-f",
                            "lavfi",
                            "-i",
                            &source,
                            "-frames:v",
                            "1",
                            path.to_str().unwrap(),
                        ]);
                        stills.push(name);
                    }
                    json!({ "page": [], "stills": stills })
                }
                PlanMode::Render => {
                    if fault == Fault::CannotDraw {
                        return Err(cgsm::Refusal::unavailable("the stand-in cannot draw"));
                    }
                    std::fs::create_dir_all(out_dir).unwrap();
                    let mut seconds = plan.span.map_or(plan.seconds, |[from, to]| to - from);
                    if fault == Fault::Short {
                        seconds /= 2.0;
                    }
                    let width = if fault == Fault::WrongSize {
                        plan.width / 2
                    } else {
                        plan.width
                    };
                    let out = out_dir.join("film.mp4");
                    test_film_cadence(
                        &out,
                        width,
                        plan.height,
                        plan.fps,
                        seconds,
                        fault == Fault::Empty,
                        plan.cadence_step,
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

/// Probes once whether this host can run `bwrap` with user/pid/net/ipc/uts namespaces.
pub fn cage_supported() -> std::result::Result<(), &'static str> {
    static SUPPORTED: OnceLock<std::result::Result<(), String>> = OnceLock::new();
    SUPPORTED
        .get_or_init(|| {
            let true_bin = cgsm::cage::helper("true")
                .map_err(|e| format!("no `true` helper for cage probe: {e}"))?;
            let work = cgs::process::TempDir::new("cage-probe")
                .map_err(|e| format!("cannot create cage probe dir: {e}"))?;
            cgsm::cage::Cage::new(work.path(), true)
                .checked(&true_bin.to_string_lossy(), &[], Duration::from_secs(10))
                .map(|_| ())
                .map_err(|e| e.reason)
        })
        .as_ref()
        .map(|_| ())
        .map_err(String::as_str)
}

/// Checks whether this host supports the `bwrap` cage; if not, prints `NOT RUN: <why>` and
/// returns `false`.
pub fn require_cage() -> bool {
    match cage_supported() {
        Ok(()) => true,
        Err(why) => {
            println!("NOT RUN: {why}");
            false
        }
    }
}

/// Returns `true` when this host can create `bwrap` cages.
pub fn bwrap_sandbox() -> bool {
    cage_supported().is_ok()
}

/// Builds a `Motion` generator using the host's supported sandbox mode.
pub fn motion() -> Motion {
    Motion::new().with_sandbox(bwrap_sandbox())
}

pub fn ffmpeg(args: &[&str]) {
    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-nostdin",
            "-y",
            "-v",
            "error",
            "-threads",
            "1",
            "-filter_threads",
            "1",
        ])
        .args(args)
        .status()
        .expect("ffmpeg runs");
    assert!(status.success(), "ffmpeg {args:?}");
}

/// A moving test picture in BT.709, or with a stretch of one colour.
pub fn test_film_cadence(
    out: &Path,
    width: u32,
    height: u32,
    fps: u32,
    seconds: f64,
    empty: bool,
    cadence_step: u32,
) {
    let source = if empty {
        format!("color=c=red:size={width}x{height}:rate={fps}:duration={seconds}")
    } else {
        format!("testsrc2=size={width}x{height}:rate={fps}:duration={seconds}")
    };
    let mut filters = Vec::new();
    if cadence_step > 1 {
        filters.push(format!("fps={fps}/{cadence_step},fps={fps}"));
    }
    filters.push(
        "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p"
            .to_owned(),
    );
    let filter = filters.join(",");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        &source,
        "-vf",
        &filter,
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
        "-threads",
        "1",
        "-fflags",
        "+bitexact",
        "-flags:v",
        "+bitexact",
        out.to_str().unwrap(),
    ]);
}

pub fn test_film(out: &Path, width: u32, height: u32, fps: u32, seconds: f64, empty: bool) {
    test_film_cadence(out, width, height, fps, seconds, empty, 1);
}

/// Makes tones, so that the store holds sounds an order can name.
struct Tones;

impl Generator for Tones {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: cgs::CONTRACT,
            letter: "a".to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: "audio.tone".to_owned(),
                brief: json!({ "type": "object" }),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: Vec::new(),
                marks: Vec::new(),
                rough: false,
            }],
            checks: Vec::new(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn assemble(&self, make: &Make<'_>) -> Result<Made> {
        let dir = dir("tone");
        let path = dir.join("tone.wav");
        let source = make.order.brief["source"].as_str().unwrap();
        ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            source,
            "-fflags",
            "+bitexact",
            path.to_str().unwrap(),
        ]);
        Ok(Made {
            outputs: vec![MadeOutput {
                role: "tone".to_owned(),
                bytes: std::fs::read(path).unwrap(),
                media_type: "audio/wav".to_owned(),
                pixels: None,
                duration_ms: None,
            }],
            alt: BTreeMap::new(),
            captions: Vec::new(),
            language: None,
            rights: Rights {
                holder: "The test".to_owned(),
                license: "LicenseRef-Test".to_owned(),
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

    fn checks(&self) -> Vec<Box<dyn Check>> {
        Vec::new()
    }
}

/// A fresh folder inside `target/`.
pub fn dir(name: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "{name}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn repository(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// A small brief with the given members laid over it.
pub fn brief(over: Value) -> Map<String, Value> {
    let script = "window.film = { seek(t) { document.body.dataset.t = String(t); } };";
    let mut brief = json!({
        "title": "Hello",
        "alt": { "en": "A test film." },
        "width": 320,
        "height": 180,
        "fps": 30,
        "seconds": 2,
        "poster": 1,
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        },
        "words": { "hello": "Hello" },
        "program": {
            "index.html": { "text": "<!doctype html><body><div id=\"film\"></div><script src=\"scene.js\"></script></body>" },
            "scene.js": { "text": script }
        }
    });
    let map = brief.as_object_mut().unwrap();
    for (key, value) in over.as_object().unwrap() {
        map.insert(key.clone(), value.clone());
    }
    map.clone()
}

pub fn order(
    kind: &str,
    brief: Map<String, Value>,
    inputs: Value,
    like: Option<VersionRef>,
) -> Order {
    let mut order = json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": kind,
        "brief": brief,
        "inputs": inputs,
        "requestedAt": "2027-01-04T09:00:00.000Z[Europe/Zurich]"
    });
    if let Some(like) = like {
        order["like"] = json!(like);
    }
    serde_json::from_value(order).unwrap()
}

struct DummyPart {
    kind: &'static str,
    letter: &'static str,
}

impl Generator for DummyPart {
    fn declaration(&self) -> Declaration {
        let marks = match self.kind {
            k if k.starts_with("graphic.") => vec![MarkDecl::new("canvas", MarkKind::Place)],
            "image.picture" => vec![MarkDecl::new("subject", MarkKind::Place)],
            "sound.effect" | "audio.voiceover" => vec![MarkDecl::new("hit", MarkKind::Time)],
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

    fn assemble(&self, make: &Make<'_>) -> Result<Made> {
        let (outputs, captions, marks, alt) = match self.kind {
            k if k.starts_with("graphic.") => (
                vec![MadeOutput {
                    role: "graphic".to_owned(),
                    bytes: br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect width="100" height="100" fill="#2563eb"/></svg>"##.to_vec(),
                    media_type: "image/svg+xml".to_owned(),
                    pixels: Some(Pixels { width: 100, height: 100 }),
                    duration_ms: None,
                }],
                Vec::new(),
                vec![Mark {
                    id: "canvas".to_owned(),
                    kind: MarkKind::Place,
                    position: MarkPosition::Coords(vec![0, 0, 100, 100]),
                    length: None,
                    words: None,
                }],
                BTreeMap::from([("en".to_owned(), format!("Stand-in {k}"))]),
            ),
            "image.picture" => {
                let d = dir("dummy-png");
                let p = d.join("pic.png");
                ffmpeg(&[
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=0x334155:size=16x16:d=0.1",
                    "-frames:v",
                    "1",
                    p.to_str().unwrap(),
                ]);
                (
                    vec![MadeOutput {
                        role: "picture".to_owned(),
                        bytes: std::fs::read(&p).unwrap(),
                        media_type: "image/png".to_owned(),
                        pixels: Some(Pixels { width: 16, height: 16 }),
                        duration_ms: None,
                    }],
                    Vec::new(),
                    vec![Mark {
                        id: "subject".to_owned(),
                        kind: MarkKind::Place,
                        position: MarkPosition::Coords(vec![2, 2, 12, 12]),
                        length: None,
                        words: None,
                    }],
                    BTreeMap::from([("en".to_owned(), "Stand-in picture".to_owned())]),
                )
            }
            "sound.effect" | "audio.voiceover" => {
                let role = if self.kind == "audio.voiceover" {
                    "audio"
                } else {
                    "effect"
                };
                let d = dir("dummy-wav");
                let p = d.join("part.wav");
                ffmpeg(&[
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:sample_rate=48000:duration=0.8",
                    "-c:a",
                    "pcm_s16le",
                    "-fflags",
                    "+bitexact",
                    p.to_str().unwrap(),
                ]);
                let captions = if self.kind == "audio.voiceover" {
                    vec![MadeCaption {
                        language: "en".to_owned(),
                        bytes: b"WEBVTT\n\n00:00.200 --> 00:00.800\nVoiceover caption\n".to_vec(),
                    }]
                } else {
                    Vec::new()
                };
                (
                    vec![MadeOutput {
                        role: role.to_owned(),
                        bytes: std::fs::read(&p).unwrap(),
                        media_type: "audio/wav".to_owned(),
                        pixels: None,
                        duration_ms: Some(800),
                    }],
                    captions,
                    vec![Mark {
                        id: "hit".to_owned(),
                        kind: MarkKind::Time,
                        position: MarkPosition::Number(200),
                        length: None,
                        words: None,
                    }],
                    BTreeMap::new(),
                )
            }
            _ => unreachable!(),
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
            settings: Map::new(),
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

pub fn default_parts(root: &Path) -> LocalParts {
    LocalParts::new()
        .register(
            "cgsg",
            root.join("p-g-chart"),
            DummyPart {
                kind: "graphic.chart",
                letter: "g",
            },
        )
        .register(
            "cgsg",
            root.join("p-g-diag"),
            DummyPart {
                kind: "graphic.diagram",
                letter: "g",
            },
        )
        .register(
            "cgsg",
            root.join("p-g-icon"),
            DummyPart {
                kind: "graphic.icon",
                letter: "g",
            },
        )
        .register(
            "cgsg",
            root.join("p-g-card"),
            DummyPart {
                kind: "graphic.card",
                letter: "g",
            },
        )
        .register(
            "cgsg",
            root.join("p-g-diag"),
            DummyPart {
                kind: "graphic.markup",
                letter: "g",
            },
        )
        .register(
            "cgsi",
            root.join("p-i"),
            DummyPart {
                kind: "image.picture",
                letter: "i",
            },
        )
        .register(
            "cgsz",
            root.join("p-z"),
            DummyPart {
                kind: "sound.effect",
                letter: "z",
            },
        )
        .register(
            "cgsa",
            root.join("p-a"),
            DummyPart {
                kind: "audio.voiceover",
                letter: "a",
            },
        )
}

pub struct World {
    pub store: FsStore,
    sink: MemorySink,
    door: FileDoor,
    parts_dir: PathBuf,
}

impl World {
    pub fn new(name: &str) -> World {
        World {
            store: FsStore::new(dir(name)),
            sink: MemorySink::default(),
            door: fixture_door(),
            parts_dir: dir(&format!("{name}-parts")),
        }
    }

    pub fn run_generator(&self, generator: &dyn Generator, order: &Order) -> Result<Outcome> {
        self.run_with_door_and_generator(generator, &self.door, order)
    }

    pub fn run_with_door(&self, door: &dyn Door, order: &Order) -> Result<Outcome> {
        self.run_with_door_and_generator(&motion(), door, order)
    }

    pub fn run_with_parts(
        &self,
        generator: &dyn Generator,
        parts: &dyn Parts,
        order: &Order,
    ) -> Result<Outcome> {
        let tools = stand_in_tools(Fault::None);
        let context = Context {
            actor: Actor::rule("cgs.m.test"),
            cause: Cause::Outside(External::new("test", "run", &order.order.to_string()).unwrap()),
            run: None,
            key: IdempotencyKey::new(&format!("test/{}", order.order)).unwrap(),
        };
        let mut env = Env::new(&self.store, &self.sink, &self.door, context);
        env.models = Some(&DUMMY_MODELS);
        env.parts = Some(parts);
        env.tools = Some(&tools);
        kit::run(generator, order, &env)
    }

    pub fn run_with_parts_and_tools(
        &self,
        generator: &dyn Generator,
        parts: &dyn Parts,
        tools: &dyn ToolsPort,
        order: &Order,
    ) -> Result<Outcome> {
        let context = Context {
            actor: Actor::rule("cgs.m.test"),
            cause: Cause::Outside(External::new("test", "run", &order.order.to_string()).unwrap()),
            run: None,
            key: IdempotencyKey::new(&format!("test/{}", order.order)).unwrap(),
        };
        let mut env = Env::new(&self.store, &self.sink, &self.door, context);
        env.models = Some(&DUMMY_MODELS);
        env.parts = Some(parts);
        env.tools = Some(tools);
        kit::run(generator, order, &env)
    }

    pub fn run_with_tools(
        &self,
        generator: &dyn Generator,
        tools: &dyn ToolsPort,
        order: &Order,
    ) -> Result<Outcome> {
        let parts = default_parts(&self.parts_dir);
        let context = Context {
            actor: Actor::rule("cgs.m.test"),
            cause: Cause::Outside(External::new("test", "run", &order.order.to_string()).unwrap()),
            run: None,
            key: IdempotencyKey::new(&format!("test/{}", order.order)).unwrap(),
        };
        let mut env = Env::new(&self.store, &self.sink, &self.door, context);
        env.models = Some(&DUMMY_MODELS);
        env.parts = Some(&parts);
        env.tools = Some(tools);
        kit::run(generator, order, &env)
    }

    pub fn run_with_door_and_generator(
        &self,
        generator: &dyn Generator,
        door: &dyn Door,
        order: &Order,
    ) -> Result<Outcome> {
        let parts = default_parts(&self.parts_dir);
        let tools = stand_in_tools(Fault::None);
        let context = Context {
            actor: Actor::rule("cgs.m.test"),
            cause: Cause::Outside(External::new("test", "run", &order.order.to_string()).unwrap()),
            run: None,
            key: IdempotencyKey::new(&format!("test/{}", order.order)).unwrap(),
        };
        let mut env = Env::new(&self.store, &self.sink, door, context);
        env.models = Some(&DUMMY_MODELS);
        env.parts = Some(&parts);
        env.tools = Some(&tools);
        kit::run(generator, order, &env)
    }

    pub fn run_with_door_and_cdsq(
        &self,
        generator: &dyn Generator,
        door: &dyn Door,
        cdsq: &Path,
        order: &Order,
    ) -> Result<Outcome> {
        let parts = default_parts(&self.parts_dir);
        let tools = stand_in_tools(Fault::None);
        let context = Context {
            actor: Actor::rule("cgs.m.test"),
            cause: Cause::Outside(External::new("test", "run", &order.order.to_string()).unwrap()),
            run: None,
            key: IdempotencyKey::new(&format!("test/{}", order.order)).unwrap(),
        };
        let mut env = Env::new(&self.store, &self.sink, door, context);
        env.models = Some(&DUMMY_MODELS);
        env.parts = Some(&parts);
        env.tools = Some(&tools);
        env.cdsq = Some(cdsq.to_path_buf());
        kit::run(generator, order, &env)
    }

    pub fn run(&self, fault: Fault, order: &Order) -> Result<Outcome> {
        let tools = stand_in_tools(fault);
        self.run_with_tools(&motion(), &tools, order)
    }

    /// A tone in the store, as an input of the role.
    pub fn sound(&self, role: &str, source: &str) -> Value {
        let brief = json!({ "source": source }).as_object().unwrap().clone();
        let made = self
            .run_generator(&Tones, &order("audio.tone", brief, json!([]), None))
            .unwrap();
        let at = made.creations[0];
        json!({ "role": role, "creation": at.creation, "version": at.version })
    }
}

struct DummyModels;

impl cgs::models::Models for DummyModels {
    fn exchange(&self) -> String {
        "dummy-models".to_owned()
    }

    fn call(
        &self,
        _request: &cgs::models::ModelRequest,
    ) -> Result<Option<cgs::models::ModelAnswer>> {
        Err(cgsm::Refusal::unavailable(
            "dummy test models port has no cai backend",
        ))
    }

    fn as_sync(&self) -> Option<&(dyn cgs::models::Models + Send + Sync)> {
        Some(self)
    }
}

static DUMMY_MODELS: DummyModels = DummyModels;

pub struct StaticDoor(pub Value);

/// The answer saved with the test fonts and their files, as `cds door --files` would give it.
pub fn saved_door(answer: &Value) -> FileDoor {
    FileDoor::new(saved_door_file(answer))
}

fn saved_door_file(answer: &Value) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("door-{}-{next}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let saved = dir.join("door.json");
    cgs_testfonts::save(&saved, answer, &[]).unwrap();
    saved
}

/// The saved answer of `tests/it/fixtures/bundle.json` with the test fonts.
pub fn fixture_door() -> FileDoor {
    FileDoor::new(fixture_door_file())
}

/// [`fixture_door`] as a path, for a program that is told `--door`.
pub fn fixture_door_file() -> PathBuf {
    let answer = std::fs::read_to_string(repository("tests/it/fixtures/bundle.json")).unwrap();
    saved_door_file(&serde_json::from_str(&answer).unwrap())
}

pub fn with_fonts(answer: &Value) -> Bundle {
    let query = Query {
        kind: "motion.film".to_owned(),
        style: None,
        preset: None,
        client: None,
        campaign: None,
        entries: Default::default(),
        files: true,
    };
    saved_door(answer).bundle(&query).unwrap()
}

impl Door for StaticDoor {
    fn bundle(&self, _query: &Query) -> Result<Bundle> {
        Ok(with_fonts(&self.0))
    }
}

pub fn entry_from_toml(piece: &str, _category: &str, name: &str, toml_text: &str) -> Value {
    let table: toml::Table = toml_text.parse().unwrap();
    let about = table.get("about").and_then(|v| v.as_str()).unwrap_or(name);
    let fields_tbl = table
        .get("fields")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();
    let mut fields = Vec::new();
    for (fid, val) in fields_tbl {
        let jval = serde_json::to_value(val).unwrap();
        fields.push(json!({
            "id": fid,
            "value": jval,
            "level": name,
            "about": format!("field {fid}")
        }));
    }
    let digest = Digest::of(toml_text.as_bytes());
    json!({
        "piece": piece,
        "commit": "4444444444444444444444444444444444444444",
        "digest": digest.as_str(),
        "asked": name,
        "resolved": name,
        "about": about,
        "state": "draft",
        "fields": fields,
        "words": [],
        "examples": []
    })
}

pub fn entry_view_from_toml(piece: &str, category: &str, name: &str, toml_text: &str) -> EntryView {
    let table: toml::Table = toml_text.parse().unwrap();
    let about = table
        .get("about")
        .and_then(|v| v.as_str())
        .unwrap_or(name)
        .to_owned();
    let fields_tbl = table
        .get("fields")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();
    let fields = fields_tbl
        .into_iter()
        .map(|(fid, val)| ResolvedField {
            id: fid.clone(),
            value: Some(serde_json::to_value(val).unwrap()),
            unit: None,
            category: None,
            level: name.to_owned(),
            about: format!("field {fid}"),
            value_about: None,
            example: None,
        })
        .collect();
    EntryView {
        category: category.to_owned(),
        piece: piece.to_owned(),
        commit: "4444444444444444444444444444444444444444".to_owned(),
        digest: Digest::of(toml_text.as_bytes()).to_string(),
        asked: name.to_owned(),
        resolved: name.to_owned(),
        about,
        state: EntryState::Draft,
        fallbacks: Vec::new(),
        fields,
        parts: Vec::new(),
        words: Vec::new(),
        examples: Vec::new(),
        references: BTreeMap::new(),
    }
}

pub fn hyperframes_options() -> Value {
    serde_json::from_str(include_str!("../../tools/hyperframes/options.json"))
        .expect("valid tools/hyperframes/options.json")
}

/// Writes a `CGSM_ENGINE` directory backed directly by `line/engine` + `tools/hyperframes/options.json`.
pub fn write_stand_in_engine(
    engine_home: &Path,
    check_body_sh: Option<&str>,
    render_body_sh: Option<&str>,
) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let opts = hyperframes_options();
    let version = opts["version"].as_str().unwrap();
    let ffmpeg_bin = cgsm::cage::helper("ffmpeg").expect("ffmpeg helper");

    let hf_bin = engine_home.join("engine/node_modules/.bin");
    let pkg_dir = engine_home.join("engine/node_modules/hyperframes");
    let browser_dir = engine_home.join("browser/chrome-headless-shell/linux-1.0/linux64");
    std::fs::create_dir_all(&hf_bin).unwrap();
    std::fs::create_dir_all(&pkg_dir).unwrap();
    std::fs::create_dir_all(&browser_dir).unwrap();
    std::fs::write(
        pkg_dir.join("package.json"),
        format!(r#"{{"version":"{version}"}}"#),
    )
    .unwrap();
    std::fs::write(
        hf_bin.join("options.json"),
        include_str!("../../tools/hyperframes/options.json"),
    )
    .unwrap();
    std::fs::write(
        hf_bin.join("ffmpeg.path"),
        format!("{}\n", ffmpeg_bin.display()),
    )
    .unwrap();
    std::fs::write(browser_dir.join("chrome-headless-shell"), b"stub").unwrap();
    if let Some(body) = check_body_sh {
        std::fs::write(hf_bin.join("test-check.sh"), body).unwrap();
    }
    if let Some(body) = render_body_sh {
        std::fs::write(hf_bin.join("test-render.sh"), body).unwrap();
    }

    let hf = hf_bin.join("hyperframes");
    std::fs::write(&hf, include_str!("../../line/engine")).unwrap();
    std::fs::set_permissions(&hf, std::fs::Permissions::from_mode(0o755)).unwrap();
    hf
}
