//! Tests for `uses.toml` and `src/style.rs`:
//! - every followed field across `motion`, `graphic`, `look`, and `sound` changes `DESIGN` / parameters when varied,
//! - unfollowed fields (`motion.interruptibility`, `graphic.spines`, `sound.genre`, etc.) and unsupported values (`viewer-led`) are reported in `notFollowed`,
//! - person's verbatim words win over derived fields.

use std::collections::BTreeMap;

use cgs::kit::Generator;
use cgs::store::{OrderState, Store};
use cgsm::generator::Motion;
use cgsm::style::ResolvedMotionStyle;
use serde_json::{Map, json};

use crate::common::{StaticDoor, World, entry_from_toml, entry_view_from_toml};

#[test]
fn uses_toml_parses_and_every_followed_field_changes_design_or_params() {
    let uses = Motion::new().uses().unwrap().expect("uses.toml must exist");

    let motion_a = entry_view_from_toml(
        "cdsm",
        "motion",
        "crisp",
        r#"
contract = 1
about = "Motion A"
[fields]
character = ["crisp", "grounded"]
signature = "Snaps quickly then holds still."
never = ["elastic bounce"]
move-duration = [120, 220]
motion-pace = "subtle"
time-scale = "real-time"
easing = "ease-out"
stillness = "brief"
cadence = "ones"
weight = "light"
reveal = ["fade"]
path = ["linear"]
overshoot = "none"
anticipation = "none"
squash-stretch = "none"
stagger = 20
loop = "once"
secondary-motion = ["none"]
shot-duration = [2.0, 4.0]
cut-rhythm = "steady"
transition = "cut"
audio-sync = "independent"
camera-move = ["static"]
camera-pace = "slow"
steadiness = "rigid"
"#,
    );

    let motion_b = entry_view_from_toml(
        "cdsm",
        "motion",
        "brisk",
        r#"
contract = 1
about = "Motion B"
[fields]
character = ["energetic", "buoyant"]
signature = "Sweeps on curved arcs."
never = ["dead-stop holds"]
move-duration = [280, 420]
motion-pace = "brisk"
time-scale = "slow-motion"
easing = "spring"
stillness = "dominant"
cadence = "twos"
weight = "heavy"
reveal = ["slide", "scale"]
path = ["arc", "orbit"]
overshoot = "bouncy"
anticipation = "pronounced"
squash-stretch = "expressive"
stagger = 60
loop = "loop"
secondary-motion = ["chained", "material"]
shot-duration = [5.0, 8.0]
cut-rhythm = "varied"
transition = "whip"
audio-sync = "beat-locked"
camera-move = ["dolly", "pan"]
camera-pace = "brisk"
steadiness = "handheld"
"#,
    );

    let look_a = entry_view_from_toml(
        "cdsl",
        "look",
        "light-a",
        r##"
contract = 1
about = "Look A"
[fields]
character = ["clean"]
signature = "Hairline borders."
never = ["glow"]
polarity = "light"
ground = "#ffffff"
surface = "#f5f5f5"
surface-alt = "#eeeeee"
ink = "#111111"
ink-muted = "#555555"
accent = "#0055ff"
accent-ink = "#ffffff"
border = "#cccccc"
palette = ["#0055ff", "#cc3300"]
info = "#0284c7"
success = "#15803d"
warning = "#b45309"
danger = "#b91c1c"
contrast-min = 4.5
display-face = ["Inter"]
body-face = ["Inter"]
mono-face = ["JetBrains Mono"]
type-base = 16
type-ratio = 1.25
type-steps = [12, 16, 20, 28]
weight-display = 700
weight-body = 400
line-height = 1.5
line-height-display = 1.15
tracking-display = -0.02
radius = 4
border-width = 1
border-style = "solid"
pattern = "none"
elevation = "hairline"
shadow = "0 2px 6px rgba(0,0,0,0.12)"
space-base = 8
space-steps = [0.5, 1, 2, 4]
"##,
    );

    let look_b = entry_view_from_toml(
        "cdsl",
        "look",
        "dark-b",
        r##"
contract = 1
about = "Look B"
[fields]
character = ["editorial"]
signature = "Warm serif contrast."
never = ["neon"]
polarity = "dark"
ground = "#101418"
surface = "#182026"
surface-alt = "#202a33"
ink = "#f0f4f8"
ink-muted = "#9fb3c8"
accent = "#ff6b35"
accent-ink = "#0b0e11"
border = "#334e68"
palette = ["#ff6b35", "#2ec4b6"]
info = "#38bdf8"
success = "#22c55e"
warning = "#f59e0b"
danger = "#ef4444"
contrast-min = 7.0
display-face = ["Georgia"]
body-face = ["Georgia"]
mono-face = ["Fira Code"]
type-base = 18
type-ratio = 1.333
type-steps = [14, 18, 24, 36]
weight-display = 800
weight-body = 500
line-height = 1.65
line-height-display = 1.1
tracking-display = 0.01
radius = 12
border-width = 2
border-style = "dashed"
pattern = "grid"
elevation = "hard-shadow"
shadow = "4px 4px 0 #000000"
space-base = 4
space-steps = [1, 2, 4, 8]
"##,
    );

    let graphic_a = entry_view_from_toml(
        "cdsg",
        "graphic",
        "g-a",
        r#"
contract = 1
about = "Graphic A"
[fields]
character = ["austere"]
signature = "Top rule."
never = ["3d"]
geometry = "geometric"
paint = "solid"
stroke-width = 2
radius = 2
colour-strategy = "accent-highlight"
polarity = "light"
canvas-ground = "look-ground"
mark-contrast-min = 3.0
label-placement = "direct"
label-backing = "none"
title-align = "left"
source-line = "footer-left"
number-format = "grouped"
line-cap = "butt"
line-join = "miter"
dash-style = "solid"
fill-opacity = 100
canvas-width = 1280
aspect = "16:9"
padding = 24
element-gap = 12
"#,
    );

    let graphic_b = entry_view_from_toml(
        "cdsg",
        "graphic",
        "g-b",
        r#"
contract = 1
about = "Graphic B"
[fields]
character = ["playful"]
signature = "Rounded badges."
never = ["sharp corners"]
geometry = "sketch"
paint = "outlined-fill"
stroke-width = 4
radius = 10
colour-strategy = "multi-series"
polarity = "dark"
canvas-ground = "look-surface"
mark-contrast-min = 4.5
label-placement = "callout"
label-backing = "pill"
title-align = "centre"
source-line = "omitted"
number-format = "compact-si"
line-cap = "round"
line-join = "round"
dash-style = "dashed"
fill-opacity = 75
canvas-width = 720
aspect = "1:1"
padding = 40
element-gap = 20
"#,
    );

    let sound_a = entry_view_from_toml(
        "cdsz",
        "sound",
        "s-a",
        r#"
contract = 1
about = "Sound A"
[fields]
loudness = -18
stereo-width = "mono"
attack = "immediate"
release = "clean-stop"
dynamics = "flat"
tempo = 90
"#,
    );

    let sound_b = entry_view_from_toml(
        "cdsz",
        "sound",
        "s-b",
        r#"
contract = 1
about = "Sound B"
[fields]
loudness = -12
stereo-width = "wide"
attack = "swell"
release = "fade-out"
dynamics = "wide"
tempo = 128
"#,
    );

    let brand_a = entry_view_from_toml(
        "cdsb",
        "brand",
        "brand-a",
        r##"
contract = 1
about = "Brand A"
[fields]
character = ["direct"]
signature = "Cobalt rule"
never = ["neon"]
accent = "#1d4ed8"
ground = "#ffffff"
ink = "#111827"
palette = ["#1d4ed8"]
accent-discipline = "single"
polarity = "light"
display-face = ["Georgia"]
body-face = ["Inter"]
mono-face = ["Fira Code"]
display-name = "Brand A"
slogan = "Clear signal"
short-name = "BA"
"##,
    );
    let brand_b = entry_view_from_toml(
        "cdsb",
        "brand",
        "brand-b",
        r##"
contract = 1
about = "Brand B"
[fields]
character = ["playful"]
signature = "Amber band"
never = ["pure grey"]
accent = "#d97706"
ground = "#0b1120"
ink = "#f8fafc"
palette = ["#d97706", "#38bdf8"]
accent-discipline = "paired"
polarity = "dark"
display-face = ["Fraunces"]
body-face = ["Public Sans"]
mono-face = ["IBM Plex Mono"]
display-name = "Brand B"
slogan = "Warm craft"
short-name = "BB"
"##,
    );

    let tone_a = entry_view_from_toml(
        "cdst",
        "tone",
        "tone-a",
        r#"
contract = 1
about = "Tone A"
[fields]
character = ["calm", "exact"]
signature = "Short direct clauses."
never = ["hype"]
formality = "neutral"
warmth = "detached"
enthusiasm = "matter-of-fact"
respect = "respectful"
directness = "direct"
certainty = "assertive"
speaker = "first-plural"
reader = "second-person"
address-form = "polite"
language-tag = "en-GB"
written-for = "ui"
sentence-structure = "paratactic"
grammatical-voice = "active"
tense = "present"
vocabulary = "everyday"
concreteness = "concrete"
figurative-language = "literal"
contractions = "never"
prefer-words = ["utilize -> use"]
aside-marks = ["none"]
heading-case = "sentence"
exclamation-marks = "never"
emoji = "never"
"#,
    );
    let tone_b = entry_view_from_toml(
        "cdst",
        "tone",
        "tone-b",
        r#"
contract = 1
about = "Tone B"
[fields]
character = ["warm", "playful"]
signature = "Conversational questions."
never = ["jargon"]
formality = "casual"
warmth = "warm"
enthusiasm = "enthusiastic"
respect = "candid"
directness = "cushioned"
certainty = "hedged"
speaker = "brand-third"
reader = "impersonal"
address-form = "familiar"
language-tag = "en-US"
written-for = "spoken"
sentence-structure = "hypotactic"
grammatical-voice = "passive"
tense = "future"
vocabulary = "literary"
concreteness = "abstract"
figurative-language = "figurative"
contractions = "preferred"
prefer-words = ["obtain -> get"]
aside-marks = ["parentheses"]
heading-case = "title-ap"
exclamation-marks = "rare"
emoji = "rare"
"#,
    );

    let mut map_a = BTreeMap::new();
    map_a.insert("brand".to_owned(), brand_a);
    map_a.insert("motion".to_owned(), motion_a);
    map_a.insert("look".to_owned(), look_a);
    map_a.insert("graphic".to_owned(), graphic_a);
    map_a.insert("sound".to_owned(), sound_a);
    map_a.insert("tone".to_owned(), tone_a);

    let mut map_b = BTreeMap::new();
    map_b.insert("brand".to_owned(), brand_b);
    map_b.insert("motion".to_owned(), motion_b);
    map_b.insert("look".to_owned(), look_b);
    map_b.insert("graphic".to_owned(), graphic_b);
    map_b.insert("sound".to_owned(), sound_b);
    map_b.insert("tone".to_owned(), tone_b);

    let style_a = ResolvedMotionStyle::resolve(&map_a, &[], false).unwrap();
    let style_b = ResolvedMotionStyle::resolve(&map_b, &[], false).unwrap();

    // Every followed field in uses.toml was marked used.
    for (cat, fields) in &uses.category {
        let used = style_a.used_fields.get(cat).expect(cat);
        for f in fields.keys() {
            if f == "brand" || f == "look" {
                continue;
            }
            assert!(
                used.contains(f),
                "A missing used_field {cat}.{f} in {used:?}"
            );
        }
    }

    // Changing each field changes the emitted DESIGN json or resolved parameters.
    let json_a = style_a.design_json();
    let json_b = style_b.design_json();
    assert_ne!(json_a, json_b);
    for (cat, key) in [
        ("brand", "character"),
        ("brand", "signature"),
        ("brand", "never"),
        ("brand", "accent"),
        ("brand", "ground"),
        ("brand", "ink"),
        ("brand", "palette"),
        ("brand", "accentDiscipline"),
        ("brand", "polarity"),
        ("brand", "displayFace"),
        ("brand", "bodyFace"),
        ("brand", "monoFace"),
        ("brand", "displayName"),
        ("brand", "slogan"),
        ("brand", "shortName"),
        ("motion", "character"),
        ("motion", "signature"),
        ("motion", "never"),
        ("motion", "moveDurationMs"),
        ("motion", "motionPace"),
        ("motion", "timeScale"),
        ("motion", "easing"),
        ("motion", "stillness"),
        ("motion", "cadenceStepFrames"),
        ("motion", "weight"),
        ("motion", "reveal"),
        ("motion", "path"),
        ("motion", "overshoot"),
        ("motion", "anticipation"),
        ("motion", "squashStretch"),
        ("motion", "staggerMs"),
        ("motion", "loop"),
        ("motion", "secondaryMotion"),
        ("motion", "shotDurationS"),
        ("motion", "cutRhythm"),
        ("motion", "transition"),
        ("motion", "audioSync"),
        ("motion", "cameraMove"),
        ("motion", "cameraPace"),
        ("motion", "steadiness"),
        ("look", "polarity"),
        ("look", "ground"),
        ("look", "surface"),
        ("look", "surfaceAlt"),
        ("look", "ink"),
        ("look", "inkMuted"),
        ("look", "accent"),
        ("look", "accentInk"),
        ("look", "border"),
        ("look", "palette"),
        ("look", "info"),
        ("look", "success"),
        ("look", "warning"),
        ("look", "danger"),
        ("look", "contrastMin"),
        ("look", "displayFace"),
        ("look", "bodyFace"),
        ("look", "monoFace"),
        ("look", "typeBasePx"),
        ("look", "typeRatio"),
        ("look", "typeStepsPx"),
        ("look", "weightDisplay"),
        ("look", "weightBody"),
        ("look", "lineHeight"),
        ("look", "lineHeightDisplay"),
        ("look", "trackingDisplayEm"),
        ("look", "radiusPx"),
        ("look", "borderWidthPx"),
        ("look", "borderStyle"),
        ("look", "pattern"),
        ("look", "elevation"),
        ("look", "shadow"),
        ("look", "spaceBasePx"),
        ("look", "spaceSteps"),
        ("graphic", "character"),
        ("graphic", "signature"),
        ("graphic", "never"),
        ("graphic", "geometry"),
        ("graphic", "paint"),
        ("graphic", "strokeWidthPx"),
        ("graphic", "radiusPx"),
        ("graphic", "colourStrategy"),
        ("graphic", "polarity"),
        ("graphic", "canvasGround"),
        ("graphic", "markContrastMin"),
        ("graphic", "labelPlacement"),
        ("graphic", "labelBacking"),
        ("graphic", "titleAlign"),
        ("graphic", "sourceLine"),
        ("graphic", "numberFormat"),
        ("graphic", "lineCap"),
        ("graphic", "lineJoin"),
        ("graphic", "dashStyle"),
        ("graphic", "fillOpacity"),
        ("graphic", "canvasWidthPx"),
        ("graphic", "aspect"),
        ("graphic", "paddingPx"),
        ("graphic", "elementGapPx"),
        ("sound", "attack"),
        ("sound", "release"),
        ("sound", "dynamics"),
        ("sound", "tempoBpm"),
    ] {
        assert_ne!(
            json_a[cat][key], json_b[cat][key],
            "{cat}.{key} did not change between A and B"
        );
    }
    for key in [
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
        "address_form",
        "language_tag",
        "written_for",
        "sentence_structure",
        "grammatical_voice",
        "tense",
        "vocabulary",
        "concreteness",
        "figurative_language",
        "contractions",
        "prefer_words",
        "aside_marks",
        "heading_case",
        "exclamation_marks",
        "emoji",
    ] {
        assert_ne!(
            json_a["tone"]["fields"][key], json_b["tone"]["fields"][key],
            "tone.fields.{key} did not change between A and B"
        );
    }
    assert_ne!(style_a.sound.loudness_lufs, style_b.sound.loudness_lufs);
    assert_ne!(style_a.sound.stereo_width, style_b.sound.stereo_width);
    assert_ne!(
        style_a.sound.default_fade_in_s,
        style_b.sound.default_fade_in_s
    );
    assert_ne!(
        style_a.sound.default_fade_out_s,
        style_b.sound.default_fade_out_s
    );
    assert_ne!(style_a.sound.dynamics, style_b.sound.dynamics);
}

