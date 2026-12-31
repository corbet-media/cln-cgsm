//! The generator: what `cgs`'s kit asks of us. `assemble` orders any contracted parts,
//! resolves `cds` descriptions and verbatim person words, stages the scene program, draws the
//! film through `make.tool` (`cgs::tools::ToolsPort`), mixes audio via `cstt-cut`, and emits
//! poster, contact sheet, and marks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use cgs::cal::convention::agent::ApprovalId;
use cgs::descriptions::Uses;
use cgs::kit::{Check, Generator, InputBlob, Made, MadeCaption, MadeOutput, Make, PartsCall};
use cgs::noun::{
    Amount, By, Declaration, Determinism, Input, KindDecl, Mark, MarkDecl, MarkKind, MarkPosition,
    Money, Pixels, Rights, Styles,
};
use cgs::parts::{PartOrder, PartWork};
use cgs::store::Store;
use cgs::tools::ToolCatalog;
use serde_json::{Map, Value, json};

use crate::measure::{self, FILM_FORMATS, Ffmpeg};
use crate::plan::{MotionPlan, MotionToolResult, PlanMode, Problem, Quality};
use crate::process::TempDir;
use crate::program::{
    self, Brief, BriefRights, CONTRACT_PART_KINDS, Film, PartSpec, SoundEntry, default_output_role,
    ext_for_media_type, is_visual_part_kind, rough_placeholder_files,
};
use crate::style::ResolvedMotionStyle;
use crate::{Refusal, Result, checks, rules, sound};

pub const KIND: &str = "motion.film";
pub const USES_TOML: &str = include_str!("../uses.toml");
pub const MISTAKES_MD: &str = include_str!("../skill/mistakes.md");
const TOOLS_DEFAULT_TOML: &str = include_str!("../tools/default.toml");
const HYPERFRAMES_TOOL_TOML: &str = include_str!("../tools/hyperframes/tool.toml");

pub struct Motion {
    sandbox: bool,
}

impl Default for Motion {
    fn default() -> Self {
        Self::new()
    }
}

impl Motion {
    pub fn new() -> Self {
        Motion {
            sandbox: crate::cage::sandbox_enabled(),
        }
    }

    pub fn with_sandbox(mut self, sandbox: bool) -> Self {
        self.sandbox = sandbox;
        self
    }

    pub fn sandbox(&self) -> bool {
        self.sandbox
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))
}

/// Writes the sounds of an order's inputs to files. Every entry has exactly one sound among the
/// inputs of its role: a film is never silently without what was ordered.
fn input_sounds(
    film: &Film,
    inputs: &BTreeMap<String, Vec<InputBlob>>,
    dir: &Path,
) -> Result<Vec<(SoundEntry, PathBuf)>> {
    film.sound
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let given: Vec<&InputBlob> = inputs
                .get(&entry.role)
                .into_iter()
                .flatten()
                .filter(|b| b.descriptor.media_type.starts_with("audio/"))
                .collect();
            let [blob] = given.as_slice() else {
                return Err(Refusal::invalid(format!(
                    "sound {}: the order needs exactly one audio input with this role, it has {}",
                    entry.role,
                    given.len()
                )));
            };
            let path = dir.join(format!("sound{i}"));
            std::fs::write(&path, &blob.bytes)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))?;
            Ok((entry.clone(), path))
        })
        .collect()
}

struct ContractedParts {
    visual_files: BTreeMap<String, Vec<u8>>,
    audio_entries: Vec<(SoundEntry, PathBuf)>,
    captions: Vec<MadeCaption>,
    parts_design: Map<String, Value>,
    cues: Vec<Mark>,
}

