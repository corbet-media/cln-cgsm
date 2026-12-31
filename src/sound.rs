//! Sound mixing, loudness leveling, and joining onto video via `cstt-cut`.
//! `ffmpeg` is used only to decode non-WAV audio inputs (`mp3`, `flac`, `ogg`, `aac`, ...) to
//! WAV and to encode/mux the finished `cstt-cut` WAV track onto the silent MP4 film.

use std::path::{Path, PathBuf};

use cstt_cut::cutlist::{
    CONTRACT, CutList, FadeCurve, LoudnessTarget, Piece, RatePolicy, Time, Track, TrackKind,
    TrackRole,
};
use cstt_cut::wav::{SampleFormat, WavInfo, WavReader, decode_bytes, encode_bytes};
use serde::{Deserialize, Serialize};

use crate::cage;
use crate::measure::{self, AUDIO_FORMATS, FILM_FORMATS, Ffmpeg, Loudness, WAV_FORMATS};
use crate::process::TempDir;
use crate::program::SoundEntry;
use crate::style::{DynamicsMode, StereoWidth};
use crate::{Refusal, Result};

/// The containers a non-WAV sound may come in.
const FORMATS: [&str; 8] = [
    "wav", "mp3", "flac", "ogg", "mov", "aac", "aiff", "matroska",
];

const TIMELINE_RATE: u32 = 48_000;

/// Ceiling before AAC encoding: leaves room for AAC inter-sample overshoot so the finished file
/// stays at or below -1 dBTP.
const LIMITER_CEILING_DB: f64 = -2.0;

/// Target peak when the loudness target cannot be reached without crushing transients.
const KEEP_PEAK_DB: f64 = -1.8;

/// Transient peak-limiting budget beyond which we keep the peak and let `m.loudness` report.
const MAX_LIMIT_REDUCTION_DB: f64 = 4.0;

/// True peak ceiling enforced by `m.loudness`.
const MAX_TRUE_PEAK_DBTP: f64 = -1.0;

/// Trim ceiling passed back into `cstt-cut` if AAC overshoot pushes true peak above -1 dBTP.
const TRIM_PEAK_DBTP: f64 = -1.8;

/// What the loudness stage applied and measured on the finished AAC output.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundReport {
    /// Constant gain applied by `cstt-cut` in dB.
    pub gain_db: f64,
    /// True when the loudness target could not be reached without exceeding the dynamics limit, so
    /// the peak was kept instead.
    pub kept_peak: bool,
    /// Integrated loudness (LUFS) and true peak (dBTP) measured on the finished AAC output.
    pub loudness: Loudness,
}

fn wav_info_or_err(path: &Path, role: &str) -> Result<WavInfo> {
    let reader = WavReader::open(path).map_err(|_| {
        Refusal::invalid(format!(
            "sound {role}: not a readable sound file; provide wav, mp3, flac, ogg, m4a, aac, aiff or webm"
        ))
    })?;
    let info = reader.info().clone();
    if info.total_frames == 0 || info.sample_rate == 0 {
        return Err(Refusal::invalid(format!("sound {role}: empty WAV audio")));
    }
    Ok(info)
}