#[test]
fn unfollowed_fields_and_person_words_override_are_reported() {
    let world = World::new("style-nf");
    let motion = entry_from_toml(
        "cdsm",
        "motion",
        "mixed",
        r#"
contract = 1
about = "Mixed"
[fields]
cadence = "ones"
interruptibility = "retargeting"
camera-move = ["viewer-led"]
"#,
    );
    let sound = entry_from_toml(
        "cdsz",
        "sound",
        "song",
        r#"
contract = 1
about = "Song"
[fields]
loudness = -14
genre = ["synth-pop"]
"#,
    );
    let mut entries = Map::new();
    entries.insert("motion".to_owned(), motion);
    entries.insert("sound".to_owned(), sound);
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

    let mut ord = crate::common::order(
        "motion.film",
        crate::common::brief(json!({})),
        json!([]),
        None,
    );
    ord.words = Some("Use cadence twos and loudness -20 LUFS".to_owned());

    let outcome = world.run_with_door(&door, &ord).unwrap();
    assert_eq!(outcome.state, OrderState::Made);

    // `motion.interruptibility` and `sound.genre` are not in uses.toml -> reported by root.
    assert!(
        outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "motion" && nf.field == "interruptibility"),
        "{:?}",
        outcome.not_followed
    );
    assert!(
        outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "sound" && nf.field == "genre"),
        "{:?}",
        outcome.not_followed
    );
    // `motion.camera-move` with `viewer-led` is reported by assembly with reason.
    assert!(
        outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "motion" && nf.field == "camera-move" && nf.reason.is_some()),
        "{:?}",
        outcome.not_followed
    );
    // Person words won over derived `cadence = "ones"` and `loudness = -14`.
    let at = outcome.creations[0];
    let settings = &world.store.recipe(at.creation, at.version).unwrap().rounds[0]
        .made
        .settings;
    assert_eq!(settings["design"]["motion"]["cadenceStepFrames"], 2);
    assert_eq!(settings["design"]["sound"]["loudnessLufs"], -20.0);
    assert!(
        outcome.not_followed.iter().any(|nf| nf.category == "motion"
            && nf.field == "cadence"
            && nf.reason.as_deref().is_some_and(|r| r.contains("words"))),
        "{:?}",
        outcome.not_followed
    );
}