fn build_part_order(
    spec: &PartSpec,
    parent_rough: bool,
    done: &BTreeMap<String, PartWork>,
) -> Result<PartOrder> {
    let mut po = PartOrder::new(&spec.role, &spec.kind);
    if let Some(style) = &spec.style {
        po = po.with_style(style);
    }
    if let Some(preset) = &spec.preset {
        po = po.with_preset(preset);
    }
    if !spec.brief.is_empty() {
        po = po.with_brief(spec.brief.clone());
    }
    if let Some(words) = &spec.words {
        po = po.with_words(words);
    }
    for (cat, expr) in &spec.entries {
        po = po.with_entry(cat, expr);
    }
    for inp in &spec.inputs {
        po = po.with_input(inp.clone());
    }
    // `graphic.markup` annotates a `picture` input in `cgsg`'s store; forward upstream
    // `graphic.*` mark dependencies automatically, and refuse cross-store visual dependencies
    // unless an explicit `picture` input was provided.
    if spec.kind == "graphic.markup"
        && !spec.inputs.iter().any(|i| i.role() == "picture")
        && let Some((dep_role, dep_pw)) = spec
            .mark_deps
            .iter()
            .filter_map(|md| md.part.as_deref())
            .find_map(|p| done.get(p).map(|pw| (p, pw)))
            .filter(|(_, pw)| is_visual_part_kind(&pw.info.kind))
    {
        if dep_pw.info.kind.starts_with("graphic.") {
            po = po.with_input(Input::Creation {
                role: "picture".to_owned(),
                creation: dep_pw.info.creation,
                version: dep_pw.info.version,
            });
        } else {
            return Err(Refusal::invalid(format!(
                "part {:?} (graphic.markup) cannot use cross-store part {:?} ({}) as picture input via markDeps without an explicit `picture` input in cgsg's store",
                spec.role, dep_role, dep_pw.info.kind
            )));
        }
    }
    for nm in &spec.needs_marks {
        po = po.with_need_mark(&nm.id, nm.kind);
    }
    for md in &spec.mark_deps {
        po = po.with_mark_dep(md.part.as_deref(), &md.mark);
    }
    if let Some(share) = &spec.share {
        po = po.with_share(share.clone());
    }
    if let Some(model) = &spec.model {
        po = po.with_model(model);
    }
    if let Some(tier) = &spec.tier {
        po = po.with_tier(tier);
    }
    if spec.rough.unwrap_or(parent_rough) {
        po = po.rough();
    }
    if spec.optional {
        po = po.optional();
    }
    Ok(po)
}

