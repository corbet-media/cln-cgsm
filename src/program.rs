//! The program folder, brief schema, all-faults-at-once validation, and rough placeholder scene.

use cgs::faces::Fonts;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use cgs::noun::{Input, MarkKind, Money, ThirdParty, is_language};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::style::{ResolvedMotionStyle, parse_aspect};
use crate::{Refusal, Result};
pub use cgs::rights::OwnRights as BriefRights;

/// The frame rates a film may have.
pub const FRAME_RATES: [u32; 5] = [24, 25, 30, 50, 60];
/// The loudness target where neither brief nor `cdsz` states one.
pub const DEFAULT_LOUDNESS: f64 = -14.0;
/// How many pictures the contact sheet has where the film names no seconds.
const SHEET_PICTURES: u32 = 12;

/// Contract part kinds `motion.film` may order (`KINDS.md` row `m`).
pub const CONTRACT_PART_KINDS: [&str; 8] = [
    "graphic.chart",
    "graphic.diagram",
    "graphic.icon",
    "graphic.card",
    "graphic.markup",
    "image.picture",
    "sound.effect",
    "audio.voiceover",
];

fn default_at() -> Vec<f64> {
    vec![0.0]
}

/// One sound of the film; the bytes come as an input of the order with the same role.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SoundEntry {
    pub role: String,
    /// The seconds of the film where it plays; default `[0]`.
    #[serde(default = "default_at")]
    pub at: Vec<f64>,
    /// dB.
    #[serde(default)]
    pub gain: f64,
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    /// The second of the sound itself where it is taken from.
    #[serde(default)]
    pub from: f64,
}

/// A named time span in the film, emitted as a `scene:<id>` mark.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SceneSpec {
    pub id: String,
    pub start: f64,
    pub end: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

/// A named cue point in the film, emitted as a `cue:<id>` mark.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CueSpec {
    pub id: String,
    pub at: f64,
    #[serde(default)]
    pub length: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

/// Mark requirement checked on a returned part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NeedMarkSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<MarkKind>,
}

/// Upstream mark dependency for a contracted part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkDepSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub mark: String,
}

/// A part contracted out through `make.parts` (`graphic.*`, `image.picture`, `sound.effect`,
/// `audio.voiceover`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PartSpec {
    pub role: String,
    pub kind: String,
    /// Path under the staged scene directory for visual parts (defaults to `assets/<role>.<ext>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Output role to pull from the part (defaults by contract kind).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default)]
    pub brief: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Input>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs_marks: Vec<NeedMarkSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mark_deps: Vec<MarkDepSpec>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<Money>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// Film seconds where an audio part plays; if omitted, derived from the part's `Time` marks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Vec<f64>>,
    #[serde(default)]
    pub gain: f64,
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default)]
    pub from: f64,
}

/// The facts of a film: `film.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Film {
    pub title: String,
    /// The text alternative by language.
    pub alt: BTreeMap<String, String>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub seconds: f64,
    /// The second of the poster picture.
    pub poster: f64,
    /// The seconds of the contact sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sound: Vec<SoundEntry>,
    /// LUFS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loudness: Option<f64>,
    /// WebVTT text by language.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub captions: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rights: Option<BriefRights>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub third_party: Vec<ThirdParty>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<SceneSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cues: Vec<CueSpec>,
}

/// One file of the program in a brief.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum ProgramFile {
    Text { text: String },
    Base64 { base64: String },
}

/// The brief of an order: the film's facts, words, optional scenes/cues/parts, and program files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Brief {
    pub title: String,
    pub alt: BTreeMap<String, String>,
    /// Width in even pixels; when omitted, derived from `cdsg.canvas-width`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Height in even pixels; when omitted, derived from `width` and `cdsg.aspect`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    pub fps: u32,
    pub seconds: f64,
    pub poster: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sound: Vec<SoundEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loudness: Option<f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub captions: BTreeMap<String, String>,
    pub rights: BriefRights,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub third_party: Vec<ThirdParty>,
    #[serde(default)]
    pub words: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<SceneSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cues: Vec<CueSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartSpec>,
    /// Scene program files (`index.html`, CSS, JS, assets). May be empty only when `rough: true`.
    #[serde(default)]
    pub program: BTreeMap<String, ProgramFile>,
}