#[test]
fn brand_and_look_brand_inheritance_and_dark_polarity_defaults() {
    let uses = Motion::new().uses().unwrap().expect("uses.toml must exist");
    assert!(
        uses.category.contains_key("brand"),
        "uses.toml must declare [category.brand]"
    );

    let brand_dark = entry_view_from_toml(
        "cdsb",
        "brand",
        "night",
        r##"
contract = 1
about = "Night Brand"
[fields]
character = ["authoritative"]
signature = "Deep midnight with warm amber accent"
never = ["neon green"]
polarity = "dark"
ground = "#090d16"
ink = "#f1f5f9"
accent = "#f59e0b"
palette = ["#f59e0b", "#38bdf8"]
display-face = ["Fraunces", "serif"]
body-face = ["Inter", "sans-serif"]
mono-face = ["JetBrains Mono", "monospace"]
display-name = "Nighthouse"
slogan = "Built steady"
short-name = "NH"
"##,
    );
    let mut look_with_brand = entry_view_from_toml(
        "cdsl",
        "look",
        "inherited",
        r#"
contract = 1
about = "Look referencing brand"
[fields]
brand = "night"
"#,
    );
    look_with_brand
        .references
        .insert("brand/night".to_owned(), brand_dark);

    let resolved = ResolvedMotionStyle::resolve(
        &BTreeMap::from([("look".to_owned(), look_with_brand)]),
        &[],
        false,
    )
    .unwrap();
    assert_eq!(resolved.look.polarity, "dark");
    assert_eq!(resolved.look.ground, "#090d16");
    assert_eq!(resolved.look.ink, "#f1f5f9");
    assert_eq!(resolved.look.accent, "#f59e0b");
    assert_eq!(resolved.look.display_face, vec!["Fraunces", "serif"]);
    assert_eq!(resolved.look.body_face, vec!["Inter", "sans-serif"]);
    assert_eq!(resolved.look.mono_face, vec!["JetBrains Mono", "monospace"]);
    assert_eq!(resolved.brand.display_name.as_deref(), Some("Nighthouse"));

    // graphic.look referencing look entry resolves look tokens into window.DESIGN.look.
    let mut graphic_with_look = entry_view_from_toml(
        "cdsg",
        "graphic",
        "with-look",
        "contract = 1\nabout = \"Graphic referencing look\"\n[fields]\nlook = \"dark-ui\"\n",
    );
    graphic_with_look.references.insert(
        "look/dark-ui".to_owned(),
        entry_view_from_toml(
            "cdsl",
            "look",
            "dark-ui",
            "contract = 1\nabout = \"Dark UI\"\n[fields]\npolarity = \"dark\"\n",
        ),
    );
    let via_graphic = ResolvedMotionStyle::resolve(
        &BTreeMap::from([("graphic".to_owned(), graphic_with_look)]),
        &[],
        false,
    )
    .unwrap();
    assert_eq!(via_graphic.look.polarity, "dark");
    assert_ne!(via_graphic.look.ground, "#f8fafc");
    assert_ne!(via_graphic.look.ink, "#0f172a");

    // Dark polarity without explicit hexes (via person words) switches neutral defaults away from
    // light #f8fafc/#0f172a.
    let dark_note: cgs::noun::PersonNote = serde_json::from_value(json!({
        "at": "2027-01-01T00:00:00Z",
        "kind": "order",
        "text": "Use dark mode"
    }))
    .unwrap();
    let dark_words = ResolvedMotionStyle::resolve(&BTreeMap::new(), &[dark_note], false).unwrap();
    assert_eq!(dark_words.look.polarity, "dark");
    assert_ne!(dark_words.look.ground, "#f8fafc");
    assert_ne!(dark_words.look.ink, "#0f172a");
}