/// Validates blank part `words`, `rough` non-spending rule, parent approval and combined
/// `share` ceiling, cross-store `graphic.markup` dependencies, and topological `markDeps` waves
/// before ordering or billing any part.
fn plan_part_waves<'a>(
    specs: &'a [PartSpec],
    parent_rough: bool,
    has_approval: bool,
    cost_limit: Option<&Money>,
) -> Result<Vec<Vec<&'a PartSpec>>> {
    let mut total_share = Amount::parse("0").expect("zero");
    let mut has_model = false;
    let kind_by_role: BTreeMap<&str, &str> = specs
        .iter()
        .map(|s| (s.role.as_str(), s.kind.as_str()))
        .collect();

    for spec in specs {
        if spec.words.as_deref().is_some_and(|w| w.trim().is_empty()) {
            return Err(Refusal::invalid(format!(
                "part {:?}: `words` must not be blank",
                spec.role
            )));
        }
        let has_nonzero_share = spec.share.as_ref().is_some_and(|s| !s.amount.is_zero());
        if spec.rough.unwrap_or(parent_rough) && (has_nonzero_share || spec.model.is_some()) {
            return Err(Refusal::invalid("rough never spends money"));
        }
        if spec.model.is_some() {
            has_model = true;
        }
        if let Some(share) = &spec.share
            && !share.amount.is_zero()
        {
            if share.currency != "USD" {
                return Err(Refusal::invalid("part share must be in USD"));
            }
            total_share = total_share
                .checked_add(&share.amount)
                .ok_or_else(|| Refusal::invalid("part share total overflows"))?;
        }

        if spec.kind == "graphic.markup" && !spec.inputs.iter().any(|i| i.role() == "picture") {
            for md in &spec.mark_deps {
                if let Some(dep_role) = md.part.as_deref()
                    && let Some(&dep_kind) = kind_by_role.get(dep_role)
                    && is_visual_part_kind(dep_kind)
                    && !dep_kind.starts_with("graphic.")
                {
                    return Err(Refusal::invalid(format!(
                        "part {:?} (graphic.markup) cannot depend on cross-store part {:?} ({dep_kind}) for its picture input without an explicit `picture` input",
                        spec.role, dep_role
                    )));
                }
            }
        }
    }

    if !total_share.is_zero() || has_model {
        if !has_approval {
            return Err(Refusal::needs_approval(
                ApprovalId::mint()?,
                "no yes at the top: a part below cannot cost anything",
            ));
        }
        if let Some(limit) = cost_limit {
            if limit.currency != "USD" && !limit.amount.is_zero() {
                return Err(Refusal::invalid(format!(
                    "limits.costLimit: cai takes a price limit in USD, not {}",
                    limit.currency
                )));
            }
            if !total_share.is_zero() && limit.amount.minus(&total_share).is_none() {
                return Err(Refusal::needs_approval(
                    ApprovalId::mint()?,
                    "part shares exceed parent spending ceiling",
                ));
            }
        }
    }

    let spec_roles: BTreeSet<&str> = kind_by_role.keys().copied().collect();
    let mut planned: BTreeSet<&str> = BTreeSet::new();
    let mut remaining: Vec<&PartSpec> = specs.iter().collect();
    let mut waves = Vec::new();
    while !remaining.is_empty() {
        let mut ready = Vec::new();
        let mut later = Vec::new();
        for spec in remaining {
            let deps_met = spec.mark_deps.iter().all(|md| {
                md.part
                    .as_deref()
                    .is_none_or(|p| !spec_roles.contains(p) || planned.contains(p))
            });
            if deps_met {
                ready.push(spec);
            } else {
                later.push(spec);
            }
        }
        if ready.is_empty() {
            return Err(Refusal::invalid(
                "parts markDeps form a cycle between contracted parts",
            ));
        }
        for spec in &ready {
            planned.insert(spec.role.as_str());
        }
        waves.push(ready);
        remaining = later;
    }
    Ok(waves)
}

fn order_all_parts<'a>(
    specs: &'a [PartSpec],
    parts_call: &PartsCall<'_>,
    parent_rough: bool,
    has_approval: bool,
    cost_limit: Option<&Money>,
) -> Result<Vec<(&'a PartSpec, PartWork)>> {
    let waves = plan_part_waves(specs, parent_rough, has_approval, cost_limit)?;
    let mut done: BTreeMap<String, PartWork> = BTreeMap::new();

    for wave in waves {
        let batch: Vec<PartOrder> = wave
            .iter()
            .map(|spec| build_part_order(spec, parent_rough, &done))
            .collect::<Result<Vec<_>>>()?;
        let res = parts_call.order(&batch)?;
        for spec in wave {
            if let Some(pw) = res.works.get(&spec.role) {
                done.insert(spec.role.clone(), pw.clone());
            } else if !spec.optional {
                return Err(Refusal::unavailable(format!(
                    "contracted part {:?} did not return a work",
                    spec.role
                )));
            }
        }
    }

    let mut ordered = Vec::new();
    for spec in specs {
        if let Some(pw) = done.remove(&spec.role) {
            ordered.push((spec, pw));
        }
    }
    Ok(ordered)
}

