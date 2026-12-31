//! The checks of a film. Every output property is measured directly on the finished MP4 bytes
//! and matched against the order brief, `cds` descriptions, and `cdsq` criteria.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use cgs::descriptions::{EntryCheck, EntryView, MadeEntryCheck};
use cgs::door::Usual;
use cgs::kit::{Check, Fault, Finding, Made, Make};
use cgs::noun::{CdsqAnswer, CheckDecl, Judge, Order, PersonNote};
use cgs::reason::ReasonCode;
use cgs_tone::{CheckOptions, CheckOutcome, ToneSetting, WrittenFor};
use serde_json::Value;

use crate::measure::{self, CadenceVerdict, FrameProbe};
use crate::process::TempDir;
use crate::program::{Brief, is_visual_part_kind};
use crate::sound::SoundReport;
use crate::style::{ResolvedMotionStyle, StereoWidth, parse_aspect};
use crate::usual;

/// Id and reason code of each check.
pub const CHECKS: [(&str, ReasonCode); 21] = [
    ("m.rules", ReasonCode::Defect),
    ("m.page", ReasonCode::TextUnreadable),
    ("m.picture", ReasonCode::Dimensions),
    ("m.duration", ReasonCode::Duration),
    ("m.empty", ReasonCode::Defect),
    ("m.flicker", ReasonCode::Defect),
    ("m.frame_jump", ReasonCode::Defect),
    ("m.cadence", ReasonCode::OffStyle),
    ("m.aspect", ReasonCode::Dimensions),
    ("m.canvas_width", ReasonCode::Dimensions),
    ("m.loudness", ReasonCode::Loudness),
    ("m.silence", ReasonCode::Silence),
    ("m.stereo_width", ReasonCode::OffStyle),
    ("m.captions", ReasonCode::Captions),
    ("m.language_tag", ReasonCode::Language),
    ("m.contractions", ReasonCode::OffStyle),
    ("m.prefer_words", ReasonCode::OffStyle),
    ("m.aside_marks", ReasonCode::OffStyle),
    ("m.heading_case", ReasonCode::Type),
    ("m.exclamation_marks", ReasonCode::OffStyle),
    ("m.emoji", ReasonCode::OffStyle),
];

/// The longest a film may show one single colour, in seconds.
const EMPTY_SECONDS: f64 = 0.5;

fn ans(category: &str, field: &str, measure: &str) -> CdsqAnswer {
    CdsqAnswer {
        category: category.to_owned(),
        field: field.to_owned(),
        measure: Some(measure.to_owned()),
    }
}

fn tone_cdsq_id(id: &str) -> Option<&'static str> {
    match id {
        "m.language_tag" => Some("cdsq.tone.language-tag"),
        "m.contractions" => Some("cdsq.tone.contractions"),
        "m.prefer_words" => Some("cdsq.tone.prefer-words"),
        "m.aside_marks" => Some("cdsq.tone.aside-marks"),
        "m.heading_case" => Some("cdsq.tone.heading-case"),
        "m.exclamation_marks" => Some("cdsq.tone.exclamation-marks"),
        "m.emoji" => Some("cdsq.tone.emoji"),
        _ => None,
    }
}

/// `cdsq` code checks answered directly from rendered MP4 measurement or `cgs-tone` checks.
pub fn cdsq_answers(id: &str) -> Vec<CdsqAnswer> {
    if let Some(cdsq_id) = tone_cdsq_id(id)
        && let Some(info) = cgs_tone::CODE_CHECKS.iter().find(|c| c.id == cdsq_id)
    {
        return vec![ans("tone", info.field, info.measure)];
    }
    match id {
        "m.picture" => vec![ans("motion", "whole", "video.encoded_stream")],
        "m.flicker" => vec![ans("motion", "whole", "video.flicker")],
        "m.frame_jump" => vec![ans("motion", "whole", "video.frame_jump")],
        "m.cadence" => vec![ans("motion", "cadence", "video.cadence")],
        "m.aspect" => vec![ans("graphic", "aspect", "image.aspect")],
        "m.canvas_width" => vec![ans("graphic", "canvas-width", "layout.canvas_width")],
        "m.stereo_width" => vec![ans("sound", "stereo-width", "audio.stereo_width")],
        _ => Vec::new(),
    }
}