#[test]
fn negated_and_conflicting_person_words_and_invalid_fields_handled() {
    let sound_wide = entry_view_from_toml(
        "cdsz",
        "sound",
        "wide-s",
        "contract = 1\nabout = \"wide\"\n[fields]\nstereo-width = \"wide\"\n",
    );
    let note_ok: cgs::noun::PersonNote = serde_json::from_value(json!({
        "at": "2027-01-01T00:00:00Z",
        "kind": "order",
        "text": "Use cadence ones, not cadence twos; dark mode, not light mode; mono audio"
    }))
    .unwrap();
    let resolved = ResolvedMotionStyle::resolve(
        &BTreeMap::from([("sound".to_owned(), sound_wide)]),
        &[note_ok],
        false,
    )
    .unwrap();
    assert_eq!(resolved.motion.cadence, "ones");
    assert_eq!(resolved.motion.cadence_step_frames, 1);
    assert_eq!(resolved.look.polarity, "dark");
    assert_ne!(resolved.look.ground, "#f8fafc");
    assert_eq!(resolved.sound.stereo_width, cgsm::style::StereoWidth::Mono);
    assert!(resolved.sound.stereo_width_requested);

    // Direct conflicting directives without negation must fail cleanly instead of silent ordering.
    let conflict: cgs::noun::PersonNote = serde_json::from_value(json!({
        "at": "2027-01-01T00:00:00Z",
        "kind": "order",
        "text": "Use cadence ones and cadence twos"
    }))
    .unwrap();
    assert!(ResolvedMotionStyle::resolve(&BTreeMap::new(), &[conflict], false).is_err());

    // Invalid fields must land in not_followed rather than being dropped in silence.
    let bad_motion = entry_view_from_toml(
        "cdsm",
        "motion",
        "bad-m",
        "contract = 1\nabout = \"bad\"\n[fields]\nstagger = -5\n",
    );
    let bad_graphic = entry_view_from_toml(
        "cdsg",
        "graphic",
        "bad-g",
        "contract = 1\nabout = \"bad\"\n[fields]\nfill-opacity = 150\nstroke-width = -1\n",
    );
    let checked = ResolvedMotionStyle::resolve(
        &BTreeMap::from([
            ("motion".to_owned(), bad_motion),
            ("graphic".to_owned(), bad_graphic),
        ]),
        &[],
        false,
    )
    .unwrap();
    assert!(
        checked
            .not_followed
            .iter()
            .any(|nf| nf.category == "motion" && nf.field == "stagger"),
        "{:?}",
        checked.not_followed
    );
    assert!(
        checked
            .not_followed
            .iter()
            .any(|nf| nf.category == "graphic" && nf.field == "fill-opacity"),
        "{:?}",
        checked.not_followed
    );
    assert!(
        checked
            .not_followed
            .iter()
            .any(|nf| nf.category == "graphic" && nf.field == "stroke-width"),
        "{:?}",
        checked.not_followed
    );
}