fn collect_parts(
    brief: &Brief,
    film: &Film,
    parts_call: Option<&PartsCall<'_>>,
    parent_rough: bool,
    has_approval: bool,
    cost_limit: Option<&Money>,
    dir: &Path,
) -> Result<ContractedParts> {
    let mut out = ContractedParts {
        visual_files: BTreeMap::new(),
        audio_entries: Vec::new(),
        captions: Vec::new(),
        parts_design: Map::new(),
        cues: Vec::new(),
    };
    if brief.parts.is_empty() {
        return Ok(out);
    }
    let call = parts_call.ok_or_else(|| {
        Refusal::unavailable("order names parts, but the host gave no route list (--routes)")
    })?;
    let ordered = order_all_parts(&brief.parts, call, parent_rough, has_approval, cost_limit)?;
    let mut part_cues_by_lang: BTreeMap<String, Vec<(f64, f64, String)>> = BTreeMap::new();
    let mut seen_cue_ids: BTreeSet<String> = BTreeSet::new();
    let mut next_unique_cue_id = |base: String| -> String {
        if seen_cue_ids.insert(base.clone()) {
            return base;
        }
        let mut n = 2_usize;
        loop {
            let cand = format!("{base}#{n}");
            if seen_cue_ids.insert(cand.clone()) {
                return cand;
            }
            n += 1;
        }
    };

    for (idx, (spec, pw)) in ordered.into_iter().enumerate() {
        let chosen_role = match spec.output_role.as_deref() {
            Some(r) => r,
            None => default_output_role(&spec.kind, &pw.info.outputs).ok_or_else(|| {
                Refusal::unavailable(format!("part {:?} produced no output", spec.role))
            })?,
        };
        let output_meta = pw
            .info
            .outputs
            .iter()
            .find(|o| o.role == chosen_role)
            .ok_or_else(|| {
                Refusal::not_found(format!(
                    "part {:?} has no output role {:?}",
                    spec.role, chosen_role
                ))
            })?;
        let bytes = pw.read_output(chosen_role)?;

        let marks_json: Vec<Value> = pw
            .marks
            .iter()
            .map(|m| {
                json!({
                    "id": m.id,
                    "kind": m.kind,
                    "position": m.position,
                    "length": m.length,
                    "words": m.words,
                })
            })
            .collect();

        if is_visual_part_kind(&spec.kind) {
            for m in &pw.marks {
                if m.kind == MarkKind::Time
                    && let MarkPosition::Number(ms) = m.position
                    && ms >= 0
                    && (ms as f64 / 1000.0) < film.seconds
                {
                    let id = next_unique_cue_id(format!("cue:{}:{}", spec.role, m.id));
                    out.cues.push(Mark {
                        id,
                        kind: MarkKind::Time,
                        position: MarkPosition::Number(ms),
                        length: m.length,
                        words: m.words.clone(),
                    });
                }
            }
            let asset = spec.asset.clone().unwrap_or_else(|| {
                format!(
                    "assets/{}.{}",
                    spec.role,
                    ext_for_media_type(&output_meta.descriptor.media_type)
                )
            });
            program::check_path(&asset)?;
            if out.visual_files.contains_key(&asset) || brief.program.contains_key(&asset) {
                return Err(Refusal::conflict(format!(
                    "part {:?} asset {asset:?} collides with an existing file",
                    spec.role
                )));
            }
            out.visual_files.insert(asset.clone(), bytes);
            out.parts_design.insert(
                spec.role.clone(),
                json!({
                    "role": spec.role,
                    "kind": spec.kind,
                    "work": pw.work,
                    "version": pw.version,
                    "rough": pw.info.rough,
                    "asset": asset,
                    "mediaType": output_meta.descriptor.media_type,
                    "pixels": output_meta.pixels,
                    "marks": marks_json,
                }),
            );
        } else {
            let path = dir.join(format!("part_sound_{idx}"));
            std::fs::write(&path, &bytes)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))?;
            // Default omitted `spec.at` to single playback at t=0.0; internal Time marks describe
            // events inside the clip and must not replay the whole file multiple times.
            let at = spec.at.clone().unwrap_or_else(|| vec![0.0]);
            let from_ms = (spec.from * 1000.0).round() as i64;
            let duration_ms = (film.seconds * 1000.0).round() as i64;
            for (hit_idx, &at_s) in at.iter().enumerate() {
                let at_ms = (at_s * 1000.0).round() as i64;
                for m in &pw.marks {
                    if m.kind == MarkKind::Time
                        && let MarkPosition::Number(ms) = m.position
                    {
                        let rel_ms = ms - from_ms;
                        if rel_ms < 0 {
                            continue;
                        }
                        let film_ms = at_ms + rel_ms;
                        if film_ms >= 0 && film_ms < duration_ms {
                            let raw_id = if at.len() > 1 {
                                format!("cue:{}:{}#{}", spec.role, m.id, hit_idx + 1)
                            } else {
                                format!("cue:{}:{}", spec.role, m.id)
                            };
                            let id = next_unique_cue_id(raw_id);
                            out.cues.push(Mark {
                                id,
                                kind: MarkKind::Time,
                                position: MarkPosition::Number(film_ms),
                                length: m.length,
                                words: m.words.clone(),
                            });
                        }
                    }
                }
            }
            out.audio_entries.push((
                SoundEntry {
                    role: spec.role.clone(),
                    at: at.clone(),
                    gain: spec.gain,
                    fade_in: spec.fade_in,
                    fade_out: spec.fade_out,
                    from: spec.from,
                },
                path,
            ));
            let store = cgs::store::FsStore::new(&pw.store);
            for cap in &pw.info.captions {
                if film.captions.contains_key(&cap.language) {
                    continue;
                }
                let cap_bytes = store.read_blob(&cap.descriptor.digest, 0, None)?;
                let cap_text = String::from_utf8(cap_bytes).map_err(|e| {
                    Refusal::invalid(format!(
                        "part {:?} captions {}: invalid UTF-8: {e}",
                        spec.role, cap.language
                    ))
                })?;
                for &at_s in &at {
                    let shifted = measure::shift_vtt_cues(&cap_text, at_s, spec.from, film.seconds)
                        .map_err(|why| {
                            Refusal::invalid(format!(
                                "part {:?} captions {}: {why}",
                                spec.role, cap.language
                            ))
                        })?;
                    part_cues_by_lang
                        .entry(cap.language.clone())
                        .or_default()
                        .extend(shifted);
                }
            }
            out.parts_design.insert(
                spec.role.clone(),
                json!({
                    "role": spec.role,
                    "kind": spec.kind,
                    "work": pw.work,
                    "version": pw.version,
                    "rough": pw.info.rough,
                    "mediaType": output_meta.descriptor.media_type,
                    "durationMs": output_meta.duration_ms,
                    "marks": marks_json,
                }),
            );
        }
    }

    for (language, cues) in part_cues_by_lang {
        if !cues.is_empty() {
            out.captions.push(MadeCaption {
                language,
                bytes: measure::format_vtt(&cues).into_bytes(),
            });
        }
    }

    Ok(out)
}