pub fn declared() -> Vec<CheckDecl> {
    CHECKS
        .iter()
        .map(|&(id, code)| CheckDecl {
            id: id.to_owned(),
            code,
            answers: cdsq_answers(id),
        })
        .collect()
}

struct MotionCheck {
    id: &'static str,
    code: ReasonCode,
    sandbox: bool,
}

pub fn all_in(sandbox: bool) -> Vec<Box<dyn Check>> {
    CHECKS
        .iter()
        .map(|&(id, code)| Box::new(MotionCheck { id, code, sandbox }) as Box<dyn Check>)
        .collect()
}

pub fn all() -> Vec<Box<dyn Check>> {
    all_in(crate::cage::sandbox_enabled())
}

impl Check for MotionCheck {
    fn id(&self) -> &str {
        self.id
    }

    fn code(&self) -> ReasonCode {
        self.code
    }

    fn commit(&self) -> Option<String> {
        option_env!("CGS_BUILD_COMMIT").map(str::to_owned)
    }

    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        self.judge(made, make)
    }
}

fn vtt_cue_lines(vtt: &str) -> Vec<&str> {
    vtt.lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty()
                && *line != "WEBVTT"
                && !line.starts_with("NOTE")
                && !line.contains("-->")
                && !line.bytes().all(|b| b.is_ascii_digit())
        })
        .collect()
}

fn collect_json_strings<'a>(val: &'a Value, out: &mut Vec<&'a str>) {
    match val {
        Value::String(s) => out.push(s.as_str()),
        Value::Array(arr) => {
            for v in arr {
                collect_json_strings(v, out);
            }
        }
        Value::Object(obj) => {
            for v in obj.values() {
                collect_json_strings(v, out);
            }
        }
        _ => {}
    }
}

fn collect_untagged_copy<'a>(
    brief: &'a Brief,
    film: &'a crate::program::Film,
    lines: &mut Vec<&'a str>,
) {
    lines.push(film.title.as_str());
    for v in brief.words.values() {
        collect_json_strings(v, lines);
    }
    for sc in &film.scenes {
        if let Some(words) = &sc.words {
            lines.push(words.as_str());
        }
    }
    for cue in &film.cues {
        if let Some(words) = &cue.words {
            lines.push(words.as_str());
        }
    }
}

fn collect_captions<'a>(
    film: &'a crate::program::Film,
    made: &'a Made,
) -> Vec<(&'a str, Vec<&'a str>)> {
    if made.captions.is_empty() {
        film.captions
            .iter()
            .map(|(lang, vtt)| (lang.as_str(), vtt_cue_lines(vtt)))
            .collect()
    } else {
        made.captions
            .iter()
            .filter_map(|track| {
                std::str::from_utf8(&track.bytes)
                    .ok()
                    .map(|vtt| (track.language.as_str(), vtt_cue_lines(vtt)))
            })
            .collect()
    }
}

fn film_copy_text(brief: &Brief, film: &crate::program::Film, made: &Made) -> String {
    let mut lines = Vec::new();
    collect_untagged_copy(brief, film, &mut lines);
    for text in film.alt.values() {
        lines.push(text.as_str());
    }
    for (_, cues) in collect_captions(film, made) {
        lines.extend(cues);
    }
    lines.join("\n")
}

fn merge_tone_outcomes(outcomes: Vec<CheckOutcome>) -> Finding {
    let mut faults = Vec::new();
    let mut unproven_reason: Option<String> = None;
    for outcome in outcomes {
        match outcome {
            CheckOutcome::Pass => {}
            CheckOutcome::Fail(fs) => faults.extend(
                fs.into_iter()
                    .map(|f| Fault::new(f.note, f.fix).with_place(f.place)),
            ),
            CheckOutcome::Unproven { reason } => {
                if unproven_reason.is_none() {
                    unproven_reason = Some(reason);
                }
            }
        }
    }
    if !faults.is_empty() {
        Finding::Faults(faults)
    } else if let Some(reason) = unproven_reason {
        Finding::unproven(reason)
    } else {
        Finding::Pass
    }
}