#[test]
fn undeclared_ref_rejections_duplicate_overrides_polarity_flip_and_superseded_refs() {
    // 1. Referenced look/x under graphic (no top-level entries.look) with invalid polarity
    //    must not push not_followed on undeclared category "look".
    let bad_ref_look = entry_view_from_toml(
        "cdsl",
        "look",
        "sepia-ref",
        "contract = 1\nabout = \"bad pol\"\n[fields]\npolarity = \"sepia\"\n",
    );
    let mut g_with_bad_ref = entry_view_from_toml(
        "cdsg",
        "graphic",
        "g-ref",
        "contract = 1\nabout = \"g\"\n[fields]\nlook = \"sepia-ref\"\n",
    );
    g_with_bad_ref
        .references
        .insert("look/sepia-ref".to_owned(), bad_ref_look);
    let res_ref = ResolvedMotionStyle::resolve(
        &BTreeMap::from([("graphic".to_owned(), g_with_bad_ref)]),
        &[],
        false,
    )
    .unwrap();
    assert!(
        !res_ref.not_followed.iter().any(|nf| nf.category == "look"),
        "must not emit not_followed for undeclared category look: {:?}",
        res_ref.not_followed
    );

    // 2. entries.motion with bogus cadence overridden by person words emits at most ONE not_followed.
    let bogus_cadence = entry_view_from_toml(
        "cdsm",
        "motion",
        "bogus-cad",
        "contract = 1\nabout = \"bad\"\n[fields]\ncadence = \"bogus\"\n",
    );
    let words_cadence: cgs::noun::PersonNote = serde_json::from_value(json!({
        "at": "2027-01-01T00:00:00Z",
        "kind": "order",
        "text": "Use cadence twos"
    }))
    .unwrap();
    let res_dup = ResolvedMotionStyle::resolve(
        &BTreeMap::from([("motion".to_owned(), bogus_cadence)]),
        &[words_cadence],
        false,
    )
    .unwrap();
    let cad_nf_count = res_dup
        .not_followed
        .iter()
        .filter(|nf| nf.category == "motion" && nf.field == "cadence")
        .count();
    assert_eq!(
        cad_nf_count, 1,
        "must not emit duplicate not_followed for motion.cadence: {:?}",
        res_dup.not_followed
    );

    // 3. Person words flipping polarity reset derived hex colours and record colour overrides.
    let light_hex_look = entry_view_from_toml(
        "cdsl",
        "look",
        "explicit-light",
        "contract = 1\nabout = \"l\"\n[fields]\npolarity = \"light\"\nground = \"#ffffff\"\nink = \"#111111\"\n",
    );
    let dark_word: cgs::noun::PersonNote = serde_json::from_value(json!({
        "at": "2027-01-01T00:00:00Z",
        "kind": "order",
        "text": "Use dark mode"
    }))
    .unwrap();
    let flipped_dark = ResolvedMotionStyle::resolve(
        &BTreeMap::from([("look".to_owned(), light_hex_look)]),
        &[dark_word],
        false,
    )
    .unwrap();
    assert_eq!(flipped_dark.look.polarity, "dark");
    assert_ne!(flipped_dark.look.ground, "#ffffff");
    assert_ne!(flipped_dark.look.ink, "#111111");
    assert!(
        flipped_dark
            .not_followed
            .iter()
            .any(|nf| nf.category == "look" && nf.field == "ground"),
        "{:?}",
        flipped_dark.not_followed
    );

    let dark_hex_look = entry_view_from_toml(
        "cdsl",
        "look",
        "explicit-dark",
        "contract = 1\nabout = \"d\"\n[fields]\npolarity = \"dark\"\nground = \"#0b0b0b\"\nink = \"#f0f0f0\"\n",
    );
    let light_word: cgs::noun::PersonNote = serde_json::from_value(json!({
        "at": "2027-01-01T00:00:00Z",
        "kind": "order",
        "text": "Use light mode"
    }))
    .unwrap();
    let flipped_light = ResolvedMotionStyle::resolve(
        &BTreeMap::from([("look".to_owned(), dark_hex_look)]),
        &[light_word],
        false,
    )
    .unwrap();
    assert_eq!(flipped_light.look.polarity, "light");
    assert_ne!(flipped_light.look.ground, "#0b0b0b");
    assert_ne!(flipped_light.look.ink, "#f0f0f0");
    assert!(
        flipped_light
            .not_followed
            .iter()
            .any(|nf| nf.category == "look" && nf.field == "ground"),
        "{:?}",
        flipped_light.not_followed
    );

    // 4. Unresolved or superseded graphic.look and look.brand are recorded in not_followed,
    //    never silently dropped or marked in used_fields.
    let g_other = entry_view_from_toml(
        "cdsg",
        "graphic",
        "g-other",
        "contract = 1\nabout = \"g\"\n[fields]\nlook = \"other\"\n",
    );
    let look_main = entry_view_from_toml(
        "cdsl",
        "look",
        "main",
        "contract = 1\nabout = \"main\"\n[fields]\nbrand = \"missing-brand\"\n",
    );
    let sup = ResolvedMotionStyle::resolve(
        &BTreeMap::from([
            ("graphic".to_owned(), g_other),
            ("look".to_owned(), look_main),
        ]),
        &[],
        false,
    )
    .unwrap();
    assert!(
        !sup.used_fields
            .get("graphic")
            .is_some_and(|u| u.iter().any(|f| f == "look")),
        "superseded graphic.look must not be marked used: {:?}",
        sup.used_fields
    );
    assert!(
        sup.not_followed
            .iter()
            .any(|nf| nf.category == "graphic" && nf.field == "look"),
        "superseded graphic.look must appear in not_followed: {:?}",
        sup.not_followed
    );
    assert!(
        sup.not_followed
            .iter()
            .any(|nf| nf.category == "look" && nf.field == "brand"),
        "unresolved look.brand must appear in not_followed: {:?}",
        sup.not_followed
    );
}