/// The JSON Schema of `motion.film`.
pub fn brief_schema() -> Value {
    schemars::schema_for!(Brief).to_value()
}

pub fn schema_files() -> [(&'static str, String); 1] {
    let text = serde_json::to_string_pretty(&brief_schema()).expect("schema JSON") + "\n";
    [("motion.film.brief.json", text)]
}

impl Brief {
    pub fn from_map(map: &Map<String, Value>) -> Result<Brief> {
        serde_json::from_value(Value::Object(map.clone()))
            .map_err(|e| Refusal::invalid(format!("brief: {e}")))
    }

    pub fn new(
        film: Film,
        rights: BriefRights,
        words: Map<String, Value>,
        program: BTreeMap<String, ProgramFile>,
    ) -> Brief {
        Brief {
            title: film.title,
            alt: film.alt,
            width: Some(film.width),
            height: Some(film.height),
            fps: film.fps,
            seconds: film.seconds,
            poster: film.poster,
            sheet: film.sheet,
            sound: film.sound,
            loudness: film.loudness,
            captions: film.captions,
            rights,
            third_party: film.third_party,
            words,
            scenes: film.scenes,
            cues: film.cues,
            parts: Vec::new(),
            program,
        }
    }

    /// Resolves effective `Film` dimensions (using `cdsg.canvas-width` / `cdsg.aspect` when
    /// `width`/`height` are omitted) and validates all brief fields, reporting every fault at once.
    pub fn resolve_film(&self, style: &ResolvedMotionStyle, rough: bool) -> Result<Film> {
        let mut faults = Vec::new();
        let aspect = style.graphic.aspect.as_deref().and_then(parse_aspect);
        let mut width = self.width.or(style.graphic.canvas_width_px).unwrap_or(0);
        let height = match self.height {
            Some(h) => h,
            None => match aspect {
                Some((aw, ah)) if width > 0 => {
                    (((u64::from(width) * u64::from(ah)) / u64::from(aw)) & !1) as u32
                }
                _ => 0,
            },
        };
        if width == 0
            && self.width.is_none()
            && height > 0
            && let Some((aw, ah)) = aspect
        {
            width = (((u64::from(height) * u64::from(aw)) / u64::from(ah)) & !1) as u32;
        }

        if width == 0 && self.width.is_none() {
            faults.push(
                "width: set brief.width (even pixels) or graphic.canvas-width (or height + graphic.aspect) in cds"
                    .to_owned(),
            );
        }
        if height == 0 && self.height.is_none() {
            faults.push(
                "height: set brief.height (even pixels) or graphic.aspect (W:H, not auto) in cds"
                    .to_owned(),
            );
        }

        self.rights.collect_faults(&mut faults);
        if !rough && !self.program.contains_key("index.html") {
            faults.push(
                "program: include index.html when rough is false (or set rough: true for a placeholder)"
                    .to_owned(),
            );
        } else if !self.program.is_empty() && !self.program.contains_key("index.html") {
            faults.push("program: non-empty program must include index.html".to_owned());
        }
        for path in self.program.keys() {
            if let Err(r) = check_path(path) {
                faults.push(r.reason);
            }
        }

        let sound_roles: BTreeSet<&str> = self.sound.iter().map(|s| s.role.as_str()).collect();
        let mut part_roles = BTreeSet::new();
        let mut part_assets = BTreeSet::new();
        for p in &self.parts {
            if !is_role(&p.role) || !part_roles.insert(p.role.as_str()) {
                faults.push(format!(
                    "parts role {:?}: must be a unique lowercase name",
                    p.role
                ));
            }
            if sound_roles.contains(p.role.as_str()) {
                faults.push(format!(
                    "parts role {:?}: collides with an entry in brief.sound",
                    p.role
                ));
            }
            if !CONTRACT_PART_KINDS.contains(&p.kind.as_str()) {
                faults.push(format!(
                    "parts {:?}: unsupported kind {:?}; expected one of {}",
                    p.role,
                    p.kind,
                    CONTRACT_PART_KINDS.join(", ")
                ));
            }
            if let Some(asset) = &p.asset {
                if let Err(r) = check_path(asset) {
                    faults.push(format!("parts {:?} asset: {}", p.role, r.reason));
                } else if self.program.contains_key(asset) || !part_assets.insert(asset.clone()) {
                    faults.push(format!(
                        "parts {:?} asset {:?}: collides with another program file or part asset",
                        p.role, asset
                    ));
                }
            }
            let length = |v: f64| v.is_finite() && v >= 0.0;
            if let Some(at) = &p.at
                && (at.is_empty()
                    || !at
                        .iter()
                        .all(|t| t.is_finite() && *t >= 0.0 && *t < self.seconds))
            {
                faults.push(format!(
                    "parts {}: `at` seconds must lie inside 0..{}",
                    p.role, self.seconds
                ));
            }
            if !length(p.from) || !length(p.fade_in) || !length(p.fade_out) {
                faults.push(format!(
                    "parts {}: `from`, `fadeIn`, `fadeOut` must be >= 0",
                    p.role
                ));
            }
            if !p.gain.is_finite() {
                faults.push(format!(
                    "parts {}: `gain` must be a finite dB number",
                    p.role
                ));
            }
        }

        let film = Film {
            // How a heading is written is the tone's to say, and code does it.
            title: style.tone.rewrite_heading(&self.title).text,
            alt: self.alt.clone(),
            width,
            height,
            fps: self.fps,
            seconds: self.seconds,
            poster: self.poster,
            sheet: self.sheet.clone(),
            sound: self.sound.clone(),
            loudness: self.loudness,
            captions: self.captions.clone(),
            rights: Some(self.rights.clone()),
            third_party: self.third_party.clone(),
            scenes: self.scenes.clone(),
            cues: self.cues.clone(),
        };
        film.collect_faults(
            &mut faults,
            width == 0 && self.width.is_none(),
            height == 0 && self.height.is_none(),
        );

        if faults.is_empty() {
            Ok(film)
        } else {
            Err(Refusal::invalid(faults.join("; ")))
        }
    }
}

fn invalid<T>(why: impl Into<String>) -> Result<T> {
    Err(Refusal::invalid(why))
}

fn is_role(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c))
}