fn eval_tone_check(
    cdsq_id: &str,
    order: &Order,
    brief: &Brief,
    film: &crate::program::Film,
    style: &ResolvedMotionStyle,
    made: &Made,
) -> Finding {
    if let Some(field) = cdsq_id.strip_prefix("cdsq.tone.")
        && style
            .not_followed
            .iter()
            .any(|nf| nf.category == "tone" && nf.field == field)
        && !(field == "language-tag" && order.language.is_some())
    {
        return Finding::unproven(format!("tone.{field} was not followed"));
    }
    let known_proper: Vec<&str> = [
        style.brand.display_name.as_deref(),
        style.brand.short_name.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect();
    let is_sung = matches!(
        style.tone.written_for.as_ref().and_then(|s| s.as_value()),
        Some(WrittenFor::Sung)
    );
    let bare_title = cdsq_id == "cdsq.tone.heading-case";

    if cdsq_id == "cdsq.tone.language-tag" {
        if order.language.is_none() && style.tone.language_tag.is_none() {
            return Finding::Pass;
        }
        if order.language.is_none()
            && matches!(style.tone.language_tag, Some(ToneSetting::Example(_)))
        {
            let text = film_copy_text(brief, film, made);
            let opts = CheckOptions {
                language_override: None,
                bare_title: false,
                is_sung,
                known_proper_nouns: &known_proper,
            };
            return merge_tone_outcomes(vec![cgs_tone::check(cdsq_id, &style.tone, &text, &opts)]);
        }
        let active_tag = order.language.as_deref().or_else(|| {
            style
                .tone
                .language_tag
                .as_ref()
                .and_then(ToneSetting::as_value)
                .map(String::as_str)
        });
        let same_tag = |tag: &str| active_tag.is_some_and(|t| t.eq_ignore_ascii_case(tag));
        let mut active_lines = Vec::new();
        collect_untagged_copy(brief, film, &mut active_lines);
        let mut extra_tracks: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (tag, text) in &film.alt {
            if same_tag(tag) {
                active_lines.push(text.as_str());
            } else {
                extra_tracks
                    .entry(tag.as_str())
                    .or_default()
                    .push(text.as_str());
            }
        }
        for (tag, cues) in collect_captions(film, made) {
            if same_tag(tag) {
                active_lines.extend(cues);
            } else {
                extra_tracks.entry(tag).or_default().extend(cues);
            }
        }
        let mut outcomes = Vec::new();
        if active_tag.is_some() {
            let active_text = active_lines.join("\n");
            let opts = CheckOptions {
                language_override: active_tag,
                bare_title: false,
                is_sung,
                known_proper_nouns: &known_proper,
            };
            outcomes.push(cgs_tone::check(cdsq_id, &style.tone, &active_text, &opts));
        }
        for (tag, lines) in extra_tracks {
            let track_text = lines.join("\n");
            let opts = CheckOptions {
                language_override: Some(tag),
                bare_title: false,
                is_sung,
                known_proper_nouns: &known_proper,
            };
            outcomes.push(cgs_tone::check(cdsq_id, &style.tone, &track_text, &opts));
        }
        return merge_tone_outcomes(outcomes);
    }

    let text = if bare_title {
        film.title.clone()
    } else {
        film_copy_text(brief, film, made)
    };
    let opts = CheckOptions {
        language_override: order.language.as_deref(),
        bare_title,
        is_sung,
        known_proper_nouns: &known_proper,
    };
    merge_tone_outcomes(vec![cgs_tone::check(cdsq_id, &style.tone, &text, &opts)])
}

fn fault(note: impl Into<String>, fix: impl Into<String>) -> Finding {
    Finding::Faults(vec![Fault::new(note, fix)])
}

/// The findings an assembly noted under `name`, as lines.
fn noted(made: &Made, name: &str) -> Finding {
    let Some(list) = made.settings.get(name).and_then(Value::as_array) else {
        return fault(
            format!("the round notes nothing on {name}"),
            format!("run {name} verification before evaluating checks"),
        );
    };
    let faults: Vec<Fault> = list
        .iter()
        .take(10)
        .map(|f| {
            let msg = match (f["file"].as_str(), f["code"].as_str()) {
                (Some(file), _) => format!(
                    "{file}:{}: {}",
                    f["line"],
                    f["message"].as_str().unwrap_or("")
                ),
                (None, code) => format!(
                    "{}: {}",
                    code.unwrap_or(""),
                    f["message"].as_str().unwrap_or("")
                ),
            };
            let mut item = Fault::new(msg, format!("resolve {name} findings in scene program"));
            if let Some(sec) = f["second"].as_f64() {
                item = item.with_time_ms((sec * 1000.0).round().max(0.0) as u64);
            }
            item
        })
        .collect();
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

/// Runs `look` on the finished film as a file, marking checks unproven if rendering stopped
/// earlier on `m.rules` or `m.page` findings.
fn on_film<T>(made: &Made, look: impl FnOnce(&Path) -> crate::Result<T>) -> Result<T, Finding> {
    let Some(video) = made.outputs.iter().find(|o| o.role == "film") else {
        let stopped_early = ["rules", "page"].iter().any(|k| {
            made.settings
                .get(*k)
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty())
        });
        if stopped_early {
            return Err(Finding::unproven(
                "stopped on rules/page findings before drawing",
            ));
        }
        return Err(Finding::fail("no film was made"));
    };
    let dir = TempDir::new("check").map_err(|r| Finding::fail(r.reason))?;
    let path = dir.path().join("film.mp4");
    std::fs::write(&path, &video.bytes).map_err(|e| Finding::fail(e.to_string()))?;
    look(&path).map_err(|r| Finding::fail(r.reason))
}

fn less_far_key_for_check(id: &str) -> Option<String> {
    if let Some(cdsq_id) = tone_cdsq_id(id)
        && let Some(field) = cdsq_id.strip_prefix("cdsq.tone.")
    {
        return Some(format!("tone.{field}"));
    }
    match id {
        "m.picture" | "m.flicker" | "m.frame_jump" => Some("motion.whole".to_owned()),
        "m.cadence" => Some("motion.cadence".to_owned()),
        "m.aspect" => Some("graphic.aspect".to_owned()),
        "m.canvas_width" => Some("graphic.canvas-width".to_owned()),
        "m.loudness" => Some("sound.loudness".to_owned()),
        "m.stereo_width" => Some("sound.stereo-width".to_owned()),
        _ => None,
    }
}

impl MotionCheck {
    fn judge(&self, made: &Made, make: &Make<'_>) -> Finding {
        let less_far: BTreeSet<String> = make
            .tool
            .map(|t| t.spec().uses.less_far.keys().cloned().collect())
            .unwrap_or_default();
        evaluate_in_with_less_far(
            self.id,
            make.order,
            make.entries,
            make.person_words,
            make.order.rough,
            made,
            self.sandbox,
            &less_far,
            make.design.usual(),
        )
    }
}

/// Evaluates one named check against `made` and the resolved order / `cds` inputs.
pub fn evaluate_in(
    id: &str,
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
    person_words: &[PersonNote],
    rough: bool,
    made: &Made,
    sandbox: bool,
) -> Finding {
    evaluate_in_with_less_far(
        id,
        order,
        entries,
        person_words,
        rough,
        made,
        sandbox,
        &BTreeSet::new(),
        usual::copy(),
    )
}

/// Evaluates one named check, treating fields declared in `less_far` by the active tool as
/// unproven rather than failing.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_in_with_less_far(
    id: &str,
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
    person_words: &[PersonNote],
    rough: bool,
    made: &Made,
    sandbox: bool,
    less_far: &BTreeSet<String>,
    usual: &Usual,
) -> Finding {
    if let Some(key) = less_far_key_for_check(id)
        && less_far.contains(&key)
    {
        return Finding::unproven(format!("{key} is listed in active tool uses.less_far"));
    }
    let brief = match Brief::from_map(&order.brief) {
        Ok(b) => b,
        Err(r) => return Finding::fail(r.reason),
    };
    let style = match ResolvedMotionStyle::resolve_for_order_with_less_far(
        entries,
        person_words,
        rough,
        order.language.as_deref(),
        less_far,
        usual,
    ) {
        Ok(s) => s,
        Err(r) => return Finding::fail(r.reason),
    };
    let film = match brief.resolve_film(&style, rough) {
        Ok(f) => f,
        Err(r) => return Finding::fail(r.reason),
    };
    if let Some(cdsq_id) = tone_cdsq_id(id) {
        return eval_tone_check(cdsq_id, order, &brief, &film, &style, made);
    }
    let sound = made
        .settings
        .get("hasSound")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| {
            !film.sound.is_empty()
                || brief
                    .parts
                    .iter()
                    .any(|p| !p.optional && !is_visual_part_kind(&p.kind))
        });
    let cut_frames: Vec<u64> = film
        .scenes
        .iter()
        .flat_map(|s| [s.start, s.end])
        .filter(|&t| t > 0.0 && t < film.seconds)
        .map(|t| (t * f64::from(film.fps)).round() as u64)
        .collect();

    match id {
        "m.rules" => noted(made, "rules"),
        "m.page" => noted(made, "page"),
        "m.picture" => match on_film(made, |p| {
            Ok((
                measure::picture_in(p, sandbox)?,
                measure::pts_monotonic_in(p, sandbox)?,
            ))
        }) {
            Ok((p, pts_ok)) => {
                let found = (
                    p.codec.as_str(),
                    p.pixel_format.as_str(),
                    p.width,
                    p.height,
                    p.rate.as_str(),
                );
                let rate = format!("{}/1", film.fps);
                let wanted = ("h264", "yuv420p", film.width, film.height, rate.as_str());
                let colour = [&p.space, &p.transfer, &p.primaries];
                let range_ok = p.range == "tv";
                if found == wanted && colour.iter().all(|c| *c == "bt709") && range_ok && pts_ok {
                    Finding::Pass
                } else {
                    fault(
                        format!(
                            "got {found:?} {colour:?} range={:?} pts_ok={pts_ok}, wanted {wanted:?} in bt709 tv",
                            p.range
                        ),
                        "encode MP4 as h264 yuv420p bt709 tv range at ordered dimensions/fps with uniform PTS",
                    )
                }
            }
            Err(f) => f,
        },
        "m.duration" => match on_film(made, |p| measure::picture_in(p, sandbox)) {
            Ok(p) if p.frames == film.frames() => Finding::Pass,
            Ok(p) => fault(
                format!("{} frames, wanted {}", p.frames, film.frames()),
                "render exact seconds * fps frame count",
            ),
            Err(f) => f,
        },
        "m.empty" => match on_film(made, |p| measure::longest_empty_in(p, sandbox)) {
            Ok(run) => {
                let seconds = run as f64 / f64::from(film.fps);
                if seconds <= EMPTY_SECONDS {
                    Finding::Pass
                } else {
                    fault(
                        format!("{seconds:.2} s of one single colour"),
                        "keep visible motion or visual change every <= 0.5 s",
                    )
                }
            }
            Err(f) => f,
        },
        "m.flicker" => match on_film(made, |p| {
            measure::detect_flicker_in(p, &cut_frames, sandbox)
        }) {
            Ok(FrameProbe::Clean) => Finding::Pass,
            Ok(FrameProbe::AtFrame(frame)) => {
                let ms = frame * 1000 / u64::from(film.fps);
                Finding::Faults(vec![
                    Fault::new(
                        format!("1-frame flicker spike at frame {frame} ({ms} ms)"),
                        "remove 1-frame flash or z-fighting flicker",
                    )
                    .with_time_ms(ms),
                ])
            }
            Ok(FrameProbe::Unproven(why)) => Finding::unproven(why),
            Err(f) => f,
        },
        "m.frame_jump" => {
            if style.motion.cut_rhythm != "continuous" && film.scenes.is_empty() {
                return Finding::unproven(
                    "non-continuous cut-rhythm without explicit scenes; unscripted cut jumps unmeasured",
                );
            }
            match on_film(made, |p| {
                measure::detect_frame_jump_in(p, &cut_frames, sandbox)
            }) {
                Ok(FrameProbe::Clean) => Finding::Pass,
                Ok(FrameProbe::AtFrame(frame)) => {
                    let ms = frame * 1000 / u64::from(film.fps);
                    Finding::Faults(vec![
                        Fault::new(
                            format!("unscripted frame jump spike at frame {frame} ({ms} ms)"),
                            "smooth sudden pop or declare intentional scene cut in brief.scenes",
                        )
                        .with_time_ms(ms),
                    ])
                }
                Ok(FrameProbe::Unproven(why)) => Finding::unproven(why),
                Err(f) => f,
            }
        }
        "m.cadence" => {
            if !style.motion.cadence_requested && style.motion.cadence_step_frames <= 1 {
                return Finding::Pass;
            }
            match on_film(made, |p| {
                measure::check_cadence_in(p, style.motion.cadence_step_frames, sandbox)
            }) {
                Ok(CadenceVerdict::Pass) => Finding::Pass,
                Ok(CadenceVerdict::Fail(why)) => {
                    fault(why, "step motion keyframes at the exact ordered cadence")
                }
                Ok(CadenceVerdict::Unproven(why)) => Finding::unproven(why),
                Err(f) => f,
            }
        }
        "m.aspect" => {
            let Some(aspect) = style.graphic.aspect.as_deref() else {
                return Finding::Pass;
            };
            if aspect == "auto" {
                return Finding::Pass;
            }
            let Some((aw, ah)) = parse_aspect(aspect) else {
                return fault(format!("invalid aspect {aspect:?}"), "use W:H aspect ratio");
            };
            let want = f64::from(aw) / f64::from(ah);
            if let (Some(bw), Some(bh)) = (brief.width, brief.height)
                && bw > 0
                && bh > 0
            {
                let explicit = f64::from(bw) / f64::from(bh);
                if ((explicit - want) / want).abs() > 0.015 {
                    return Finding::unproven(format!(
                        "brief dimensions {bw}x{bh} override graphic.aspect ({aspect})"
                    ));
                }
            }
            match on_film(made, |p| measure::picture_in(p, sandbox)) {
                Ok(p) if p.width > 0 && p.height > 0 => {
                    let got = f64::from(p.width) / f64::from(p.height);
                    if ((got - want) / want).abs() <= 0.015 {
                        Finding::Pass
                    } else {
                        fault(
                            format!(
                                "aspect {:.3} ({}x{}) differs from {} ({want:.3})",
                                got, p.width, p.height, aspect
                            ),
                            "match film width/height to graphic.aspect",
                        )
                    }
                }
                Ok(p) => fault(
                    format!("invalid dimensions {}x{}", p.width, p.height),
                    "use positive even pixel dimensions",
                ),
                Err(f) => f,
            }
        }
        "m.canvas_width" => {
            let Some(cw) = style.graphic.canvas_width_px else {
                return Finding::Pass;
            };
            if brief.width.is_some_and(|w| w != cw) {
                return Finding::unproven(format!(
                    "brief.width ({}) overrides graphic.canvas-width ({cw})",
                    brief.width.unwrap_or(cw)
                ));
            }
            match on_film(made, |p| measure::picture_in(p, sandbox)) {
                Ok(p) if p.width == cw => Finding::Pass,
                Ok(p) => fault(
                    format!("width {} px, wanted {cw} px", p.width),
                    "align width with graphic.canvas-width",
                ),
                Err(f) => f,
            }
        }
        "m.loudness" if sound => match on_film(made, |p| measure::loudness_in(p, sandbox)) {
            Ok(measured) => {
                let target = film
                    .loudness
                    .or(style.sound.loudness_lufs)
                    .unwrap_or_else(|| film.target_loudness());
                match (measured.integrated, measured.true_peak) {
                    (Some(i), Some(tp)) if (i - target).abs() <= 1.0 && tp <= -1.0 => Finding::Pass,
                    (i, tp) => fault(
                        format!(
                            "{i:?} LUFS and {tp:?} dBTP, wanted {target} within 1 LU and at most -1 dBTP"
                        ),
                        "adjust mix levels or dynamics headroom to hit target LUFS with <= -1 dBTP peak",
                    ),
                }
            }
            Err(f) => f,
        },
        "m.silence" if sound => {
            match on_film(made, |p| measure::has_audio_in(p, sandbox)) {
                Ok(true) => {}
                Ok(false) => {
                    return fault(
                        "sound is ordered and the film has none",
                        "mux ordered audio track into film output",
                    );
                }
                Err(f) => return f,
            }
            match on_film(made, |p| measure::loudness_in(p, sandbox)) {
                Ok(l) => match l.integrated {
                    Some(i) if i > -60.0 => Finding::Pass,
                    i => fault(
                        format!("the sound is silent ({i:?} LUFS)"),
                        "supply audible non-silent audio track above -60 LUFS",
                    ),
                },
                Err(f) => f,
            }
        }
        "m.stereo_width" => {
            if !style.sound.stereo_width_requested {
                return Finding::Pass;
            }
            if !sound {
                return Finding::unproven("no sound ordered; stereo-width unmeasured");
            }
            match on_film(made, |p| measure::stereo_side_to_mid_ratio_in(p, sandbox)) {
                Ok(None) => Finding::unproven("silent or missing audio; stereo-width unmeasured"),
                Ok(Some(ratio)) => match style.sound.stereo_width {
                    StereoWidth::Mono if ratio > 0.03 => fault(
                        format!("stereo side/mid ratio {ratio:.3} exceeds 0.03 for mono"),
                        "sum L/R channels cleanly to mono",
                    ),
                    StereoWidth::Focused if ratio > 0.65 => fault(
                        format!("stereo side/mid ratio {ratio:.3} exceeds 0.65 for focused"),
                        "narrow stereo spread to <= 0.65 side/mid ratio",
                    ),
                    StereoWidth::Wide if ratio < 0.05 => fault(
                        format!("stereo side/mid ratio {ratio:.3} is below 0.05 for wide"),
                        "provide stereo content with distinct L/R side energy for wide mode",
                    ),
                    _ => Finding::Pass,
                },
                Err(f) => f,
            }
        }
        "m.captions" => {
            for track in &made.captions {
                if let Err(why) =
                    measure::check_vtt(&String::from_utf8_lossy(&track.bytes), film.seconds)
                {
                    return fault(
                        format!("captions {}: {why}", track.language),
                        "ensure cues are valid WebVTT strictly inside 0..seconds",
                    );
                }
            }
            Finding::Pass
        }
        // Loudness and silence of a film without sound.
        _ => Finding::Pass,
    }
}