/// Returns `(wav_path, wav_info)` for an input sound: RIFF WAV files are read directly via
/// `cstt-cut`; non-WAV files are validated and decoded once to WAV with `ffmpeg`, then measured
/// from the decoded WAV frames.
fn prepare_wav_input(
    path: &Path,
    role: &str,
    tmp_dir: &Path,
    idx: usize,
    sandbox: bool,
) -> Result<(PathBuf, WavInfo)> {
    if measure::is_riff_wav(path)? {
        let info = wav_info_or_err(path, role)?;
        return Ok((path.to_path_buf(), info));
    }

    let no = |why: &str| Refusal::invalid(format!("sound {role}: {why}"));
    let report = measure::ffprobe_in(
        path,
        AUDIO_FORMATS,
        &["-show_entries", "format=format_name:stream=codec_type"],
        sandbox,
    )
    .map_err(|_| {
        no("not a readable sound file; provide wav, mp3, flac, ogg, m4a, aac, aiff or webm")
    })?;
    let format = report["format"]["format_name"].as_str().unwrap_or_default();
    if !format.split(',').any(|f| FORMATS.contains(&f)) {
        return Err(no(
            "unsupported container; provide wav, mp3, flac, ogg, m4a, aac, aiff or webm",
        ));
    }
    if !report["streams"]
        .as_array()
        .is_some_and(|s| s.iter().any(|s| s["codec_type"] == "audio"))
    {
        return Err(no(
            "no audio stream found; provide an audio file with at least one audio stream",
        ));
    }

    let decoded = tmp_dir.join(format!("decoded-{idx}.wav"));
    Ffmpeg::new()
        .sandbox(sandbox)
        .input(path, AUDIO_FORMATS)
        .args([
            "-vn",
            "-c:a",
            "pcm_s16le",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-threads",
            "1",
            "-f",
            "wav",
        ])
        .run_to("s.wav", &decoded)?;
    let info = wav_info_or_err(&decoded, role)?;
    Ok((decoded, info))
}

fn clamp_fade_frames(raw_in: f64, raw_out: f64, play_frames: u64, rate: u32) -> (u64, u64) {
    let to_frames = |sec: f64| ((sec.max(0.0) * f64::from(rate)).round() as u64).min(play_frames);
    let mut in_frames = to_frames(raw_in);
    let mut out_frames = to_frames(raw_out);
    if in_frames + out_frames > play_frames {
        if out_frames == 0 {
            in_frames = play_frames;
        } else if in_frames == 0 {
            out_frames = play_frames;
        } else {
            let sum = u128::from(in_frames) + u128::from(out_frames);
            in_frames = ((u128::from(in_frames) * u128::from(play_frames)) / sum) as u64;
            out_frames = play_frames - in_frames;
        }
    }
    (in_frames, out_frames)
}

/// The entries with their files as one sound exactly as long as the film, written as WAV via
/// `cstt-cut`.
pub fn mix_in(
    entries: &[(SoundEntry, PathBuf)],
    seconds: f64,
    out: &Path,
    sandbox: bool,
) -> Result<()> {
    mix_with_defaults_in(entries, seconds, 0.0, 0.0, out, sandbox)
}

pub fn mix(entries: &[(SoundEntry, PathBuf)], seconds: f64, out: &Path) -> Result<()> {
    mix_in(entries, seconds, out, cage::sandbox_enabled())
}