impl Film {
    /// The number of frames: `seconds` times `fps`, which [`Film::check`] holds to be whole.
    pub fn frames(&self) -> u64 {
        (self.seconds * f64::from(self.fps)).round() as u64
    }

    pub fn target_loudness(&self) -> f64 {
        self.loudness.unwrap_or(DEFAULT_LOUDNESS)
    }

    /// The seconds of the contact sheet: as stated, else twelve evenly over the film, each the
    /// middle of its twelfth.
    pub fn sheet_seconds(&self) -> Vec<f64> {
        self.sheet.clone().unwrap_or_else(|| {
            (0..SHEET_PICTURES)
                .map(|i| self.seconds * (f64::from(i) + 0.5) / f64::from(SHEET_PICTURES))
                .collect()
        })
    }

    pub fn check(&self) -> Result<()> {
        let mut faults = Vec::new();
        self.collect_faults(&mut faults, false, false);
        if faults.is_empty() {
            Ok(())
        } else {
            Err(Refusal::invalid(faults.join("; ")))
        }
    }

    fn collect_faults(&self, faults: &mut Vec<String>, skip_width: bool, skip_height: bool) {
        if self.title.trim().is_empty() {
            faults.push("title: must not be blank".to_owned());
        }
        if self.alt.is_empty() || self.alt.values().any(|t| t.trim().is_empty()) {
            faults.push("alt: provide at least one non-blank text alternative".to_owned());
        }
        for tag in self.alt.keys().filter(|t| !is_language(t)) {
            faults.push(format!("alt {tag:?}: must be a BCP 47 language tag"));
        }
        for tag in self.captions.keys().filter(|t| !is_language(t)) {
            faults.push(format!("captions {tag:?}: must be a BCP 47 language tag"));
        }
        if (!skip_width && (self.width == 0 || !self.width.is_multiple_of(2)))
            || (!skip_height && (self.height == 0 || !self.height.is_multiple_of(2)))
        {
            faults.push("width, height: must be even positive integers".to_owned());
        }
        if !FRAME_RATES.contains(&self.fps) {
            faults.push("fps: choose 24, 25, 30, 50, or 60".to_owned());
        }
        let frames = self.seconds * f64::from(self.fps);
        if !(frames.is_finite() && frames >= 1.0 && (frames - frames.round()).abs() < 1e-6) {
            faults.push(
                "seconds: must be > 0 and make seconds * fps a whole number of frames".to_owned(),
            );
        }
        let inside = |t: f64| t.is_finite() && t >= 0.0 && t < self.seconds;
        if !inside(self.poster) {
            faults.push(format!(
                "poster: must lie inside 0 <= poster < {}",
                self.seconds
            ));
        }
        if let Some(sheet) = &self.sheet
            && (sheet.is_empty() || !sheet.iter().all(|t| inside(*t)))
        {
            faults.push(format!(
                "sheet: list one or more seconds inside 0..{}",
                self.seconds
            ));
        }
        let mut roles = BTreeSet::new();
        for s in &self.sound {
            if !is_role(&s.role) || !roles.insert(&s.role) {
                faults.push(format!(
                    "sound role {:?}: must be a unique lowercase name",
                    s.role
                ));
            }
            let length = |v: f64| v.is_finite() && v >= 0.0;
            if s.at.is_empty() || !s.at.iter().all(|t| inside(*t)) {
                faults.push(format!(
                    "sound {}: `at` must list one or more seconds inside 0..{}",
                    s.role, self.seconds
                ));
            }
            if !length(s.from) || !length(s.fade_in) || !length(s.fade_out) {
                faults.push(format!(
                    "sound {}: `from`, `fadeIn`, and `fadeOut` cannot be negative",
                    s.role
                ));
            }
            if !s.gain.is_finite() {
                faults.push(format!("sound {}: gain must be a finite dB number", s.role));
            }
        }
        if let Some(l) = self.loudness
            && !(-70.0..=-5.0).contains(&l)
        {
            faults.push("loudness: must lie between -70 and -5 LUFS".to_owned());
        }
        let mut scene_ids = BTreeSet::new();
        for sc in &self.scenes {
            if !is_role(&sc.id) || !scene_ids.insert(&sc.id) {
                faults.push(format!(
                    "scenes {:?}: id must be a unique lowercase name",
                    sc.id
                ));
            }
            if !(sc.start.is_finite()
                && sc.end.is_finite()
                && sc.start >= 0.0
                && sc.start < sc.end
                && sc.end <= self.seconds + 1e-6)
            {
                faults.push(format!(
                    "scenes {:?}: require 0 <= start < end <= {}",
                    sc.id, self.seconds
                ));
            }
        }
        let mut cue_ids = BTreeSet::new();
        for cue in &self.cues {
            if !is_role(&cue.id) || !cue_ids.insert(&cue.id) {
                faults.push(format!(
                    "cues {:?}: id must be a unique lowercase name",
                    cue.id
                ));
            }
            if !inside(cue.at) || !cue.length.is_finite() || cue.length < 0.0 {
                faults.push(format!(
                    "cues {:?}: require 0 <= at < {} and length >= 0",
                    cue.id, self.seconds
                ));
            }
        }
    }
}