pub fn evaluate(
    id: &str,
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
    person_words: &[PersonNote],
    rough: bool,
    made: &Made,
) -> Finding {
    evaluate_in(
        id,
        order,
        entries,
        person_words,
        rough,
        made,
        crate::cage::sandbox_enabled(),
    )
}

/// Evaluates offered non-open `cdsq` `entry_checks` (such as `sound.loudness` with
/// `tool = "cgsq measure"`) using the finished film's measured `SoundReport`.
pub fn evaluate_offered_entry_checks(
    entry_checks: &[EntryCheck],
    sound_report: Option<&SoundReport>,
    target_lufs: f64,
) -> Vec<MadeEntryCheck> {
    evaluate_offered_entry_checks_with_less_far(
        entry_checks,
        sound_report,
        target_lufs,
        &BTreeSet::new(),
    )
}

pub fn evaluate_offered_entry_checks_with_less_far(
    entry_checks: &[EntryCheck],
    sound_report: Option<&SoundReport>,
    target_lufs: f64,
    less_far: &BTreeSet<String>,
) -> Vec<MadeEntryCheck> {
    let mut out = Vec::new();
    for ec in entry_checks {
        if ec.category == "sound" && ec.field == "loudness" {
            let finding = if less_far.contains("sound.loudness") {
                Finding::unproven("sound.loudness is listed in active tool uses.less_far")
            } else {
                match sound_report.and_then(|r| r.loudness.integrated) {
                    Some(got) if (got - target_lufs).abs() <= 0.5 => Finding::Pass,
                    Some(got) => Finding::Faults(vec![Fault::new(
                        format!(
                            "measured {got:.2} LUFS differs from {target_lufs:.1} LUFS by > 0.5 LU"
                        ),
                        format!("adjust mix gain or target loudness near {target_lufs:.1} LUFS"),
                    )]),
                    None => Finding::unproven("no audio measured; loudness unproven"),
                }
            };
            out.push(MadeEntryCheck {
                category: ec.category.clone(),
                field: ec.field.clone(),
                finding,
                judge: Some(Judge::CODE),
            });
        }
    }
    out
}