/// Mixes sound entries with `cstt-cut` using `default_fade_in` / `default_fade_out` (from `cdsz`)
/// whenever an entry leaves `fadeIn` or `fadeOut` at 0.
pub fn mix_with_defaults_in(
    entries: &[(SoundEntry, PathBuf)],
    seconds: f64,
    default_fade_in: f64,
    default_fade_out: f64,
    out: &Path,
    sandbox: bool,
) -> Result<()> {
    let total_frames = (seconds * f64::from(TIMELINE_RATE)).round().max(0.0) as u64;
    let tmp = TempDir::new("mix")?;
    let mut tracks = Vec::new();
    let mut pieces = Vec::new();
    let mut max_end_frame = 0_u64;

    for (idx, (entry, path)) in entries.iter().enumerate() {
        let (wav_path, info) = prepare_wav_input(path, &entry.role, tmp.path(), idx, sandbox)?;
        let src_rate = info.sample_rate;
        let src_total = info.total_frames;
        let src_len_s = src_total as f64 / f64::from(src_rate);
        let from_frame = (entry.from * f64::from(src_rate)).round().max(0.0) as u64;
        if from_frame >= src_total {
            return Err(Refusal::invalid(format!(
                "sound {}: file is {src_len_s:.3} s long and ends before `from` ({} s); lower `from` below {src_len_s:.3}",
                entry.role, entry.from
            )));
        }
        let avail_src = src_total - from_frame;

        let track_id = format!("t{idx}");
        tracks.push(Track {
            id: track_id.clone(),
            role: TrackRole::Other,
            kind: TrackKind::Audio,
            gain_db: None,
        });

        let raw_in = if entry.fade_in > 0.0 {
            entry.fade_in
        } else {
            default_fade_in
        };
        let raw_out = if entry.fade_out > 0.0 {
            entry.fade_out
        } else {
            default_fade_out
        };

        for (pi, &at) in entry.at.iter().enumerate() {
            let at_frame =
                ((at * f64::from(TIMELINE_RATE)).round().max(0.0) as u64).min(total_frames);
            let rem_timeline = total_frames.saturating_sub(at_frame);
            if rem_timeline == 0 {
                continue;
            }
            let max_src = if src_rate == TIMELINE_RATE {
                rem_timeline
            } else {
                ((u128::from(rem_timeline) * u128::from(src_rate)) / u128::from(TIMELINE_RATE))
                    as u64
            };
            let play_src = avail_src.min(max_src);
            if play_src == 0 {
                continue;
            }
            let to_frame = (from_frame + play_src).min(src_total);
            let play_timeline = if src_rate == TIMELINE_RATE {
                play_src
            } else {
                ((u128::from(play_src) * u128::from(TIMELINE_RATE)) / u128::from(src_rate))
                    .min(u128::from(rem_timeline)) as u64
            };
            if play_timeline == 0 {
                continue;
            }
            max_end_frame = max_end_frame.max((at_frame + play_timeline).min(total_frames));

            let (in_frames, out_frames) =
                clamp_fade_frames(raw_in, raw_out, play_timeline, TIMELINE_RATE);
            pieces.push(Piece {
                id: Some(format!("{track_id}_{pi}")),
                file: wav_path.clone(),
                track: track_id.clone(),
                from: Some(Time::samples_at(from_frame, src_rate)),
                to: Some(Time::samples_at(to_frame, src_rate)),
                at: Some(Time::samples_at(at_frame, TIMELINE_RATE)),
                gain_db: Some(entry.gain),
                fade_in: (in_frames > 0).then(|| Time::samples_at(in_frames, TIMELINE_RATE)),
                fade_out: (out_frames > 0).then(|| Time::samples_at(out_frames, TIMELINE_RATE)),
                fade_curve: Some(FadeCurve::Linear),
            });
        }
    }

    // Anchor exact film duration with trailing zero sample(s) when needed.
    if total_frames > 0 && max_end_frame < total_frames {
        let anchor_wav = tmp.path().join("tail.wav");
        let encoded = encode_bytes(TIMELINE_RATE, 2, SampleFormat::Float32, &[0.0, 0.0])
            .map_err(|e| Refusal::unavailable(format!("encode tail WAV: {e}")))?;
        std::fs::write(&anchor_wav, encoded)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", anchor_wav.display())))?;
        tracks.push(Track {
            id: "tail".to_owned(),
            role: TrackRole::Other,
            kind: TrackKind::Audio,
            gain_db: None,
        });
        pieces.push(Piece {
            id: Some("tail_0".to_owned()),
            file: anchor_wav,
            track: "tail".to_owned(),
            from: Some(Time::samples_at(0, TIMELINE_RATE)),
            to: Some(Time::samples_at(1, TIMELINE_RATE)),
            at: Some(Time::samples_at(total_frames - 1, TIMELINE_RATE)),
            gain_db: None,
            fade_in: None,
            fade_out: None,
            fade_curve: None,
        });
    }

    let list = CutList {
        contract: CONTRACT,
        sample_rate: TIMELINE_RATE,
        channels: 2,
        format: SampleFormat::Float32,
        rate_policy: RatePolicy::Convert,
        edge_fade: None,
        remove_dc: Some(false),
        tracks,
        pieces,
        ducking: Vec::new(),
        loudness: None,
    };
    cstt_cut::execute(&list, out)
        .map_err(|e| Refusal::invalid(format!("cstt-cut mix failed: {e}")))?;
    Ok(())
}