/// Names the program itself may not use.
fn is_reserved(first: &str) -> bool {
    matches!(first, "film.json" | "words.js" | "design.js" | "sound")
}

/// A program path: plain, relative, no hidden part.
pub fn check_path(path: &str) -> Result<()> {
    let plain = !path.is_empty()
        && !path.contains(['\\', '\0'])
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(p) if !p.to_string_lossy().starts_with('.')))
        && path.split('/').all(|p| !p.is_empty());
    let first = path.split('/').next().unwrap_or_default();
    if plain && !is_reserved(first) {
        Ok(())
    } else {
        invalid(format!(
            "program path {path:?}: a plain relative path, not a reserved name"
        ))
    }
}

/// `words.js`: `window.WORDS = <JSON object>;`, with `//` comment lines before it.
pub fn parse_words(text: &str) -> Result<Map<String, Value>> {
    let why =
        "words.js: `window.WORDS = {…};` with a JSON object (quoted keys, no trailing commas)";
    let mut rest = text.trim_start_matches('\u{feff}').trim();
    while rest.starts_with("//") {
        rest = rest
            .split_once('\n')
            .map_or("", |(_, after)| after)
            .trim_start();
    }
    let json = rest
        .strip_prefix("window.WORDS")
        .map(str::trim_start)
        .and_then(|r| r.strip_prefix('='))
        .map(|r| r.trim().trim_end_matches(';'));
    let Some(json) = json else {
        return invalid(why);
    };
    serde_json::from_str(json).map_err(|e| Refusal::invalid(format!("{why}: {e}")))
}