/// The given frames of a film in one picture (JPEG or PNG): `columns` wide, each `width` wide or as
/// large as the film.
pub fn tile_in(
    film: &Path,
    frames: &[u64],
    columns: usize,
    width: Option<u32>,
    out: &Path,
    sandbox: bool,
) -> Result<()> {
    let wanted: Vec<String> = frames.iter().map(|n| format!("eq(n\\,{n})")).collect();
    let mut filter = format!("select='{}'", wanted.join("+"));
    if let Some(width) = width {
        filter.push_str(&format!(",scale={width}:-2"));
    }
    let columns = columns.min(frames.len()).max(1);
    filter.push_str(&format!(
        ",tile={columns}x{}",
        frames.len().div_ceil(columns).max(1)
    ));
    // A JPEG is read as BT.601 whatever the film was: convert from BT.709 explicitly, else the
    // colours shift.
    if out.extension().is_some_and(|e| e == "jpg" || e == "jpeg") {
        filter.push_str(
            ",scale=in_color_matrix=bt709:out_color_matrix=bt601:out_range=pc,format=yuvj420p",
        );
    }
    let ext = out.extension().and_then(|e| e.to_str()).unwrap_or("png");
    let out_name = format!("tile.{ext}");
    Ffmpeg::new()
        .sandbox(sandbox)
        .pre_args(["-threads", "1"])
        .input(film, FILM_FORMATS)
        .args([
            "-vf",
            &filter,
            "-frames:v",
            "1",
            "-update",
            "1",
            "-fps_mode",
            "passthrough",
            "-q:v",
            "3",
            "-fflags",
            "+bitexact",
            "-flags:v",
            "+bitexact",
        ])
        .run_to(&out_name, out)?;
    Ok(())
}