pub fn mix_with_defaults(
    entries: &[(SoundEntry, PathBuf)],
    seconds: f64,
    default_fade_in: f64,
    default_fade_out: f64,
    out: &Path,
) -> Result<()> {
    mix_with_defaults_in(
        entries,
        seconds,
        default_fade_in,
        default_fade_out,
        out,
        cage::sandbox_enabled(),
    )
}

/// Trims a WAV file cleanly using exact sample-clamped bounds against the WAV's frame count.
pub fn trim_wav(src: &Path, from_s: f64, end_s: f64, out: &Path) -> Result<()> {
    let reader = WavReader::open(src)
        .map_err(|e| Refusal::invalid(format!("WAV {}: {e}", src.display())))?;
    let info = reader.info().clone();
    drop(reader);
    if info.total_frames == 0 || info.sample_rate == 0 {
        return Err(Refusal::invalid("cannot trim empty WAV"));
    }
    let end_frame =
        ((end_s * f64::from(info.sample_rate)).round().max(0.0) as u64).min(info.total_frames);
    let from_frame = ((from_s * f64::from(info.sample_rate)).round().max(0.0) as u64)
        .min(end_frame.saturating_sub(1));
    if end_frame <= from_frame {
        return Err(Refusal::invalid(format!(
            "trim span {from_s}..{end_s} is empty after sample clamping"
        )));
    }
    let list = CutList {
        contract: CONTRACT,
        sample_rate: info.sample_rate,
        channels: info.channels,
        format: SampleFormat::Float32,
        rate_policy: RatePolicy::Convert,
        edge_fade: None,
        remove_dc: Some(false),
        tracks: vec![Track {
            id: "trim".to_owned(),
            role: TrackRole::Other,
            kind: TrackKind::Audio,
            gain_db: None,
        }],
        pieces: vec![Piece {
            id: Some("trim_0".to_owned()),
            file: src.to_path_buf(),
            track: "trim".to_owned(),
            from: Some(Time::samples_at(from_frame, info.sample_rate)),
            to: Some(Time::samples_at(end_frame, info.sample_rate)),
            at: Some(Time::samples_at(0, info.sample_rate)),
            gain_db: None,
            fade_in: None,
            fade_out: None,
            fade_curve: None,
        }],
        ducking: Vec::new(),
        loudness: None,
    };
    cstt_cut::execute(&list, out)
        .map_err(|e| Refusal::invalid(format!("cstt-cut trim failed: {e}")))?;
    Ok(())
}

fn shape_stereo_width(wav: &Path, stereo_width: StereoWidth, out_wav: &Path) -> Result<()> {
    let bytes =
        std::fs::read(wav).map_err(|e| Refusal::unavailable(format!("{}: {e}", wav.display())))?;
    let (info, mut samples) = decode_bytes(&bytes)
        .map_err(|e| Refusal::invalid(format!("WAV {}: {e}", wav.display())))?;
    if info.channels == 1 {
        std::fs::copy(wav, out_wav)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", out_wav.display())))?;
        return Ok(());
    }
    if info.channels != 2 {
        return Err(Refusal::invalid(format!(
            "unsupported channel count {} in {}",
            info.channels,
            wav.display()
        )));
    }
    match stereo_width {
        StereoWidth::Mono => {
            for frame in samples.as_chunks_mut::<2>().0 {
                let m = 0.5 * (frame[0] + frame[1]);
                frame[0] = m;
                frame[1] = m;
            }
        }
        StereoWidth::Focused => {
            for frame in samples.as_chunks_mut::<2>().0 {
                let (l, r) = (frame[0], frame[1]);
                frame[0] = 0.675 * l + 0.325 * r;
                frame[1] = 0.325 * l + 0.675 * r;
            }
        }
        StereoWidth::Wide => {}
    }
    let encoded = encode_bytes(info.sample_rate, 2, SampleFormat::Float32, &samples)
        .map_err(|e| Refusal::invalid(format!("encode stereo WAV: {e}")))?;
    std::fs::write(out_wav, encoded)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", out_wav.display())))?;
    Ok(())
}