#[test]
fn tone_uses_cgs_tone_and_brief_checks_bcp47_language_tags() {
    let motion = Motion::new();
    let uses = motion.uses().unwrap().expect("uses.toml must exist");
    let tone_uses = uses
        .category
        .get("tone")
        .expect("uses.toml must declare [category.tone] for cdst");
    assert!(tone_uses.contains_key("language-tag"));
    assert!(tone_uses.contains_key("exclamation-marks"));
    assert!(tone_uses.contains_key("heading-case"));

    let decl = motion.declaration();
    let answers: Vec<_> = decl
        .checks
        .iter()
        .flat_map(|c| {
            c.answers
                .iter()
                .map(|a| (a.category.as_str(), a.field.as_str()))
        })
        .collect();
    for field in [
        "language-tag",
        "contractions",
        "prefer-words",
        "aside-marks",
        "heading-case",
        "exclamation-marks",
        "emoji",
    ] {
        assert!(
            answers.contains(&("tone", field)),
            "declaration should declare CheckDecl::answers for tone.{field}"
        );
    }

    let tone_entry = entry_view_from_toml(
        "cdst",
        "tone",
        "calm",
        r#"
contract = 1
about = "Calm clear tone"
[fields]
character = ["calm", "exact"]
never = ["hype"]
language-tag = "en-GB"
heading-case = "sentence"
exclamation-marks = "never"
emoji = "never"
"#,
    );
    let resolved = ResolvedMotionStyle::resolve_for_order(
        &BTreeMap::from([("tone".to_owned(), tone_entry.clone())]),
        &[],
        false,
        None,
    )
    .unwrap();
    let design = resolved.design_json();
    assert!(
        design["tone"]["instructions"]
            .as_array()
            .is_some_and(|a| !a.is_empty()),
        "design.tone.instructions should carry cgs-tone prompt lines: {design:#}"
    );
    assert!(
        resolved
            .used_fields
            .get("tone")
            .is_some_and(|f| f.iter().any(|x| x == "language-tag")),
        "{:?}",
        resolved.used_fields
    );

    // Overriding order.language places tone.language-tag into not_followed.
    let overridden = ResolvedMotionStyle::resolve_for_order(
        &BTreeMap::from([("tone".to_owned(), tone_entry)]),
        &[],
        false,
        Some("de-CH"),
    )
    .unwrap();
    assert!(
        overridden
            .not_followed
            .iter()
            .any(|nf| nf.category == "tone" && nf.field == "language-tag"),
        "overridden tone.language-tag must go to not_followed: {:?}",
        overridden.not_followed
    );

    // Invalid language tags in alt or captions must be refused via cgs::noun::is_language.
    let bad_alt: cgsm::program::Brief = serde_json::from_value(json!({
        "title": "Demo",
        "alt": { "english": "Not a BCP 47 tag" },
        "width": 320,
        "height": 180,
        "fps": 30,
        "seconds": 2.0,
        "poster": 0.5,
        "rights": {
            "holder": "Studio",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    }))
    .unwrap();
    let err = bad_alt.resolve_film(&resolved, true).unwrap_err();
    assert!(err.reason.contains("alt"), "{err:?}");

    let bad_cap: cgsm::program::Brief = serde_json::from_value(json!({
        "title": "Demo",
        "alt": { "en": "Valid" },
        "captions": { "not a tag": "WEBVTT\n\n00:00.000 --> 00:01.000\nhi\n" },
        "width": 320,
        "height": 180,
        "fps": 30,
        "seconds": 2.0,
        "poster": 0.5,
        "rights": {
            "holder": "Studio",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    }))
    .unwrap();
    let err = bad_cap.resolve_film(&resolved, true).unwrap_err();
    assert!(err.reason.contains("captions"), "{err:?}");

    // A heading is written the way the tone says; no work is lost over it.
    let plain = entry_view_from_toml(
        "cdst",
        "tone",
        "plain",
        "contract = 1\nabout = \"plain\"\n[fields]\nexclamation-marks = \"never\"\nheading-case = \"upper\"\n",
    );
    let plain =
        ResolvedMotionStyle::resolve(&BTreeMap::from([("tone".to_owned(), plain)]), &[], false)
            .unwrap();
    let mut loud = bad_cap;
    loud.title = "Hello! the lowercase world".to_owned();
    loud.captions = BTreeMap::new();
    let film = loud.resolve_film(&plain, true).unwrap();
    assert_eq!(film.title, film.title.to_uppercase());
    assert!(!film.title.contains('!'), "{}", film.title);

    // Tone check evaluation catches exclamation-marks=never in brief copy. The heading alone is put
    // right by code, so what is caught here is the description.
    let tone_strict = entry_view_from_toml(
        "cdst",
        "tone",
        "no-bangs",
        "contract = 1\nabout = \"no bangs\"\n[fields]\nexclamation-marks = \"never\"\nheading-case = \"sentence\"\n",
    );
    let tone_entries = BTreeMap::from([("tone".to_owned(), tone_strict)]);
    let mut order_bang = crate::common::order(
        "motion.film",
        crate::common::brief(json!({
            "title": "Hello! the lowercase world",
            "alt": { "en": "A film!" },
        })),
        json!([]),
        None,
    );
    order_bang.rough = true;
    order_bang
        .entries
        .insert("tone".to_owned(), "no-bangs".to_owned());
    let dummy_made = cgs::kit::Made {
        outputs: Vec::new(),
        alt: BTreeMap::new(),
        captions: Vec::new(),
        language: None,
        rights: cgs::noun::Rights {
            holder: "Studio".to_owned(),
            license: "CC-BY-4.0".to_owned(),
            territories: vec!["001".to_owned()],
            audience: "general".to_owned(),
            third_party: Vec::new(),
        },
        people: Vec::new(),
        settings: Map::new(),
        prompt: None,
        seed: None,
        by: cgs::noun::By::CODE,
        used_fields: BTreeMap::new(),
        not_followed: Vec::new(),
        adjustments: Vec::new(),
        check_results: Vec::new(),
        marks: Vec::new(),
    };
    assert!(matches!(
        cgsm::checks::evaluate(
            "m.exclamation_marks",
            &order_bang,
            &tone_entries,
            &[],
            true,
            &dummy_made
        ),
        cgs::kit::Finding::Faults(_)
    ));
}