pub fn tile(
    film: &Path,
    frames: &[u64],
    columns: usize,
    width: Option<u32>,
    out: &Path,
) -> Result<()> {
    tile_in(
        film,
        frames,
        columns,
        width,
        out,
        crate::cage::sandbox_enabled(),
    )
}

/// The frame shown at a second.
fn frame_at(film: &Film, second: f64) -> u64 {
    ((second * f64::from(film.fps) + 1e-6).floor() as u64).min(film.frames().saturating_sub(1))
}

fn to_cgs_rights(r: BriefRights, third_party: Vec<cgs::noun::ThirdParty>) -> Rights {
    Rights {
        holder: r.holder,
        license: r.license,
        territories: r.territories,
        audience: r.audience,
        third_party,
    }
}

impl Generator for Motion {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: cgs::CONTRACT,
            letter: "m".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            kinds: vec![KindDecl {
                kind: KIND.to_owned(),
                brief: program::brief_schema(),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: CONTRACT_PART_KINDS
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
                marks: vec![
                    MarkDecl::new("scene", MarkKind::Time),
                    MarkDecl::new("cue", MarkKind::Time),
                ],
                rough: true,
            }],
            checks: checks::declared(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn uses(&self) -> Result<Option<Uses>> {
        Uses::from_toml(USES_TOML).map(Some)
    }

    fn tools(&self) -> Result<Option<ToolCatalog>> {
        ToolCatalog::from_texts(
            TOOLS_DEFAULT_TOML,
            &[("hyperframes", HYPERFRAMES_TOOL_TOML)],
        )
        .map(Some)
    }

    fn mistakes(&self) -> Result<Option<String>> {
        Ok(Some(MISTAKES_MD.to_owned()))
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        checks::all_in(self.sandbox)
    }

    fn build_commit(&self) -> Option<&'static str> {
        option_env!("CGS_BUILD_COMMIT")
    }