/// Applies smooth zero-overshoot lookahead peak limiting until `cstt-cut` measures enough headroom
/// for constant-gain normalization to `target_lufs` under `ceiling_db` without peak-capping.
fn limit_transients(wav: &Path, target_lufs: f64, ceiling_db: f64, out_wav: &Path) -> Result<()> {
    let bytes =
        std::fs::read(wav).map_err(|e| Refusal::unavailable(format!("{}: {e}", wav.display())))?;
    let (info, orig_samples) = decode_bytes(&bytes)
        .map_err(|e| Refusal::invalid(format!("WAV {}: {e}", wav.display())))?;
    let ch = usize::from(info.channels);
    let frames = orig_samples.len() / ch;
    let frame_peaks: Vec<f64> = orig_samples
        .chunks_exact(ch)
        .map(|f| f.iter().fold(0.0_f64, |a, s| a.max(s.abs())))
        .collect();
    let att_frames = ((f64::from(info.sample_rate) * 0.001).round() as usize).max(1);
    let rel_coeff = 1.0 - (-1.0 / (f64::from(info.sample_rate) * 0.040).max(1.0)).exp();

    let initial = cstt_cut::facts::measure_file(wav)
        .map_err(|e| Refusal::invalid(format!("measure WAV {}: {e}", wav.display())))?;
    let (Some(in_i), Some(in_tp)) = (initial.integrated_lufs, initial.true_peak_dbtp) else {
        std::fs::copy(wav, out_wav)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", out_wav.display())))?;
        return Ok(());
    };
    let mut sample_ceil_db = ceiling_db - (target_lufs - in_i) - 0.5;
    let sample_max = frame_peaks.iter().copied().fold(0.0_f64, f64::max);
    if sample_max > 0.0 {
        let tp_overshoot = in_tp - 20.0 * sample_max.log10();
        if tp_overshoot > 0.0 {
            sample_ceil_db -= tp_overshoot.min(3.0);
        }
    }

    for pass in 0..4 {
        let ceil = 10_f64.powf(sample_ceil_db / 20.0);
        // Raw required gain per frame, then propagate downward backward by `att_frames` so the
        // gain smoothly ramps down BEFORE any peak edge arrives (zero step overshoot).
        let mut gain_curve: Vec<f64> = frame_peaks
            .iter()
            .map(|&p| if p > ceil { ceil / p } else { 1.0 })
            .collect();
        for i in (0..frames).rev() {
            let cur = gain_curve[i];
            let step = (1.0 - cur) / att_frames as f64;
            for d in 1..=att_frames {
                let Some(prev_idx) = i.checked_sub(d) else {
                    break;
                };
                let target_g = (cur + step * d as f64).min(1.0);
                if gain_curve[prev_idx] > target_g {
                    gain_curve[prev_idx] = target_g;
                } else {
                    break;
                }
            }
        }
        // Forward release smoothing after peaks pass.
        let mut g = 1.0_f64;
        let mut samples = orig_samples.clone();
        for (i, frame) in samples.chunks_exact_mut(ch).enumerate() {
            let target_g = gain_curve[i];
            if target_g < g {
                g = target_g;
            } else {
                g += rel_coeff * (target_g - g);
            }
            for s in frame {
                *s *= g;
            }
        }

        let encoded = encode_bytes(
            info.sample_rate,
            info.channels,
            SampleFormat::Float32,
            &samples,
        )
        .map_err(|e| Refusal::invalid(format!("encode limited WAV: {e}")))?;
        std::fs::write(out_wav, encoded)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", out_wav.display())))?;

        let m = cstt_cut::facts::measure_file(out_wav)
            .map_err(|e| Refusal::invalid(format!("measure limited WAV: {e}")))?;
        if let (Some(new_i), Some(new_tp)) = (m.integrated_lufs, m.true_peak_dbtp) {
            let excess = (new_tp + (target_lufs - new_i)) - ceiling_db;
            if excess <= -0.15 || pass == 3 {
                break;
            }
            sample_ceil_db -= excess + 0.5;
        } else {
            break;
        }
    }
    Ok(())
}