pub fn words_js(words: &Map<String, Value>) -> String {
    format!("window.WORDS = {};\n", Value::Object(words.clone()))
}

pub fn design_js(rules: &Value) -> String {
    format!("window.DESIGN = {rules};\n")
}

/// Synthesizes a clean rough placeholder scene when `rough: true` and `brief.program` is empty.
/// Displays title, moving progress bar (never one solid colour), scenes/cues, and contracted visual parts.
pub fn rough_placeholder_files(film: &Film) -> BTreeMap<String, Vec<u8>> {
    let html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"UTF-8\"><title>{}</title>\n\
         <style>\n\
         html,body{{margin:0;width:100%;height:100%;overflow:hidden;font-family:sans-serif;}}\n\
         #film{{position:relative;width:100%;height:100%;box-sizing:border-box;padding:24px;display:flex;flex-direction:column;justify-content:space-between;}}\n\
         #bar-wrap{{width:100%;height:12px;background:rgba(128,128,128,0.25);}}\n\
         #bar{{height:100%;width:0%;}}\n\
         #parts{{display:flex;gap:12px;flex-wrap:wrap;align-items:center;}}\n\
         #parts img{{max-height:120px;max-width:200px;border:1px solid currentColor;}}\n\
         </style></head>\n\
         <body>\n\
         <div id=\"film\">\n\
           <div><div id=\"badge\">ROUGH</div><h1 id=\"title\">{}</h1></div>\n\
           <div id=\"parts\"></div>\n\
           <div><div id=\"clock\">0.00s</div><div id=\"bar-wrap\"><div id=\"bar\"></div></div></div>\n\
         </div>\n\
         <script src=\"words.js\"></script>\n\
         <script src=\"design.js\"></script>\n\
         <script src=\"rough.js\"></script>\n\
         </body></html>\n",
        film.title.replace('<', "&lt;"),
        film.title.replace('<', "&lt;")
    );
    let js = format!(
        "const d = window.DESIGN || {{}};\n\
         const look = d.look || {{ ground: '#f8fafc', ink: '#0f172a', accent: '#2563eb' }};\n\
         const filmEl = document.getElementById('film');\n\
         filmEl.style.background = look.ground || '#f8fafc';\n\
         filmEl.style.color = look.ink || '#0f172a';\n\
         const bar = document.getElementById('bar');\n\
         bar.style.background = look.accent || '#2563eb';\n\
         const partsEl = document.getElementById('parts');\n\
         for (const p of Object.values(d.parts || {{}})) {{\n\
           if (p.asset) {{ const img = document.createElement('img'); img.src = p.asset; partsEl.appendChild(img); }}\n\
         }}\n\
         const dur = {};\n\
         window.film = {{\n\
           seek(t) {{\n\
             const u = Math.max(0, Math.min(1, dur > 0 ? t / dur : 0));\n\
             bar.style.width = (u * 100).toFixed(2) + '%';\n\
             document.getElementById('clock').textContent = t.toFixed(2) + 's';\n\
           }}\n\
         }};\n",
        film.seconds
    );
    BTreeMap::from([
        ("index.html".to_owned(), html.into_bytes()),
        ("rough.js".to_owned(), js.into_bytes()),
    ])
}

/// A program folder as read from disk.
pub struct Folder {
    pub film: Film,
    pub words: Map<String, Value>,
    pub files: BTreeMap<String, Vec<u8>>,
    pub root: PathBuf,
}

/// Checks every component of `rel` below `root` with `symlink_metadata`, refusing any link.
pub fn check_no_link(root: &Path, rel: &Path) -> Result<PathBuf> {
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        let Component::Normal(part) = comp else {
            return invalid(format!("{}: plain relative path required", rel.display()));
        };
        cur.push(part);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return invalid(format!(
                    "{}: links are not part of a program",
                    cur.display()
                ));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Refusal::not_found(format!("{}: {e}", cur.display())));
            }
            Err(e) => return Err(Refusal::unavailable(format!("{}: {e}", cur.display()))),
        }
    }
    Ok(cur)
}