    fn assemble(&self, make: &Make<'_>) -> Result<Made> {
        let tool = make.tool.ok_or_else(|| {
            Refusal::unavailable(
                "CGSM_ENGINE / tool is not configured (motion.film requires a tool)",
            )
        })?;
        let brief = Brief::from_map(&make.order.brief)?;
        let less_far: BTreeSet<String> = tool.spec().uses.less_far.keys().cloned().collect();
        let style = ResolvedMotionStyle::resolve_for_order_with_less_far(
            make.entries,
            make.person_words,
            make.order.rough,
            make.order.language.as_deref(),
            &less_far,
            make.design.usual(),
        )?;
        let film = brief.resolve_film(&style, make.order.rough)?;

        let work = TempDir::new("work")?;
        let dir = work.path();
        // Decode program files, probe ffmpeg, validate input sounds, and check static
        // scene rules BEFORE ordering/billing any parts through `make.parts`.
        let mut files = if make.order.rough && brief.program.is_empty() {
            rough_placeholder_files(&film)
        } else {
            program::program_files(&brief)?
        };
        let facts = tool.facts();
        let ffmpeg_ver = measure::ffmpeg_version_in(self.sandbox)?;
        let mut sounds = input_sounds(&film, make.inputs, dir)?;
        let broken = rules::check(&files);

        let mut design = style.design_json();
        if let Some(obj) = design.as_object_mut() {
            obj.insert("scenes".to_owned(), json!(film.scenes));
            obj.insert("cues".to_owned(), json!(film.cues));
        }

        let mut settings = Map::new();
        settings.insert("engine".to_owned(), json!(facts));
        settings.insert("tool".to_owned(), json!(tool.to_ref()));
        if let Some(workers) = facts.extra.get("workers") {
            settings.insert("workers".to_owned(), workers.clone());
        }
        settings.insert("ffmpeg".to_owned(), json!(ffmpeg_ver));
        settings.insert("rules".to_owned(), json!(broken));
        settings.insert("page".to_owned(), json!(Vec::<Problem>::new()));
        settings.insert("rough".to_owned(), json!(make.order.rough));
        settings.insert("resolvedWidth".to_owned(), json!(film.width));
        settings.insert("resolvedHeight".to_owned(), json!(film.height));
        settings.insert("hasSound".to_owned(), json!(!sounds.is_empty()));

        let duration_ms = (film.seconds * 1000.0).round() as u64;
        let poster_ms = (film.poster * 1000.0).round() as i64;
        let mut marks = vec![
            Mark {
                id: "scene".to_owned(),
                kind: MarkKind::Time,
                position: MarkPosition::Number(0),
                length: Some(duration_ms),
                words: Some(film.title.clone()),
            },
            Mark {
                id: "cue".to_owned(),
                kind: MarkKind::Time,
                position: MarkPosition::Number(poster_ms),
                length: Some(0),
                words: Some("poster".to_owned()),
            },
        ];
        for sc in &film.scenes {
            let start_ms = (sc.start * 1000.0).round() as i64;
            let len_ms = ((sc.end - sc.start) * 1000.0).round() as u64;
            marks.push(Mark {
                id: format!("scene:{}", sc.id),
                kind: MarkKind::Time,
                position: MarkPosition::Number(start_ms),
                length: Some(len_ms),
                words: sc.words.clone(),
            });
        }
        for cue in &film.cues {
            let at_ms = (cue.at * 1000.0).round() as i64;
            let len_ms = (cue.length * 1000.0).round() as u64;
            marks.push(Mark {
                id: format!("cue:{}", cue.id),
                kind: MarkKind::Time,
                position: MarkPosition::Number(at_ms),
                length: Some(len_ms),
                words: cue.words.clone(),
            });
        }

        let captions: Vec<MadeCaption> = film
            .captions
            .iter()
            .map(|(language, text)| MadeCaption {
                language: language.clone(),
                bytes: text.clone().into_bytes(),
            })
            .collect();
        let resolved_language = make.order.language.clone().or_else(|| {
            style
                .tone
                .language_tag
                .as_ref()
                .and_then(cgs_tone::ToneSetting::as_value)
                .filter(|t| cgs::noun::is_language(t))
                .cloned()
        });

        let mut made = Made {
            outputs: Vec::new(),
            alt: film.alt.clone(),
            captions,
            language: resolved_language,
            rights: to_cgs_rights(brief.rights.clone(), film.third_party.clone()),
            people: Vec::new(),
            settings,
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields: style.used_fields,
            not_followed: style.not_followed,
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks,
        };

        if !broken.is_empty() {
            made.settings.insert("design".to_owned(), design);
            return Ok(made);
        }

        let contracted = collect_parts(
            &brief,
            &film,
            make.parts,
            make.order.rough,
            make.order.approval.is_some(),
            make.order.limits.cost_limit.as_ref(),
            dir,
        )?;
        sounds.extend(contracted.audio_entries);
        made.settings
            .insert("hasSound".to_owned(), json!(!sounds.is_empty()));
        made.marks.extend(contracted.cues);
        made.captions.extend(contracted.captions);
        for (path, bytes) in contracted.visual_files {
            files.insert(path, bytes);
        }

        if let Some(obj) = design.as_object_mut() {
            obj.insert("parts".to_owned(), Value::Object(contracted.parts_design));
        }
        made.settings.insert("design".to_owned(), design.clone());

        let quality = if make.order.rough {
            Quality::Draft
        } else {
            Quality::Delivery
        };
        let mut plan = MotionPlan {
            mode: PlanMode::Check,
            width: film.width,
            height: film.height,
            fps: film.fps,
            seconds: film.seconds,
            cadence_step: style.motion.cadence_step_frames,
            quality,
            span: None,
            at: Vec::new(),
            files: program::encode_program_files(&files),
            words: brief.words.clone(),
            design: design.clone(),
            design_js: program::design_js(&design),
        };

        let check_built = tool.build(&plan, &dir.join("check"))?;
        let check_res: MotionToolResult = check_built.parse_result()?;
        made.settings
            .insert("page".to_owned(), json!(check_res.page));
        if !check_res.page.is_empty() {
            return Ok(made);
        }

        plan.mode = PlanMode::Render;
        let render_built = tool.build(&plan, &dir.join("render"))?;
        let render_res: MotionToolResult = render_built.parse_result()?;
        let film_rel = render_res
            .film_path
            .as_deref()
            .ok_or_else(|| Refusal::unavailable("tool result missing filmPath"))?;
        let silent = dir.join("silent.mp4");
        std::fs::write(&silent, render_built.read_file(film_rel)?)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", silent.display())))?;
        let finished = dir.join("film.mp4");
        let mut sound_report = None;
        if sounds.is_empty() {
            sound::join_in(&silent, None, &finished, self.sandbox)?;
        } else {
            let wav = dir.join("mix.wav");
            sound::mix_with_defaults_in(
                &sounds,
                film.seconds,
                style.sound.default_fade_in_s,
                style.sound.default_fade_out_s,
                &wav,
                self.sandbox,
            )?;
            let target_lufs = film
                .loudness
                .or(style.sound.loudness_lufs)
                .unwrap_or_else(|| film.target_loudness());
            if let Some(report) = sound::join_styled_in(
                &silent,
                Some((&wav, target_lufs)),
                style.sound.stereo_width,
                style.sound.dynamics,
                &finished,
                self.sandbox,
            )? {
                made.settings
                    .insert("loudness".to_owned(), json!(report.loudness));
                made.settings
                    .insert("soundGainDb".to_owned(), json!(report.gain_db));
                made.settings
                    .insert("soundKeptPeak".to_owned(), json!(report.kept_peak));
                sound_report = Some(report);
            }
        }
        let target_lufs = film
            .loudness
            .or(style.sound.loudness_lufs)
            .unwrap_or_else(|| film.target_loudness());
        made.check_results = checks::evaluate_offered_entry_checks_with_less_far(
            make.entry_checks,
            sound_report.as_ref(),
            target_lufs,
            &less_far,
        );

        let picture = measure::picture_in(&finished, self.sandbox)?;
        let pixels = Pixels {
            width: picture.width,
            height: picture.height,
        };
        made.outputs.push(MadeOutput {
            role: "film".to_owned(),
            bytes: read(&finished)?,
            media_type: "video/mp4".to_owned(),
            pixels: Some(pixels),
            duration_ms: Some(picture.frames * 1000 / u64::from(film.fps)),
        });
        let last = picture.frames.saturating_sub(1);
        let poster = dir.join("poster.png");
        tile_in(
            &finished,
            &[frame_at(&film, film.poster).min(last)],
            1,
            None,
            &poster,
            self.sandbox,
        )?;
        made.outputs.push(MadeOutput {
            role: "poster".to_owned(),
            bytes: read(&poster)?,
            media_type: "image/png".to_owned(),
            pixels: Some(pixels),
            duration_ms: None,
        });
        Ok(made)
    }
}