/// Runs `cstt-cut` single-piece loudness normalization on `src_wav` into `out_wav`.
fn level_wav_with_cstt(
    src_wav: &Path,
    target_lufs: f64,
    max_true_peak_dbtp: f64,
    out_wav: &Path,
) -> Result<(f64, bool)> {
    let reader = WavReader::open(src_wav)
        .map_err(|e| Refusal::invalid(format!("WAV {}: {e}", src_wav.display())))?;
    let info = reader.info().clone();
    drop(reader);
    if info.total_frames == 0 {
        std::fs::copy(src_wav, out_wav)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", out_wav.display())))?;
        return Ok((0.0, false));
    }
    let list = CutList {
        contract: CONTRACT,
        sample_rate: info.sample_rate,
        channels: info.channels,
        format: SampleFormat::Float32,
        rate_policy: RatePolicy::Convert,
        edge_fade: None,
        remove_dc: Some(false),
        tracks: vec![Track {
            id: "main".to_owned(),
            role: TrackRole::Other,
            kind: TrackKind::Audio,
            gain_db: None,
        }],
        pieces: vec![Piece {
            id: Some("main_0".to_owned()),
            file: src_wav.to_path_buf(),
            track: "main".to_owned(),
            from: Some(Time::samples(0)),
            to: Some(Time::samples(info.total_frames)),
            at: Some(Time::samples(0)),
            gain_db: None,
            fade_in: None,
            fade_out: None,
            fade_curve: None,
        }],
        ducking: Vec::new(),
        loudness: Some(LoudnessTarget {
            target_lufs,
            max_true_peak_dbtp,
        }),
    };
    let res = cstt_cut::execute(&list, out_wav)
        .map_err(|e| Refusal::invalid(format!("cstt-cut level failed: {e}")))?;
    Ok(res
        .loudness
        .map_or((0.0, false), |l| (l.applied_gain_db, l.peak_limited)))
}

/// Muxes `film` (video copied) with `wav` encoded to AAC 48 kHz stereo MP4 (no `-af` processing).
fn mux_wav_to_mp4(film: &Path, wav: &Path, out: &Path, sandbox: bool) -> Result<()> {
    Ffmpeg::new()
        .sandbox(sandbox)
        .input(film, FILM_FORMATS)
        .input(wav, WAV_FORMATS)
        .args([
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            // ffmpeg's own search ("twoloop") never ends for some sounds: a voice in one channel at 96 to 192 kbit/s ran for eight
            // hours (ffmpeg 9.1), and it does not hear a stop signal then. "fast" is the better one from 64 kbit/s on.
            "-aac_coder",
            "fast",
            "-b:a",
            "192k",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-flags:a",
            "+bitexact",
            "-movflags",
            "+faststart",
            "-map_metadata",
            "-1",
            "-fflags",
            "+bitexact",
            "-f",
            "mp4",
        ])
        .run_to("out.mp4", out)?;
    Ok(())
}

/// Joins `film` and optional `(wav, target_lufs)` using default stereo width and controlled dynamics.
pub fn join_in(
    film: &Path,
    sound: Option<(&Path, f64)>,
    out: &Path,
    sandbox: bool,
) -> Result<Option<SoundReport>> {
    join_styled_in(
        film,
        sound,
        StereoWidth::Wide,
        DynamicsMode::Controlled,
        out,
        sandbox,
    )
}

pub fn join(film: &Path, sound: Option<(&Path, f64)>, out: &Path) -> Result<Option<SoundReport>> {
    join_in(film, sound, out, cage::sandbox_enabled())
}