/// Reads a regular file below `root`, refusing when it or any folder on its way is a link.
pub fn read_no_link(root: &Path, rel: &Path) -> Result<Vec<u8>> {
    let path = check_no_link(root, rel)?;
    let meta = std::fs::symlink_metadata(&path)
        .map_err(|e| Refusal::not_found(format!("{}: {e}", path.display())))?;
    if !meta.file_type().is_file() {
        return invalid(format!("{}: expected a regular file", path.display()));
    }
    std::fs::read(&path).map_err(|e| Refusal::not_found(format!("{}: {e}", path.display())))
}

fn walk(root: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) -> Result<()> {
    let io = |e: std::io::Error| Refusal::unavailable(format!("{}: {e}", dir.display()));
    for entry in std::fs::read_dir(dir).map_err(io)? {
        let entry = entry.map_err(io)?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return invalid(format!("{}: a file name that is not UTF-8", dir.display()));
        };
        if name.starts_with('.') || (dir == root && is_reserved(name)) {
            continue;
        }
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path).map_err(io)?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            return invalid(format!(
                "{}: links are not part of a program",
                path.display()
            ));
        }
        if kind.is_dir() {
            walk(root, &path, files)?;
        } else if kind.is_file() {
            let relative = path
                .strip_prefix(root)
                .ok()
                .and_then(Path::to_str)
                .ok_or_else(|| Refusal::unavailable("a path outside the folder"))?;
            files.insert(
                relative.to_owned(),
                std::fs::read(&path)
                    .map_err(|e| Refusal::not_found(format!("{}: {e}", path.display())))?,
            );
        } else {
            return invalid(format!(
                "{}: only regular files and folders are part of a program",
                path.display()
            ));
        }
    }
    Ok(())
}

impl Folder {
    pub fn read(root: &Path) -> Result<Folder> {
        let film: Film = serde_json::from_slice(&read_no_link(root, Path::new("film.json"))?)
            .map_err(|e| Refusal::invalid(format!("film.json: {e}")))?;
        film.check()?;
        let words = read_no_link(root, Path::new("words.js"))?;
        let words = parse_words(&String::from_utf8_lossy(&words))?;
        let mut files = BTreeMap::new();
        walk(root, root, &mut files)?;
        if !files.contains_key("index.html") {
            return invalid("the program has no index.html");
        }
        Ok(Folder {
            film,
            words,
            files,
            root: root.to_owned(),
        })
    }

    /// The brief of an order for this folder.
    pub fn brief(&self) -> Result<Brief> {
        let rights = self.film.rights.clone().ok_or_else(|| {
            Refusal::invalid("film.json: `rights` (holder, license, territories, audience) is required for an order")
        })?;
        let mut faults = Vec::new();
        rights.collect_faults(&mut faults);
        if !faults.is_empty() {
            return Err(Refusal::invalid(faults.join("; ")));
        }
        let program = encode_program_files(&self.files);
        Ok(Brief::new(
            self.film.clone(),
            rights,
            self.words.clone(),
            program,
        ))
    }

    pub fn design_js(&self) -> Result<Vec<u8>> {
        let path = self.root.join("design.js");
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(design_js(&Value::Object(Map::new())).into_bytes())
            }
            Ok(meta) if meta.file_type().is_symlink() => invalid(format!(
                "{}: links are not part of a program",
                path.display()
            )),
            Ok(meta) if !meta.file_type().is_file() => {
                invalid(format!("{}: expected a regular file", path.display()))
            }
            Ok(_) => std::fs::read(&path)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display()))),
            Err(e) => Err(Refusal::unavailable(format!("{}: {e}", path.display()))),
        }
    }
}

/// Where the page finds the design's faces, below the program's folder.
pub const FACES_DIR: &str = "design-fonts";

