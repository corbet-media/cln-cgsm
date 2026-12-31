//! Resolved `cds` descriptions (`brand`, `motion`, `graphic`, `look`, `sound`) and
//! `"cgsm-neutral-light"` built-in default. Person's verbatim words always win over derived
//! fields.

use std::collections::{BTreeMap, BTreeSet};

use cgs::descriptions::{EntryView, MadeNotFollowed};
use cgs::door::Usual;
use cgs::noun::PersonNote;
use cgs::{Refusal, Result};
use cgs_tone::{ExampleWordsRef, FieldInput, Tone, ToneSetting};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::usual;

pub const NEUTRAL_DESCRIPTION: &str = "cgsm-neutral-light";

const FOLLOWED_TONE_FIELDS: [&str; 26] = [
    "character",
    "signature",
    "never",
    "formality",
    "warmth",
    "enthusiasm",
    "respect",
    "directness",
    "certainty",
    "speaker",
    "reader",
    "address-form",
    "language-tag",
    "written-for",
    "sentence-structure",
    "grammatical-voice",
    "tense",
    "vocabulary",
    "concreteness",
    "figurative-language",
    "contractions",
    "prefer-words",
    "aside-marks",
    "heading-case",
    "exclamation-marks",
    "emoji",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StereoWidth {
    Mono,
    Focused,
    #[default]
    Wide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DynamicsMode {
    Flat,
    #[default]
    Controlled,
    Wide,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub move_duration_ms: [f64; 2],
    pub motion_pace: String,
    pub motion_pace_scale: f64,
    pub time_scale: String,
    pub time_scale_factor: f64,
    pub easing: String,
    pub easing_curve: String,
    pub stillness: String,
    pub stillness_hold_ratio: f64,
    pub cadence: String,
    pub cadence_step_frames: u32,
    #[serde(skip)]
    pub cadence_requested: bool,
    pub weight: String,
    pub weight_mass: f64,
    pub reveal: Vec<String>,
    pub path: Vec<String>,
    pub overshoot: String,
    pub overshoot_amount: f64,
    pub anticipation: String,
    pub anticipation_ratio: f64,
    pub squash_stretch: String,
    pub squash_stretch_amount: f64,
    pub stagger_ms: f64,
    #[serde(rename = "loop")]
    pub loop_mode: String,
    pub secondary_motion: Vec<String>,
    pub shot_duration_s: Option<[f64; 2]>,
    pub cut_rhythm: String,
    pub transition: String,
    pub audio_sync: String,
    pub camera_move: Vec<String>,
    pub camera_pace: String,
    pub camera_pace_factor: f64,
    pub steadiness: String,
    pub camera_shake_px: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookParams {
    pub brand: Option<String>,
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub polarity: String,
    pub ground: String,
    pub surface: String,
    pub surface_alt: String,
    pub ink: String,
    pub ink_muted: String,
    pub accent: String,
    pub accent_ink: String,
    pub border: String,
    pub palette: Vec<String>,
    pub info: String,
    pub success: String,
    pub warning: String,
    pub danger: String,
    pub contrast_min: f64,
    pub display_face: Vec<String>,
    pub body_face: Vec<String>,
    pub mono_face: Vec<String>,
    pub type_base_px: f64,
    pub type_ratio: f64,
    pub type_steps_px: Option<Vec<f64>>,
    pub weight_display: f64,
    pub weight_body: f64,
    pub line_height: f64,
    pub line_height_display: f64,
    pub tracking_display_em: f64,
    pub radius_px: f64,
    pub border_width_px: f64,
    pub border_style: String,
    pub pattern: String,
    pub elevation: String,
    pub shadow: Option<String>,
    pub space_base_px: f64,
    pub space_steps: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub geometry: String,
    pub paint: String,
    pub stroke_width_px: f64,
    pub radius_px: Option<f64>,
    pub colour_strategy: String,
    pub polarity: Option<String>,
    pub canvas_ground: String,
    pub mark_contrast_min: f64,
    pub label_placement: String,
    pub label_backing: String,
    pub title_align: String,
    pub source_line: String,
    pub number_format: String,
    pub line_cap: String,
    pub line_join: String,
    pub dash_style: String,
    pub fill_opacity: f64,
    pub canvas_width_px: Option<u32>,
    pub aspect: Option<String>,
    pub padding_px: f64,
    pub element_gap_px: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrandParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub accent: Option<String>,
    pub ground: Option<String>,
    pub ink: Option<String>,
    pub palette: Vec<String>,
    pub accent_discipline: Option<String>,
    pub polarity: Option<String>,
    pub display_face: Vec<String>,
    pub body_face: Vec<String>,
    pub mono_face: Vec<String>,
    pub display_name: Option<String>,
    pub slogan: Option<String>,
    pub short_name: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundParams {
    pub loudness_lufs: Option<f64>,
    pub stereo_width: StereoWidth,
    #[serde(skip)]
    pub stereo_width_requested: bool,
    pub attack: String,
    pub default_fade_in_s: f64,
    pub release: String,
    pub default_fade_out_s: f64,
    pub dynamics: DynamicsMode,
    pub tempo_bpm: Option<f64>,
    pub beat_seconds: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct ResolvedMotionStyle {
    pub description_name: String,
    pub rough: bool,
    pub brand: BrandParams,
    pub motion: MotionParams,
    pub look: LookParams,
    pub graphic: GraphicParams,
    pub sound: SoundParams,
    pub tone: Tone,
    pub person_words: Vec<String>,
    pub entry_words: BTreeMap<String, Vec<Value>>,
    pub examples: Vec<Value>,
    pub words_overrides: Vec<String>,
    pub used_fields: BTreeMap<String, Vec<String>>,
    pub not_followed: Vec<MadeNotFollowed>,
    usual_looks: UsualLooks,
}

/// The look that counts on a light and on a dark ground when nobody describes one.
#[derive(Clone, Debug, Default)]
struct UsualLooks {
    light: LookParams,
    dark: LookParams,
}

impl UsualLooks {
    fn on(&self, polarity: &str) -> &LookParams {
        if polarity == "dark" {
            &self.dark
        } else {
            &self.light
        }
    }
}

impl ResolvedMotionStyle {
    /// Where an order starts that nobody described, from this generator's own copy.
    pub fn neutral(rough: bool) -> Self {
        Self::from_usual(rough, usual::copy())
    }

    /// Where every order starts: what `cds` calls usual, read by the code that reads a described
    /// entry, first from this generator's copy and then from the door's answer.
    pub fn from_usual(rough: bool, door: &Usual) -> Self {
        let mut s = Self::empty(rough);
        let mut polarity = "light".to_owned();
        for usual in [usual::copy(), door] {
            for (dark, mut entry) in [
                (false, usual.entry("look")),
                (true, usual.entry_on_dark("look")),
            ] {
                // The ground is chosen below, when both looks are read.
                if let Some(said) = entry.value("polarity").and_then(Value::as_str)
                    && matches!(said, "light" | "dark")
                {
                    polarity = said.to_owned();
                }
                entry.fields.retain(|f| f.id != "polarity");
                s.look = if dark {
                    s.usual_looks.dark.clone()
                } else {
                    s.usual_looks.light.clone()
                };
                s.apply_look("look", &entry, false, None, &mut BTreeSet::new());
                if dark {
                    s.usual_looks.dark = s.look.clone();
                } else {
                    s.usual_looks.light = s.look.clone();
                }
            }
            s.apply_motion(&usual.entry("motion"));
            s.apply_graphic(&usual.entry("graphic"), None);
            s.apply_sound(&usual.entry("sound"));
        }
        s.usual_looks.light.polarity = "light".to_owned();
        s.usual_looks.dark.polarity = "dark".to_owned();
        s.look = s.usual_looks.on(&polarity).clone();
        // Nobody asked for any of it, so nothing is followed and nothing is measured against it;
        // the scene decides its own size when the order names none.
        s.motion.cadence_requested = false;
        s.sound.stereo_width_requested = false;
        s.graphic.canvas_width_px = None;
        s.graphic.aspect = None;
        s.used_fields.clear();
        s.not_followed.clear();
        s
    }

    fn empty(rough: bool) -> Self {
        Self {
            description_name: NEUTRAL_DESCRIPTION.to_owned(),
            rough,
            brand: BrandParams::default(),
            motion: MotionParams::default(),
            look: LookParams::default(),
            graphic: GraphicParams::default(),
            sound: SoundParams::default(),
            tone: Tone::default(),
            person_words: Vec::new(),
            entry_words: BTreeMap::new(),
            examples: Vec::new(),
            words_overrides: Vec::new(),
            used_fields: BTreeMap::new(),
            not_followed: Vec::new(),
            usual_looks: UsualLooks::default(),
        }
    }

    /// Resolves `Make::entries` (`brand`, `motion`, `graphic`, `look`, `sound`, `tone`) and
    /// applies verbatim `person_words` so the person's own words always win over derived fields.
    pub fn resolve(
        entries: &BTreeMap<String, EntryView>,
        person_words: &[PersonNote],
        rough: bool,
    ) -> Result<Self> {
        Self::resolve_for_order(entries, person_words, rough, None)
    }

    /// Same as [`ResolvedMotionStyle::resolve`], also checking whether `order_language` overrides
    /// `tone.language-tag`.
    pub fn resolve_for_order(
        entries: &BTreeMap<String, EntryView>,
        person_words: &[PersonNote],
        rough: bool,
        order_language: Option<&str>,
    ) -> Result<Self> {
        Self::resolve_for_order_with_less_far(
            entries,
            person_words,
            rough,
            order_language,
            &BTreeSet::new(),
            usual::copy(),
        )
    }

    /// Same as [`ResolvedMotionStyle::resolve_for_order`], also stripping and resetting fields
    /// listed under the active tool's `uses.less_far`. `usual` is what the door says counts when
    /// nobody says anything.
    pub fn resolve_for_order_with_less_far(
        entries: &BTreeMap<String, EntryView>,
        person_words: &[PersonNote],
        rough: bool,
        order_language: Option<&str>,
        less_far: &BTreeSet<String>,
        usual: &Usual,
    ) -> Result<Self> {
        let mut s = Self::from_usual(rough, usual);
        let mut names = Vec::new();
        let mut explicit_hex: BTreeSet<&'static str> = BTreeSet::new();

        for (cat, entry) in entries {
            names.push(format!("{cat}:{}", entry.resolved));
            if !entry.words.is_empty() {
                let words: Vec<Value> = entry
                    .words
                    .iter()
                    .map(|w| json!({ "level": w.level, "text": w.text }))
                    .collect();
                s.entry_words.insert(cat.clone(), words);
            }
            for ex in &entry.examples {
                s.examples.push(json!({
                    "category": cat,
                    "level": ex.level,
                    "id": ex.id,
                    "shows": ex.shows,
                    "like": ex.like,
                    "note": ex.note,
                }));
            }
        }
        if !names.is_empty() {
            s.description_name = names.join(", ");
        }
        s.person_words = person_words.iter().map(|p| p.text.clone()).collect();

        let direct_brand = entries.get("brand");
        if let Some(brand_entry) = direct_brand {
            s.apply_brand("brand", brand_entry, true, &mut explicit_hex);
        }
        if let Some(entry) = entries.get("motion") {
            s.apply_motion(entry);
        }
        let explicit_look = entries.get("look");
        let ref_look = entries
            .get("graphic")
            .and_then(|g| g.references.iter().find(|(k, _)| k.starts_with("look/")))
            .map(|(_, v)| v);
        if let Some(look_entry) = explicit_look {
            s.apply_look("look", look_entry, true, direct_brand, &mut explicit_hex);
        } else if let Some(look_entry) = ref_look {
            s.apply_look("look", look_entry, false, direct_brand, &mut explicit_hex);
        }
        if let Some(graphic_entry) = entries.get("graphic") {
            s.apply_graphic(graphic_entry, explicit_look);
        }
        if let Some(sound_entry) = entries.get("sound") {
            s.apply_sound(sound_entry);
        }
        if let Some(tone_entry) = entries.get("tone") {
            s.apply_tone(tone_entry, order_language);
        }

        s.apply_person_words(entries, person_words, &mut explicit_hex)?;
        s.apply_polarity_defaults(&explicit_hex);

        for key in less_far {
            if let Some((cat, field)) = key.split_once('.') {
                if let Some(fields) = s.used_fields.get_mut(cat) {
                    fields.retain(|f| f != field);
                    if fields.is_empty() {
                        s.used_fields.remove(cat);
                    }
                }
                s.not_followed
                    .retain(|nf| !(nf.category == cat && nf.field == field));
            }
            match key.as_str() {
                "motion.cadence" => {
                    s.motion.cadence = "ones".to_owned();
                    s.motion.cadence_step_frames = 1;
                    s.motion.cadence_requested = false;
                }
                "graphic.aspect" => s.graphic.aspect = None,
                "graphic.canvas-width" => s.graphic.canvas_width_px = None,
                "sound.loudness" => s.sound.loudness_lufs = None,
                "sound.stereo-width" => s.sound.stereo_width_requested = false,
                _ => {}
            }
        }
        Ok(s)
    }

    /// JSON object written to `design.js` (`window.DESIGN = {...};`).
    pub fn design_json(&self) -> Value {
        json!({
            "description": self.description_name,
            "rough": self.rough,
            "personWords": self.person_words,
            "wordsOverrides": self.words_overrides,
            "entryWords": self.entry_words,
            "examples": self.examples,
            "brand": self.brand,
            "motion": self.motion,
            "look": self.look,
            "graphic": self.graphic,
            "sound": self.sound,
            "tone": {
                "fields": self.tone,
                "instructions": self.tone.instructions(),
            },
        })
    }

    fn apply_tone(&mut self, tone_entry: &EntryView, order_language: Option<&str>) {
        let inputs = tone_entry
            .fields
            .iter()
            .filter(|f| FOLLOWED_TONE_FIELDS.contains(&f.id.as_str()))
            .map(|f| FieldInput {
                id: &f.id,
                value: f.value.as_ref(),
                example: f.example.as_ref().map(|ex| ExampleWordsRef {
                    id: &ex.id,
                    level: &ex.level,
                    note: &ex.note,
                }),
            });
        let mut read = Tone::read(inputs);
        if let Some(ord) = order_language
            && let Some(tag) = read
                .tone
                .language_tag
                .as_ref()
                .and_then(ToneSetting::as_value)
            && !ord.eq_ignore_ascii_case(tag)
        {
            let tag_val = tag.clone();
            read.tone.language_tag = None;
            read.used_fields.retain(|f| f != "language-tag");
            self.not_followed.push(MadeNotFollowed {
                category: "tone".to_owned(),
                field: "language-tag".to_owned(),
                value: Value::String(tag_val),
                reason: format!("overridden by order.language ({ord})"),
            });
        }
        for nf in read.not_followed {
            self.not_followed.push(MadeNotFollowed {
                category: "tone".to_owned(),
                field: nf.field,
                value: nf.value,
                reason: nf.reason,
            });
        }
        if !read.used_fields.is_empty() {
            self.used_fields.insert("tone".to_owned(), read.used_fields);
        }
        self.tone = read.tone;
    }

    fn mark(&mut self, cat: &str, field: &str) {
        mark_in(&mut self.used_fields, cat, field);
    }

    fn reject(&mut self, cat: &str, field: &str, val: &Value, reason: impl Into<String>) {
        self.not_followed
            .retain(|nf| !(nf.category == cat && nf.field == field));
        self.not_followed.push(MadeNotFollowed {
            category: cat.to_owned(),
            field: field.to_owned(),
            value: val.clone(),
            reason: reason.into(),
        });
    }

    fn reject_if(
        &mut self,
        mark: bool,
        cat: &str,
        field: &str,
        val: &Value,
        reason: impl Into<String>,
    ) {
        if mark {
            self.reject(cat, field, val, reason);
        }
    }

    fn override_with_words(
        &mut self,
        cat: &str,
        field: &str,
        entry: Option<&EntryView>,
        why: &str,
    ) {
        self.words_overrides.push(format!("{cat}.{field}: {why}"));
        if let Some(list) = self.used_fields.get_mut(cat) {
            list.retain(|f| f != field);
        }
        if let Some(val) = entry.and_then(|e| e.value(field)) {
            self.reject(
                cat,
                field,
                val,
                format!("overridden by person's verbatim words: {why}"),
            );
        }
    }

    fn take_str(&mut self, cat: &str, entry: &EntryView, fid: &str, mark: bool) -> Option<String> {
        let v = entry.value(fid)?;
        match v.as_str() {
            Some(s) => {
                if mark {
                    self.mark(cat, fid);
                }
                Some(s.to_owned())
            }
            None => {
                self.reject_if(mark, cat, fid, v, "expected string");
                None
            }
        }
    }

    fn take_str_list(
        &mut self,
        cat: &str,
        entry: &EntryView,
        fid: &str,
        mark: bool,
    ) -> Option<Vec<String>> {
        let v = entry.value(fid)?;
        match str_list(v) {
            Some(list) => {
                if mark {
                    self.mark(cat, fid);
                }
                Some(list)
            }
            None => {
                self.reject_if(mark, cat, fid, v, "expected list of strings");
                None
            }
        }
    }

    fn take_num_list(
        &mut self,
        cat: &str,
        entry: &EntryView,
        fid: &str,
        mark: bool,
    ) -> Option<Vec<f64>> {
        let v = entry.value(fid)?;
        match num_list(v) {
            Some(nums) => {
                if mark {
                    self.mark(cat, fid);
                }
                Some(nums)
            }
            None => {
                self.reject_if(mark, cat, fid, v, "expected list of finite numbers");
                None
            }
        }
    }

    fn take_f64(
        &mut self,
        cat: &str,
        entry: &EntryView,
        fid: &str,
        pred: impl FnOnce(f64) -> bool,
        expected: &str,
        mark: bool,
    ) -> Option<f64> {
        let v = entry.value(fid)?;
        match v.as_f64().filter(|x| x.is_finite() && pred(*x)) {
            Some(n) => {
                if mark {
                    self.mark(cat, fid);
                }
                Some(n)
            }
            None => {
                self.reject_if(mark, cat, fid, v, expected);
                None
            }
        }
    }

    fn apply_brand(
        &mut self,
        cat: &str,
        entry: &EntryView,
        mark_usage: bool,
        explicit_hex: &mut BTreeSet<&'static str>,
    ) {
        if let Some(list) = self.take_str_list(cat, entry, "character", mark_usage) {
            self.brand.character = list;
        }
        if let Some(s) = self.take_str(cat, entry, "signature", mark_usage) {
            self.brand.signature = Some(s);
        }
        if let Some(list) = self.take_str_list(cat, entry, "never", mark_usage) {
            self.brand.never = list;
        }
        if let Some(s) = self.take_str(cat, entry, "accent", mark_usage) {
            self.brand.accent = Some(s.clone());
            self.look.accent = s;
            explicit_hex.insert("accent");
        }
        if let Some(s) = self.take_str(cat, entry, "ground", mark_usage) {
            self.brand.ground = Some(s.clone());
            self.look.ground = s;
            explicit_hex.insert("ground");
        }
        if let Some(s) = self.take_str(cat, entry, "ink", mark_usage) {
            self.brand.ink = Some(s.clone());
            self.look.ink = s;
            explicit_hex.insert("ink");
        }
        if let Some(list) = self.take_str_list(cat, entry, "palette", mark_usage) {
            self.brand.palette = list.clone();
            self.look.palette = list;
            explicit_hex.insert("palette");
        }
        if let Some(v) = entry.value("accent-discipline") {
            match v.as_str() {
                Some("none" | "single" | "paired" | "multi") => {
                    self.brand.accent_discipline = v.as_str().map(str::to_owned);
                    if mark_usage {
                        self.mark(cat, "accent-discipline");
                    }
                }
                _ => self.reject_if(
                    mark_usage,
                    cat,
                    "accent-discipline",
                    v,
                    "expected none, single, paired, or multi",
                ),
            }
        }
        if let Some(v) = entry.value("polarity") {
            match v.as_str() {
                Some("light" | "dark") => {
                    let pol = v.as_str().unwrap_or("light").to_owned();
                    self.brand.polarity = Some(pol.clone());
                    self.look.polarity = pol;
                    if mark_usage {
                        self.mark(cat, "polarity");
                    }
                }
                Some("substrate") => {
                    self.brand.polarity = Some("substrate".to_owned());
                    if mark_usage {
                        self.mark(cat, "polarity");
                    }
                }
                _ => self.reject_if(
                    mark_usage,
                    cat,
                    "polarity",
                    v,
                    "expected light, dark, or substrate",
                ),
            }
        }
        if let Some(list) = self.take_str_list(cat, entry, "display-face", mark_usage) {
            self.brand.display_face = list.clone();
            self.look.display_face = list;
        }
        if let Some(list) = self.take_str_list(cat, entry, "body-face", mark_usage) {
            self.brand.body_face = list.clone();
            self.look.body_face = list;
        }
        if let Some(list) = self.take_str_list(cat, entry, "mono-face", mark_usage) {
            self.brand.mono_face = list.clone();
            self.look.mono_face = list;
        }
        if let Some(s) = self.take_str(cat, entry, "display-name", mark_usage) {
            self.brand.display_name = Some(s);
        }
        if let Some(s) = self.take_str(cat, entry, "slogan", mark_usage) {
            self.brand.slogan = Some(s);
        }
        if let Some(s) = self.take_str(cat, entry, "short-name", mark_usage) {
            self.brand.short_name = Some(s);
        }
    }

    fn apply_motion(&mut self, entry: &EntryView) {
        let cat = "motion";
        if let Some(list) = self.take_str_list(cat, entry, "character", true) {
            self.motion.character = list;
        }
        if let Some(text) = self.take_str(cat, entry, "signature", true) {
            self.motion.signature = Some(text);
        }
        if let Some(list) = self.take_str_list(cat, entry, "never", true) {
            self.motion.never = list;
        }
        if let Some(v) = entry.value("move-duration") {
            match range_pair(v, 0.0) {
                Some(r) => {
                    self.motion.move_duration_ms = r;
                    self.mark(cat, "move-duration");
                }
                None => self.reject(cat, "move-duration", v, "expected [min, max] ms >= 0"),
            }
        }
        if let Some(v) = entry.value("motion-pace") {
            match v.as_str() {
                Some("subtle") => {
                    self.motion.motion_pace = "subtle".to_owned();
                    self.motion.motion_pace_scale = 0.7;
                    self.mark(cat, "motion-pace");
                }
                Some("measured") => {
                    self.motion.motion_pace = "measured".to_owned();
                    self.motion.motion_pace_scale = 1.0;
                    self.mark(cat, "motion-pace");
                }
                Some("brisk") => {
                    self.motion.motion_pace = "brisk".to_owned();
                    self.motion.motion_pace_scale = 1.35;
                    self.mark(cat, "motion-pace");
                }
                _ => self.reject(cat, "motion-pace", v, "expected subtle, measured, or brisk"),
            }
        }
        if let Some(v) = entry.value("time-scale") {
            match v.as_str() {
                Some("real-time") => {
                    self.motion.time_scale = "real-time".to_owned();
                    self.motion.time_scale_factor = 1.0;
                    self.mark(cat, "time-scale");
                }
                Some("slow-motion") => {
                    self.motion.time_scale = "slow-motion".to_owned();
                    self.motion.time_scale_factor = 0.5;
                    self.mark(cat, "time-scale");
                }
                Some("time-lapse") => {
                    self.motion.time_scale = "time-lapse".to_owned();
                    self.motion.time_scale_factor = 2.0;
                    self.mark(cat, "time-scale");
                }
                _ => self.reject(
                    cat,
                    "time-scale",
                    v,
                    "expected real-time, slow-motion, or time-lapse",
                ),
            }
        }
        if let Some(v) = entry.value("easing") {
            let curve = match v.as_str() {
                Some("linear") => Some("linear".to_owned()),
                Some("ease-out") => Some("cubic-bezier(0.22, 1, 0.36, 1)".to_owned()),
                Some("ease-in") => Some("cubic-bezier(0.4, 0, 1, 1)".to_owned()),
                Some("ease-in-out") => Some("cubic-bezier(0.45, 0, 0.55, 1)".to_owned()),
                Some("spring") => Some("cubic-bezier(0.34, 1.56, 0.64, 1)".to_owned()),
                Some("stepped") => Some("steps(4, end)".to_owned()),
                Some(s) if s.starts_with("cubic-bezier(") && s.ends_with(')') => Some(s.to_owned()),
                _ => None,
            };
            if let Some(c) = curve {
                self.motion.easing = v.as_str().unwrap_or_default().to_owned();
                self.motion.easing_curve = c;
                self.mark(cat, "easing");
            } else {
                self.reject(cat, "easing", v, "unrecognized easing curve");
            }
        }
        if let Some(v) = entry.value("stillness") {
            match v.as_str() {
                Some("none") => {
                    self.motion.stillness = "none".to_owned();
                    self.motion.stillness_hold_ratio = 0.0;
                    self.mark(cat, "stillness");
                }
                Some("brief") => {
                    self.motion.stillness = "brief".to_owned();
                    self.motion.stillness_hold_ratio = 0.15;
                    self.mark(cat, "stillness");
                }
                Some("measured") => {
                    self.motion.stillness = "measured".to_owned();
                    self.motion.stillness_hold_ratio = 0.35;
                    self.mark(cat, "stillness");
                }
                Some("dominant") => {
                    self.motion.stillness = "dominant".to_owned();
                    self.motion.stillness_hold_ratio = 0.65;
                    self.mark(cat, "stillness");
                }
                _ => self.reject(
                    cat,
                    "stillness",
                    v,
                    "expected none, brief, measured, or dominant",
                ),
            }
        }
        if let Some(v) = entry.value("cadence") {
            match v.as_str() {
                Some("ones") => {
                    self.motion.cadence = "ones".to_owned();
                    self.motion.cadence_step_frames = 1;
                    self.motion.cadence_requested = true;
                    self.mark(cat, "cadence");
                }
                Some("twos") => {
                    self.motion.cadence = "twos".to_owned();
                    self.motion.cadence_step_frames = 2;
                    self.motion.cadence_requested = true;
                    self.mark(cat, "cadence");
                }
                Some("threes") => {
                    self.motion.cadence = "threes".to_owned();
                    self.motion.cadence_step_frames = 3;
                    self.motion.cadence_requested = true;
                    self.mark(cat, "cadence");
                }
                Some("fours") => {
                    self.motion.cadence = "fours".to_owned();
                    self.motion.cadence_step_frames = 4;
                    self.motion.cadence_requested = true;
                    self.mark(cat, "cadence");
                }
                _ => self.reject(cat, "cadence", v, "expected ones, twos, threes, or fours"),
            }
        }
        if let Some(v) = entry.value("weight") {
            match v.as_str() {
                Some("light") => {
                    self.motion.weight = "light".to_owned();
                    self.motion.weight_mass = 0.6;
                    self.mark(cat, "weight");
                }
                Some("balanced") => {
                    self.motion.weight = "balanced".to_owned();
                    self.motion.weight_mass = 1.0;
                    self.mark(cat, "weight");
                }
                Some("heavy") => {
                    self.motion.weight = "heavy".to_owned();
                    self.motion.weight_mass = 1.6;
                    self.mark(cat, "weight");
                }
                _ => self.reject(cat, "weight", v, "expected light, balanced, or heavy"),
            }
        }
        if let Some(list) = self.take_str_list(cat, entry, "reveal", true) {
            self.motion.reveal = list;
        }
        if let Some(list) = self.take_str_list(cat, entry, "path", true) {
            self.motion.path = list;
        }
        if let Some(v) = entry.value("overshoot") {
            match v.as_str() {
                Some("none") => {
                    self.motion.overshoot = "none".to_owned();
                    self.motion.overshoot_amount = 0.0;
                    self.mark(cat, "overshoot");
                }
                Some("subtle") => {
                    self.motion.overshoot = "subtle".to_owned();
                    self.motion.overshoot_amount = 0.06;
                    self.mark(cat, "overshoot");
                }
                Some("bouncy") => {
                    self.motion.overshoot = "bouncy".to_owned();
                    self.motion.overshoot_amount = 0.15;
                    self.mark(cat, "overshoot");
                }
                Some("elastic") => {
                    self.motion.overshoot = "elastic".to_owned();
                    self.motion.overshoot_amount = 0.25;
                    self.mark(cat, "overshoot");
                }
                _ => self.reject(
                    cat,
                    "overshoot",
                    v,
                    "expected none, subtle, bouncy, or elastic",
                ),
            }
        }
        if let Some(v) = entry.value("anticipation") {
            match v.as_str() {
                Some("none") => {
                    self.motion.anticipation = "none".to_owned();
                    self.motion.anticipation_ratio = 0.0;
                    self.mark(cat, "anticipation");
                }
                Some("subtle") => {
                    self.motion.anticipation = "subtle".to_owned();
                    self.motion.anticipation_ratio = 0.08;
                    self.mark(cat, "anticipation");
                }
                Some("pronounced") => {
                    self.motion.anticipation = "pronounced".to_owned();
                    self.motion.anticipation_ratio = 0.18;
                    self.mark(cat, "anticipation");
                }
                _ => self.reject(
                    cat,
                    "anticipation",
                    v,
                    "expected none, subtle, or pronounced",
                ),
            }
        }
        if let Some(v) = entry.value("squash-stretch") {
            match v.as_str() {
                Some("none") => {
                    self.motion.squash_stretch = "none".to_owned();
                    self.motion.squash_stretch_amount = 0.0;
                    self.mark(cat, "squash-stretch");
                }
                Some("subtle") => {
                    self.motion.squash_stretch = "subtle".to_owned();
                    self.motion.squash_stretch_amount = 0.08;
                    self.mark(cat, "squash-stretch");
                }
                Some("expressive") => {
                    self.motion.squash_stretch = "expressive".to_owned();
                    self.motion.squash_stretch_amount = 0.22;
                    self.mark(cat, "squash-stretch");
                }
                _ => self.reject(
                    cat,
                    "squash-stretch",
                    v,
                    "expected none, subtle, or expressive",
                ),
            }
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "stagger",
            |x| x >= 0.0,
            "expected >= 0 ms",
            true,
        ) {
            self.motion.stagger_ms = n;
        }
        if let Some(v) = entry.value("loop") {
            match v.as_str() {
                Some("once" | "loop" | "alternate") => {
                    self.motion.loop_mode = v.as_str().unwrap_or("once").to_owned();
                    self.mark(cat, "loop");
                }
                _ => self.reject(cat, "loop", v, "expected once, loop, or alternate"),
            }
        }
        if let Some(list) = self.take_str_list(cat, entry, "secondary-motion", true) {
            self.motion.secondary_motion = list;
        }
        if let Some(v) = entry.value("shot-duration") {
            match range_pair(v, 0.0) {
                Some(r) => {
                    self.motion.shot_duration_s = Some(r);
                    self.mark(cat, "shot-duration");
                }
                None => self.reject(cat, "shot-duration", v, "expected [min, max] seconds >= 0"),
            }
        }
        if let Some(s) = self.take_str(cat, entry, "cut-rhythm", true) {
            self.motion.cut_rhythm = s;
        }
        if let Some(s) = self.take_str(cat, entry, "transition", true) {
            self.motion.transition = s;
        }
        if let Some(s) = self.take_str(cat, entry, "audio-sync", true) {
            self.motion.audio_sync = s;
        }
        if let Some(v) = entry.value("camera-move") {
            match str_list(v) {
                Some(list) if list.iter().any(|m| m == "viewer-led") => {
                    self.reject(
                        cat,
                        "camera-move",
                        v,
                        "viewer-led requires interactive 3D/VR, not a linear MP4 film",
                    );
                }
                Some(list) => {
                    self.motion.camera_move = list;
                    self.mark(cat, "camera-move");
                }
                None => self.reject(cat, "camera-move", v, "expected list of strings"),
            }
        }
        if let Some(v) = entry.value("camera-pace") {
            match v.as_str() {
                Some("creep") => {
                    self.motion.camera_pace = "creep".to_owned();
                    self.motion.camera_pace_factor = 0.25;
                    self.mark(cat, "camera-pace");
                }
                Some("slow") => {
                    self.motion.camera_pace = "slow".to_owned();
                    self.motion.camera_pace_factor = 0.5;
                    self.mark(cat, "camera-pace");
                }
                Some("measured") => {
                    self.motion.camera_pace = "measured".to_owned();
                    self.motion.camera_pace_factor = 1.0;
                    self.mark(cat, "camera-pace");
                }
                Some("brisk") => {
                    self.motion.camera_pace = "brisk".to_owned();
                    self.motion.camera_pace_factor = 1.5;
                    self.mark(cat, "camera-pace");
                }
                Some("whip") => {
                    self.motion.camera_pace = "whip".to_owned();
                    self.motion.camera_pace_factor = 2.5;
                    self.mark(cat, "camera-pace");
                }
                _ => self.reject(
                    cat,
                    "camera-pace",
                    v,
                    "expected creep, slow, measured, brisk, or whip",
                ),
            }
        }
        if let Some(v) = entry.value("steadiness") {
            match v.as_str() {
                Some("rigid") => {
                    self.motion.steadiness = "rigid".to_owned();
                    self.motion.camera_shake_px = 0.0;
                    self.mark(cat, "steadiness");
                }
                Some("stabilised") => {
                    self.motion.steadiness = "stabilised".to_owned();
                    self.motion.camera_shake_px = 0.5;
                    self.mark(cat, "steadiness");
                }
                Some("handheld") => {
                    self.motion.steadiness = "handheld".to_owned();
                    self.motion.camera_shake_px = 3.0;
                    self.mark(cat, "steadiness");
                }
                Some("shaky") => {
                    self.motion.steadiness = "shaky".to_owned();
                    self.motion.camera_shake_px = 8.0;
                    self.mark(cat, "steadiness");
                }
                _ => self.reject(
                    cat,
                    "steadiness",
                    v,
                    "expected rigid, stabilised, handheld, or shaky",
                ),
            }
        }
    }

    fn apply_look(
        &mut self,
        cat: &str,
        entry: &EntryView,
        mark_usage: bool,
        direct_brand: Option<&EntryView>,
        explicit_hex: &mut BTreeSet<&'static str>,
    ) {
        if let Some(v) = entry.value("brand") {
            match v.as_str() {
                Some(s) => {
                    let ref_brand = entry
                        .references
                        .iter()
                        .find(|(k, _)| k.starts_with("brand/"))
                        .map(|(_, v)| v);
                    if let Some(db) = direct_brand {
                        if db.resolved == s || db.asked == s {
                            self.look.brand = Some(s.to_owned());
                            if mark_usage {
                                self.mark(cat, "brand");
                            }
                        } else {
                            self.look.brand = Some(db.resolved.clone());
                            self.reject_if(
                                mark_usage,
                                cat,
                                "brand",
                                v,
                                format!("superseded by top-level brand {:?}", db.resolved),
                            );
                        }
                    } else if let Some(brand_entry) = ref_brand {
                        self.look.brand = Some(s.to_owned());
                        self.apply_brand("brand", brand_entry, false, explicit_hex);
                        if mark_usage {
                            self.mark(cat, "brand");
                        }
                    } else {
                        self.reject_if(mark_usage, cat, "brand", v, "unresolved brand reference");
                    }
                }
                None => self.reject_if(mark_usage, cat, "brand", v, "expected string"),
            }
        }
        if let Some(list) = self.take_str_list(cat, entry, "character", mark_usage) {
            self.look.character = list;
        }
        if let Some(s) = self.take_str(cat, entry, "signature", mark_usage) {
            self.look.signature = Some(s);
        }
        if let Some(list) = self.take_str_list(cat, entry, "never", mark_usage) {
            self.look.never = list;
        }
        if let Some(v) = entry.value("polarity") {
            match v.as_str() {
                Some("light" | "dark") => {
                    self.look.polarity = v.as_str().unwrap_or("light").to_owned();
                    if mark_usage {
                        self.mark(cat, "polarity");
                    }
                }
                _ => self.reject_if(mark_usage, cat, "polarity", v, "expected light or dark"),
            }
        }
        for fid in [
            "ground",
            "surface",
            "surface-alt",
            "ink",
            "ink-muted",
            "accent",
            "accent-ink",
            "border",
            "info",
            "success",
            "warning",
            "danger",
        ] {
            if let Some(s) = self.take_str(cat, entry, fid, mark_usage) {
                explicit_hex.insert(fid);
                let dst = match fid {
                    "ground" => &mut self.look.ground,
                    "surface" => &mut self.look.surface,
                    "surface-alt" => &mut self.look.surface_alt,
                    "ink" => &mut self.look.ink,
                    "ink-muted" => &mut self.look.ink_muted,
                    "accent" => &mut self.look.accent,
                    "accent-ink" => &mut self.look.accent_ink,
                    "border" => &mut self.look.border,
                    "info" => &mut self.look.info,
                    "success" => &mut self.look.success,
                    "warning" => &mut self.look.warning,
                    _ => &mut self.look.danger,
                };
                *dst = s;
            }
        }
        if let Some(list) = self.take_str_list(cat, entry, "palette", mark_usage) {
            self.look.palette = list;
            explicit_hex.insert("palette");
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "contrast-min",
            |x| x >= 1.0,
            "expected >= 1.0",
            mark_usage,
        ) {
            self.look.contrast_min = n;
        }
        for fid in ["display-face", "body-face", "mono-face"] {
            if let Some(list) = self.take_str_list(cat, entry, fid, mark_usage) {
                let dst = match fid {
                    "display-face" => &mut self.look.display_face,
                    "body-face" => &mut self.look.body_face,
                    _ => &mut self.look.mono_face,
                };
                *dst = list;
            }
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "type-base",
            |x| x > 0.0,
            "expected > 0 px",
            mark_usage,
        ) {
            self.look.type_base_px = n;
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "type-ratio",
            |x| x >= 1.0,
            "expected >= 1.0",
            mark_usage,
        ) {
            self.look.type_ratio = n;
        }
        if let Some(nums) = self.take_num_list(cat, entry, "type-steps", mark_usage) {
            self.look.type_steps_px = Some(nums);
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "weight-display",
            |x| x >= 1.0,
            "expected >= 1",
            mark_usage,
        ) {
            self.look.weight_display = n;
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "weight-body",
            |x| x >= 1.0,
            "expected >= 1",
            mark_usage,
        ) {
            self.look.weight_body = n;
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "line-height",
            |x| x > 0.0,
            "expected > 0",
            mark_usage,
        ) {
            self.look.line_height = n;
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "line-height-display",
            |x| x > 0.0,
            "expected > 0",
            mark_usage,
        ) {
            self.look.line_height_display = n;
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "tracking-display",
            |_| true,
            "expected finite em",
            mark_usage,
        ) {
            self.look.tracking_display_em = n;
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "radius",
            |x| x >= 0.0,
            "expected >= 0 px",
            mark_usage,
        ) {
            self.look.radius_px = n;
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "border-width",
            |x| x >= 0.0,
            "expected >= 0 px",
            mark_usage,
        ) {
            self.look.border_width_px = n;
        }
        for fid in ["border-style", "pattern", "elevation"] {
            if let Some(s) = self.take_str(cat, entry, fid, mark_usage) {
                let dst = match fid {
                    "border-style" => &mut self.look.border_style,
                    "pattern" => &mut self.look.pattern,
                    _ => &mut self.look.elevation,
                };
                *dst = s;
            }
        }
        if let Some(s) = self.take_str(cat, entry, "shadow", mark_usage) {
            self.look.shadow = Some(s);
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "space-base",
            |x| x > 0.0,
            "expected > 0 px",
            mark_usage,
        ) {
            self.look.space_base_px = n;
        }
        if let Some(nums) = self.take_num_list(cat, entry, "space-steps", mark_usage) {
            self.look.space_steps = Some(nums);
        }
    }

    fn apply_graphic(&mut self, entry: &EntryView, explicit_look: Option<&EntryView>) {
        let cat = "graphic";
        if let Some(v) = entry.value("look") {
            match v.as_str() {
                Some(s) => {
                    let has_ref = entry.references.keys().any(|k| k.starts_with("look/"));
                    if let Some(el) = explicit_look {
                        if el.resolved == s || el.asked == s {
                            self.mark(cat, "look");
                        } else {
                            self.reject(
                                cat,
                                "look",
                                v,
                                format!("superseded by top-level look {:?}", el.resolved),
                            );
                        }
                    } else if has_ref {
                        self.mark(cat, "look");
                    } else {
                        self.reject(cat, "look", v, "unresolved look reference");
                    }
                }
                None => self.reject(cat, "look", v, "expected string look reference"),
            }
        }
        if let Some(list) = self.take_str_list(cat, entry, "character", true) {
            self.graphic.character = list;
        }
        if let Some(s) = self.take_str(cat, entry, "signature", true) {
            self.graphic.signature = Some(s);
        }
        if let Some(list) = self.take_str_list(cat, entry, "never", true) {
            self.graphic.never = list;
        }
        for fid in [
            "geometry",
            "paint",
            "colour-strategy",
            "canvas-ground",
            "label-placement",
            "label-backing",
            "title-align",
            "source-line",
            "number-format",
            "line-cap",
            "line-join",
            "dash-style",
        ] {
            if let Some(s) = self.take_str(cat, entry, fid, true) {
                let dst = match fid {
                    "geometry" => &mut self.graphic.geometry,
                    "paint" => &mut self.graphic.paint,
                    "colour-strategy" => &mut self.graphic.colour_strategy,
                    "canvas-ground" => &mut self.graphic.canvas_ground,
                    "label-placement" => &mut self.graphic.label_placement,
                    "label-backing" => &mut self.graphic.label_backing,
                    "title-align" => &mut self.graphic.title_align,
                    "source-line" => &mut self.graphic.source_line,
                    "number-format" => &mut self.graphic.number_format,
                    "line-cap" => &mut self.graphic.line_cap,
                    "line-join" => &mut self.graphic.line_join,
                    _ => &mut self.graphic.dash_style,
                };
                *dst = s;
            }
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "stroke-width",
            |x| x >= 0.0,
            "expected >= 0 px",
            true,
        ) {
            self.graphic.stroke_width_px = n;
        }
        if let Some(n) = self.take_f64(cat, entry, "radius", |x| x >= 0.0, "expected >= 0 px", true)
        {
            self.graphic.radius_px = Some(n);
        }
        if let Some(v) = entry.value("polarity") {
            match v.as_str() {
                Some("light" | "dark") => {
                    let p = v.as_str().unwrap_or("light").to_owned();
                    self.graphic.polarity = Some(p.clone());
                    if !self
                        .used_fields
                        .get("look")
                        .is_some_and(|fs| fs.iter().any(|f| f == "polarity"))
                    {
                        self.look.polarity = p;
                    }
                    self.mark(cat, "polarity");
                }
                _ => self.reject(cat, "polarity", v, "expected light or dark"),
            }
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "mark-contrast-min",
            |x| x >= 1.0,
            "expected >= 1.0",
            true,
        ) {
            self.graphic.mark_contrast_min = n;
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "fill-opacity",
            |x| (0.0..=100.0).contains(&x),
            "expected percentage 0..=100",
            true,
        ) {
            self.graphic.fill_opacity = n;
        }
        if let Some(v) = entry.value("canvas-width") {
            match v
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n > 0)
            {
                Some(w) => {
                    self.graphic.canvas_width_px = Some(w);
                    self.mark(cat, "canvas-width");
                }
                None => self.reject(cat, "canvas-width", v, "expected positive integer px"),
            }
        }
        if let Some(v) = entry.value("aspect") {
            match v
                .as_str()
                .filter(|s| *s == "auto" || parse_aspect(s).is_some())
            {
                Some(a) => {
                    self.graphic.aspect = Some(a.to_owned());
                    self.mark(cat, "aspect");
                }
                None => self.reject(cat, "aspect", v, "expected W:H ratio or auto"),
            }
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "padding",
            |x| x >= 0.0,
            "expected >= 0 px",
            true,
        ) {
            self.graphic.padding_px = n;
        }
        if let Some(n) = self.take_f64(
            cat,
            entry,
            "element-gap",
            |x| x >= 0.0,
            "expected >= 0 px",
            true,
        ) {
            self.graphic.element_gap_px = n;
        }
    }

    fn apply_sound(&mut self, entry: &EntryView) {
        let cat = "sound";
        if let Some(v) = entry.value("loudness") {
            match v
                .as_f64()
                .filter(|x| x.is_finite() && (-70.0..=-5.0).contains(x))
            {
                Some(lufs) => {
                    self.sound.loudness_lufs = Some(lufs);
                    self.mark(cat, "loudness");
                }
                None => self.reject(cat, "loudness", v, "expected LUFS in -70..=-5"),
            }
        }
        if let Some(v) = entry.value("stereo-width") {
            match v.as_str() {
                Some("mono") => {
                    self.sound.stereo_width = StereoWidth::Mono;
                    self.sound.stereo_width_requested = true;
                    self.mark(cat, "stereo-width");
                }
                Some("focused") => {
                    self.sound.stereo_width = StereoWidth::Focused;
                    self.sound.stereo_width_requested = true;
                    self.mark(cat, "stereo-width");
                }
                Some("wide") => {
                    self.sound.stereo_width = StereoWidth::Wide;
                    self.sound.stereo_width_requested = true;
                    self.mark(cat, "stereo-width");
                }
                _ => self.reject(cat, "stereo-width", v, "expected mono, focused, or wide"),
            }
        }
        if let Some(v) = entry.value("attack") {
            match v.as_str() {
                Some("immediate") => {
                    self.sound.attack = "immediate".to_owned();
                    self.sound.default_fade_in_s = 0.0;
                    self.mark(cat, "attack");
                }
                Some("gentle") => {
                    self.sound.attack = "gentle".to_owned();
                    self.sound.default_fade_in_s = 0.04;
                    self.mark(cat, "attack");
                }
                Some("swell") => {
                    self.sound.attack = "swell".to_owned();
                    self.sound.default_fade_in_s = 0.6;
                    self.mark(cat, "attack");
                }
                _ => self.reject(cat, "attack", v, "expected immediate, gentle, or swell"),
            }
        }
        if let Some(v) = entry.value("release") {
            match v.as_str() {
                Some("clean-stop") => {
                    self.sound.release = "clean-stop".to_owned();
                    self.sound.default_fade_out_s = 0.005;
                    self.mark(cat, "release");
                }
                Some("ring-out") => {
                    self.sound.release = "ring-out".to_owned();
                    self.sound.default_fade_out_s = 0.0;
                    self.mark(cat, "release");
                }
                Some("fade-out") => {
                    self.sound.release = "fade-out".to_owned();
                    self.sound.default_fade_out_s = 0.5;
                    self.mark(cat, "release");
                }
                Some("loop") => {
                    self.sound.release = "loop".to_owned();
                    self.sound.default_fade_out_s = 0.0;
                    self.mark(cat, "release");
                }
                _ => self.reject(
                    cat,
                    "release",
                    v,
                    "expected clean-stop, ring-out, fade-out, or loop",
                ),
            }
        }
        if let Some(v) = entry.value("dynamics") {
            match v.as_str() {
                Some("flat") => {
                    self.sound.dynamics = DynamicsMode::Flat;
                    self.mark(cat, "dynamics");
                }
                Some("controlled") => {
                    self.sound.dynamics = DynamicsMode::Controlled;
                    self.mark(cat, "dynamics");
                }
                Some("wide") => {
                    self.sound.dynamics = DynamicsMode::Wide;
                    self.mark(cat, "dynamics");
                }
                _ => self.reject(cat, "dynamics", v, "expected flat, controlled, or wide"),
            }
        }
        if let Some(v) = entry.value("tempo") {
            match v.as_f64().filter(|x| x.is_finite() && *x >= 1.0) {
                Some(bpm) => {
                    self.sound.tempo_bpm = Some(bpm);
                    self.sound.beat_seconds = Some(60.0 / bpm);
                    self.mark(cat, "tempo");
                }
                None => self.reject(cat, "tempo", v, "expected positive BPM"),
            }
        }
    }

    fn apply_person_words(
        &mut self,
        entries: &BTreeMap<String, EntryView>,
        person_words: &[PersonNote],
        explicit_hex: &mut BTreeSet<&'static str>,
    ) -> Result<()> {
        let motion_entry = entries.get("motion");
        let sound_entry = entries.get("sound");
        let look_entry = entries.get("look");
        let brand_entry = entries.get("brand");

        if let Some((phrase, (name, step))) = resolve_word_choice(
            person_words,
            "motion.cadence",
            &[
                ("cadence ones", ("ones", 1_u32)),
                ("on ones", ("ones", 1)),
                ("cadence twos", ("twos", 2)),
                ("on twos", ("twos", 2)),
                ("cadence threes", ("threes", 3)),
                ("on threes", ("threes", 3)),
                ("cadence fours", ("fours", 4)),
                ("on fours", ("fours", 4)),
            ],
        )? {
            let had = motion_entry.and_then(|e| e.value("cadence")).is_some();
            self.motion.cadence = name.to_owned();
            self.motion.cadence_step_frames = step;
            self.motion.cadence_requested = true;
            if had {
                self.override_with_words("motion", "cadence", motion_entry, &phrase);
            }
        }

        let mut lufs_choices: Vec<f64> = Vec::new();
        for note in person_words {
            if let Some(lufs) = extract_lufs(&note.text.to_ascii_lowercase())
                && !lufs_choices.iter().any(|x| (*x - lufs).abs() < 1e-6)
            {
                lufs_choices.push(lufs);
            }
        }
        if lufs_choices.len() > 1 {
            return Err(Refusal::invalid(format!(
                "conflicting person words for sound.loudness: {lufs_choices:?}"
            )));
        }
        if let Some(lufs) = lufs_choices.into_iter().next() {
            let had = sound_entry.and_then(|e| e.value("loudness")).is_some();
            self.sound.loudness_lufs = Some(lufs);
            if had {
                self.override_with_words("sound", "loudness", sound_entry, &format!("{lufs} LUFS"));
            }
        }

        if let Some((phrase, width)) = resolve_word_choice(
            person_words,
            "sound.stereo-width",
            &[
                ("mono audio", StereoWidth::Mono),
                ("stereo mono", StereoWidth::Mono),
                ("focused stereo", StereoWidth::Focused),
                ("wide stereo", StereoWidth::Wide),
            ],
        )? {
            let had = sound_entry.and_then(|e| e.value("stereo-width")).is_some();
            self.sound.stereo_width = width;
            self.sound.stereo_width_requested = true;
            if had {
                self.override_with_words("sound", "stereo-width", sound_entry, &phrase);
            }
        }

        if let Some((phrase, pol)) = resolve_word_choice(
            person_words,
            "look.polarity",
            &[
                ("dark mode", "dark"),
                ("dark polarity", "dark"),
                ("light mode", "light"),
                ("light polarity", "light"),
            ],
        )? {
            let prev_polarity = self.look.polarity.clone();
            let had = look_entry.and_then(|e| e.value("polarity")).is_some();
            self.look.polarity = pol.to_owned();
            if had {
                self.override_with_words("look", "polarity", look_entry, &phrase);
            }
            if prev_polarity != pol {
                explicit_hex.clear();
                self.apply_neutral_palette(pol, explicit_hex);
                for fid in [
                    "ground",
                    "surface",
                    "surface-alt",
                    "ink",
                    "ink-muted",
                    "accent",
                    "accent-ink",
                    "border",
                    "info",
                    "success",
                    "warning",
                    "danger",
                    "palette",
                ] {
                    if look_entry.and_then(|e| e.value(fid)).is_some() {
                        self.override_with_words("look", fid, look_entry, &phrase);
                    }
                    if matches!(fid, "ground" | "ink" | "accent" | "palette")
                        && brand_entry.and_then(|e| e.value(fid)).is_some()
                    {
                        self.override_with_words("brand", fid, brand_entry, &phrase);
                    }
                }
            }
        }

        Ok(())
    }

    /// The usual colours of this ground, except where somebody named a colour.
    fn apply_neutral_palette(&mut self, polarity: &str, skip_fields: &BTreeSet<&'static str>) {
        let usual = self.usual_looks.on(polarity).clone();
        for (fid, val, dst) in [
            ("ground", usual.ground, &mut self.look.ground),
            ("surface", usual.surface, &mut self.look.surface),
            ("surface-alt", usual.surface_alt, &mut self.look.surface_alt),
            ("ink", usual.ink, &mut self.look.ink),
            ("ink-muted", usual.ink_muted, &mut self.look.ink_muted),
            ("accent", usual.accent, &mut self.look.accent),
            ("accent-ink", usual.accent_ink, &mut self.look.accent_ink),
            ("border", usual.border, &mut self.look.border),
            ("info", usual.info, &mut self.look.info),
            ("success", usual.success, &mut self.look.success),
            ("warning", usual.warning, &mut self.look.warning),
            ("danger", usual.danger, &mut self.look.danger),
        ] {
            if !skip_fields.contains(fid) {
                *dst = val;
            }
        }
        if !skip_fields.contains("palette") {
            self.look.palette = usual.palette;
        }
    }

    fn apply_polarity_defaults(&mut self, explicit_hex: &BTreeSet<&'static str>) {
        if self.look.polarity != "dark" {
            return;
        }
        self.apply_neutral_palette("dark", explicit_hex);
    }
}

fn is_negated_occurrence(lower: &str, idx: usize) -> bool {
    let prefix = lower[..idx].trim_end();
    ["not", "no", "never", "avoid", "without"]
        .iter()
        .any(|neg| {
            prefix.strip_suffix(neg).is_some_and(|before| {
                before.is_empty() || before.ends_with(|c: char| !c.is_ascii_alphanumeric())
            })
        })
}

fn resolve_word_choice<T: Copy + PartialEq>(
    notes: &[PersonNote],
    field: &str,
    choices: &[(&str, T)],
) -> Result<Option<(String, T)>> {
    let mut found: Vec<(String, T)> = Vec::new();
    for note in notes {
        let lower = note.text.to_ascii_lowercase();
        for &(phrase, val) in choices {
            let mut offset = 0;
            while let Some(pos) = lower[offset..].find(phrase) {
                let abs = offset + pos;
                let boundary_before = abs == 0
                    || !lower[..abs]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_ascii_alphanumeric());
                let after = abs + phrase.len();
                let boundary_after = after == lower.len()
                    || !lower[after..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphanumeric());
                if boundary_before && boundary_after && !is_negated_occurrence(&lower, abs) {
                    if !found.iter().any(|(_, v)| *v == val) {
                        found.push((phrase.to_owned(), val));
                    }
                    break;
                }
                offset = abs + phrase.len();
            }
        }
    }
    match found.len() {
        0 => Ok(None),
        1 => Ok(found.into_iter().next()),
        _ => {
            let phrases: Vec<&str> = found.iter().map(|(p, _)| p.as_str()).collect();
            Err(Refusal::invalid(format!(
                "conflicting person words for {field}: {}",
                phrases.join(" vs ")
            )))
        }
    }
}

fn mark_in(used: &mut BTreeMap<String, Vec<String>>, cat: &str, field: &str) {
    let list = used.entry(cat.to_owned()).or_default();
    if !list.iter().any(|f| f == field) {
        list.push(field.to_owned());
    }
}

/// Parses `"W:H"` aspect strings like `"16:9"` into `(w, h)`.
pub fn parse_aspect(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once(':')?;
    let w = w.trim().parse::<u32>().ok().filter(|&n| n > 0)?;
    let h = h.trim().parse::<u32>().ok().filter(|&n| n > 0)?;
    Some((w, h))
}

fn str_list(v: &Value) -> Option<Vec<String>> {
    v.as_array().and_then(|arr| {
        arr.iter()
            .map(|x| x.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
    })
}

fn num_list(v: &Value) -> Option<Vec<f64>> {
    v.as_array().and_then(|arr| {
        arr.iter()
            .map(|x| x.as_f64().filter(|n| n.is_finite()))
            .collect::<Option<Vec<_>>>()
    })
}

fn range_pair(v: &Value, min: f64) -> Option<[f64; 2]> {
    let arr = v.as_array()?;
    if arr.len() != 2 {
        return None;
    }
    let lo = arr[0].as_f64().filter(|x| x.is_finite() && *x >= min)?;
    let hi = arr[1].as_f64().filter(|x| x.is_finite() && *x >= lo)?;
    Some([lo, hi])
}

fn extract_lufs(lower: &str) -> Option<f64> {
    let tokens: Vec<&str> = lower.split_whitespace().collect();
    for (i, tok) in tokens.iter().enumerate() {
        if *tok == "lufs" && i > 0 {
            let num =
                tokens[i - 1].trim_matches(|c: char| !c.is_ascii_digit() && c != '-' && c != '.');
            if let Ok(v) = num.parse::<f64>()
                && (-70.0..=-5.0).contains(&v)
            {
                return Some(v);
            }
        }
        if *tok == "loudness" && i + 1 < tokens.len() {
            let num =
                tokens[i + 1].trim_matches(|c: char| !c.is_ascii_digit() && c != '-' && c != '.');
            if let Ok(v) = num.parse::<f64>()
                && (-70.0..=-5.0).contains(&v)
            {
                return Some(v);
            }
        }
    }
    None
}