/// Joins `film` and optional `(wav, target_lufs)` honoring `cdsz` `stereo-width` and `dynamics`
/// via `cstt-cut`.
pub fn join_styled_in(
    film: &Path,
    sound: Option<(&Path, f64)>,
    stereo_width: StereoWidth,
    dynamics: DynamicsMode,
    out: &Path,
    sandbox: bool,
) -> Result<Option<SoundReport>> {
    let Some((wav, target)) = sound else {
        Ffmpeg::new()
            .sandbox(sandbox)
            .input(film, FILM_FORMATS)
            .args([
                "-map",
                "0:v:0",
                "-c:v",
                "copy",
                "-movflags",
                "+faststart",
                "-map_metadata",
                "-1",
                "-fflags",
                "+bitexact",
                "-f",
                "mp4",
            ])
            .run_to("out.mp4", out)?;
        return Ok(None);
    };

    let tmp = TempDir::new("join-sound")?;
    let width_wav = tmp.path().join("width.wav");
    shape_stereo_width(wav, stereo_width, &width_wav)?;

    let (base_ceiling, max_reduction) = match dynamics {
        DynamicsMode::Flat => (-2.5, 6.0),
        DynamicsMode::Controlled => (LIMITER_CEILING_DB, MAX_LIMIT_REDUCTION_DB),
        DynamicsMode::Wide => (-1.5, 1.5),
    };

    let input = measure::loudness_in(&width_wav, sandbox)?;
    let (Some(in_i), Some(in_tp)) = (input.integrated, input.true_peak) else {
        // Silent mix: leave level untouched so `m.silence` catches it.
        mux_wav_to_mp4(film, &width_wav, out, sandbox)?;
        let measured = measure::loudness_in(out, sandbox)?;
        return Ok(Some(SoundReport {
            gain_db: 0.0,
            kept_peak: false,
            loudness: measured,
        }));
    };

    let wanted = target - in_i;
    let over = (in_tp + wanted) - base_ceiling;
    let kept_peak = over > max_reduction;
    let mut ceiling_db = if kept_peak {
        KEEP_PEAK_DB
    } else {
        base_ceiling
    };

    let conditioned_wav = tmp.path().join("conditioned.wav");
    let src_wav = if !kept_peak && over > 0.0 {
        // Reduce fast transients up to `max_reduction` dB so constant-gain `cstt-cut` can hit target.
        limit_transients(&width_wav, target, ceiling_db, &conditioned_wav)?;
        conditioned_wav.as_path()
    } else {
        width_wav.as_path()
    };

    let norm_wav = tmp.path().join("norm.wav");
    let (mut gain_db, mut peak_limited) =
        level_wav_with_cstt(src_wav, target, ceiling_db, &norm_wav)?;
    mux_wav_to_mp4(film, &norm_wav, out, sandbox)?;
    let mut measured = measure::loudness_in(out, sandbox)?;

    // If AAC inter-sample overshoot pushed true peak above -1 dBTP, trim ceiling once and re-mux.
    if let Some(out_tp) = measured.true_peak
        && out_tp > MAX_TRUE_PEAK_DBTP
    {
        ceiling_db -= out_tp - TRIM_PEAK_DBTP;
        let trimmed_src = if !kept_peak && (in_tp + wanted) - ceiling_db <= max_reduction {
            let conditioned_trim = tmp.path().join("conditioned-trim.wav");
            limit_transients(&width_wav, target, ceiling_db, &conditioned_trim)?;
            conditioned_trim
        } else {
            src_wav.to_path_buf()
        };
        let norm_trim = tmp.path().join("norm-trim.wav");
        let (g, pl) = level_wav_with_cstt(&trimmed_src, target, ceiling_db, &norm_trim)?;
        gain_db = g;
        peak_limited = pl;
        mux_wav_to_mp4(film, &norm_trim, out, sandbox)?;
        measured = measure::loudness_in(out, sandbox)?;
    }

    Ok(Some(SoundReport {
        gain_db: (gain_db * 1000.0).round() / 1000.0,
        kept_peak: kept_peak || peak_limited,
        loudness: measured,
    }))
}

pub fn join_styled(
    film: &Path,
    sound: Option<(&Path, f64)>,
    stereo_width: StereoWidth,
    dynamics: DynamicsMode,
    out: &Path,
) -> Result<Option<SoundReport>> {
    join_styled_in(
        film,
        sound,
        stereo_width,
        dynamics,
        out,
        cage::sandbox_enabled(),
    )
}