/// Adds the faces as files of the program and declares them in `index.html`. The script asks for
/// every one at once: the engine waits for fonts that are loading, not for one that nothing has
/// drawn with yet, so a frame never shows the stand-in of a face that comes later.
pub fn add_faces(files: &mut BTreeMap<String, Vec<u8>>, fonts: &Fonts) -> Result<()> {
    let css = fonts.css(FACES_DIR);
    for face in fonts.all().iter().flat_map(|font| &font.faces) {
        let path = format!("{FACES_DIR}/{}", face.file);
        if css.contains(&path) {
            files.insert(path, face.bytes.to_vec());
        }
    }
    let html = files
        .get("index.html")
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .ok_or_else(|| Refusal::invalid("index.html is not UTF-8 text"))?;
    let head = format!(
        "<style>\n{css}</style>\n<script>document.fonts.forEach((f) => f.load());</script>\n"
    );
    // Before the scene's own styles where there is a head, else before the film's element.
    let lower = html.to_ascii_lowercase();
    let at = lower
        .find("<head>")
        .map(|at| at + "<head>".len())
        .or_else(|| lower.find("<div"))
        .unwrap_or(0);
    let mut out = String::with_capacity(html.len() + head.len());
    out.push_str(&html[..at]);
    out.push_str(&head);
    out.push_str(&html[at..]);
    files.insert("index.html".to_owned(), out.into_bytes());
    Ok(())
}

/// Encodes raw scene files into `ProgramFile` entries (`Text` for UTF-8, `Base64` otherwise).
pub fn encode_program_files(files: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, ProgramFile> {
    files
        .iter()
        .map(|(path, bytes)| {
            let file = match std::str::from_utf8(bytes) {
                Ok(text) => ProgramFile::Text {
                    text: text.to_owned(),
                },
                Err(_) => ProgramFile::Base64 {
                    base64: BASE64.encode(bytes),
                },
            };
            (path.clone(), file)
        })
        .collect()
}

/// Decodes a map of `ProgramFile` entries into raw bytes after checking every path.
pub fn decode_program_map(
    map: &BTreeMap<String, ProgramFile>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut files = BTreeMap::new();
    for (path, file) in map {
        check_path(path)?;
        let bytes = match file {
            ProgramFile::Text { text } => text.clone().into_bytes(),
            ProgramFile::Base64 { base64 } => BASE64
                .decode(base64)
                .map_err(|e| Refusal::invalid(format!("program {path:?}: {e}")))?,
        };
        files.insert(path.clone(), bytes);
    }
    if !files.contains_key("index.html") {
        return invalid("the program has no index.html");
    }
    Ok(files)
}

/// The files of a brief's program, decoded.
pub fn program_files(brief: &Brief) -> Result<BTreeMap<String, Vec<u8>>> {
    decode_program_map(&brief.program)
}

/// Writes a program as a folder an engine can draw: its files, `words.js` and `design.js`.
pub fn materialize(
    dir: &Path,
    files: &BTreeMap<String, Vec<u8>>,
    words: &Map<String, Value>,
    design_js: &[u8],
) -> Result<()> {
    let write = |path: &str, bytes: &[u8]| {
        let path = dir.join(path);
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, bytes))
            .map_err(|e| Refusal::invalid(format!("cannot write {}: {e}", path.display())))
    };
    for (path, bytes) in files {
        write(path, bytes)?;
    }
    write("words.js", words_js(words).as_bytes())?;
    write("design.js", design_js)
}

pub fn json_default_words() -> Map<String, Value> {
    Map::new()
}

pub fn is_visual_part_kind(kind: &str) -> bool {
    kind.starts_with("graphic.") || kind == "image.picture"
}

pub fn ext_for_media_type(media_type: &str) -> &'static str {
    match media_type {
        "image/svg+xml" => "svg",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/mpeg" => "mp3",
        "audio/flac" => "flac",
        "audio/ogg" => "ogg",
        "audio/mp4" | "audio/aac" => "m4a",
        _ => "bin",
    }
}

pub fn default_output_role<'a>(kind: &str, outputs: &'a [cgs::noun::Output]) -> Option<&'a str> {
    let preferred: &[&str] = match kind {
        k if k.starts_with("graphic.") => &["svg", "png"],
        "image.picture" => &["picture", "png", "jpeg"],
        "sound.effect" => &["wav", "take-1", "master"],
        "audio.voiceover" => &["audio", "wav"],
        _ => &[],
    };
    for want in preferred {
        if let Some(found) = outputs.iter().find(|o| o.role == *want) {
            return Some(found.role.as_str());
        }
    }
    outputs.first().map(|o| o.role.as_str())
}

pub fn brief_to_json(brief: &Brief) -> Value {
    json!(brief)
}
