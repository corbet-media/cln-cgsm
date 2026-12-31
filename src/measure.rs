//! What this kitchen holds against a finished film: how even its frames are, what counts as a
//! jump or as the wrong cadence, how its sound is decoded, and where the captions of a part go.
//! The calls of `ffmpeg` and `ffprobe` and what every maker of films measures are [`cgs::film`].

use std::path::Path;

pub use cgs::film::{
    AUDIO_FORMATS, FFMPEG_LIMIT, FILM_FORMATS, Ffmpeg, FrameProbe, Loudness, PICTURE_FORMATS,
    Picture, WAV_FORMATS, detect_flicker_in, ffmpeg_version_in, ffprobe_in, has_audio_in,
    is_riff_wav, longest_empty_in, picture_in,
};
use cgs::film::{frame_steps, lumas_in, side_to_mid, video_pts_in};
use cgs::process::TempDir;
use cgs::vtt::{self, Cue};

use crate::{Refusal, Result};

/// Checks that video packet presentation timestamps are strictly increasing and evenly spaced.
pub fn pts_monotonic_in(path: &Path, sandbox: bool) -> Result<bool> {
    let Some(pts) = video_pts_in(path, sandbox)? else {
        return Ok(false);
    };
    Ok(match pts.as_slice() {
        [] => false,
        [_] => true,
        [first, second, ..] => {
            let step = second - first;
            step > 0 && pts.windows(2).all(|w| w[1] - w[0] == step)
        }
    })
}

/// Detects an unscripted single-frame pop or jump spike against the +/-8 transition median
/// (`cdsq` `video.frame_jump`), returning the first offending frame index or `Unproven` when
/// fewer than 4 frames exist.
pub fn detect_frame_jump_in(path: &Path, cut_frames: &[u64], sandbox: bool) -> Result<FrameProbe> {
    const W: usize = 160;
    const H: usize = 90;
    let lumas = lumas_in(path, W, H, sandbox)?;
    if lumas.len() < 4 {
        return Ok(FrameProbe::Unproven(format!(
            "only {} frames; need at least 4 to compare transition median",
            lumas.len()
        )));
    }
    let diffs = frame_steps(&lumas);
    for (i, &m_i) in diffs.iter().enumerate() {
        let frame_idx = (i + 1) as u64;
        if cut_frames.contains(&frame_idx) {
            continue;
        }
        let lo = i.saturating_sub(8);
        let hi = (i + 8).min(diffs.len() - 1);
        let mut window: Vec<f64> = (lo..=hi).filter(|&j| j != i).map(|j| diffs[j]).collect();
        if window.is_empty() {
            continue;
        }
        window.sort_by(f64::total_cmp);
        let base = window[window.len() / 2];
        if m_i > 4.0 * base + 2.0 && m_i > 6.0 {
            return Ok(FrameProbe::AtFrame(frame_idx));
        }
    }
    Ok(FrameProbe::Clean)
}

/// Outcome of measuring pose-hold cadence (`ones`, `twos`, `threes`, `fours`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CadenceVerdict {
    Pass,
    Fail(String),
    Unproven(String),
}

/// Checks whether active inter-frame motion steps match `cadence_step` (`1..=4`).
pub fn check_cadence_in(path: &Path, cadence_step: u32, sandbox: bool) -> Result<CadenceVerdict> {
    let step = cadence_step.max(1) as usize;
    const W: usize = 160;
    const H: usize = 90;
    let lumas = lumas_in(path, W, H, sandbox)?;
    if lumas.len() < step.max(2) * 2 {
        return Ok(CadenceVerdict::Unproven(format!(
            "only {} frames; need at least {} to verify {step}-frame cadence",
            lumas.len(),
            step.max(2) * 2
        )));
    }
    let active: Vec<usize> = frame_steps(&lumas)
        .into_iter()
        .enumerate()
        .filter_map(|(i, mean)| (mean > 0.5).then_some(i + 1))
        .collect();
    if active.len() < 2 {
        return Ok(CadenceVerdict::Unproven(
            "fewer than 2 active motion transitions; cadence unproven".to_owned(),
        ));
    }
    let total_gaps = active.len() - 1;
    if step == 1 {
        let stepped = active.windows(2).filter(|w| (w[1] - w[0]) >= 2).count();
        if stepped * 5 > total_gaps {
            return Ok(CadenceVerdict::Fail(format!(
                "{stepped} of {total_gaps} active frame transitions held >= 2 frames; expected ones"
            )));
        }
        return Ok(CadenceVerdict::Pass);
    }
    let short_gaps = active.windows(2).filter(|w| (w[1] - w[0]) < step).count();
    if short_gaps * 5 > total_gaps {
        return Ok(CadenceVerdict::Fail(format!(
            "{short_gaps} of {total_gaps} active frame transitions moved faster than {step}-frame cadence"
        )));
    }
    let mismatch_gaps = active.windows(2).filter(|w| (w[1] - w[0]) != step).count();
    if mismatch_gaps * 5 > total_gaps {
        return Ok(CadenceVerdict::Fail(format!(
            "{mismatch_gaps} of {total_gaps} active frame transitions missed exact {step}-frame cadence"
        )));
    }
    Ok(CadenceVerdict::Pass)
}

/// Decodes the audio track of a non-WAV file (`mp4`, `mp3`, `flac`, ...) once to a temporary
/// 48 kHz stereo PCM WAV so `cstt-cut` can measure it.
fn decode_to_wav(path: &Path, formats: &str, out_wav: &Path, sandbox: bool) -> Result<()> {
    Ffmpeg::new()
        .sandbox(sandbox)
        .input(path, formats)
        .args([
            "-map",
            "0:a:0",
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
        .run_to("audio.wav", out_wav)?;
    Ok(())
}

/// Measures the side-to-mid RMS energy ratio (`S / M`) of a WAV or muxed audio stream.
pub fn stereo_side_to_mid_ratio_in(path: &Path, sandbox: bool) -> Result<Option<f64>> {
    let dir;
    let wav = if is_riff_wav(path)? {
        path.to_path_buf()
    } else {
        if !has_audio_in(path, sandbox)? {
            return Ok(None);
        }
        dir = TempDir::new("stereo")?;
        let wav = dir.path().join("audio.wav");
        decode_to_wav(path, FILM_FORMATS, &wav, sandbox)?;
        wav
    };
    let bytes = std::fs::read(&wav)
        .map_err(|e| Refusal::unavailable(format!("reading WAV {}: {e}", wav.display())))?;
    let (info, samples) = cstt_cut::wav::decode_bytes(&bytes)
        .map_err(|e| Refusal::invalid(format!("WAV {}: {e}", wav.display())))?;
    side_to_mid(&wav, info.channels, &samples)
}

pub fn loudness_in(path: &Path, sandbox: bool) -> Result<Loudness> {
    let facts = if is_riff_wav(path)? {
        cstt_cut::facts::measure_file(path)
            .map_err(|e| Refusal::invalid(format!("measuring WAV {}: {e}", path.display())))?
    } else {
        let formats = format!("{FILM_FORMATS},{AUDIO_FORMATS}");
        let dir = TempDir::new("loudness")?;
        let wav = dir.path().join("audio.wav");
        decode_to_wav(path, &formats, &wav, sandbox)?;
        cstt_cut::facts::measure_file(&wav)
            .map_err(|e| Refusal::invalid(format!("measuring audio {}: {e}", path.display())))?
    };
    Ok(Loudness {
        integrated: facts.integrated_lufs,
        true_peak: facts.true_peak_dbtp,
    })
}

/// Shifts WebVTT cues from part-local time (starting at `from_s`) to film time (`at_s`),
/// dropping cues that end before `from_s`, clipping `start` at `from_s`, and clamping to `0..film_seconds`.
pub fn shift_vtt_cues(
    text: &str,
    at_s: f64,
    from_s: f64,
    film_seconds: f64,
) -> std::result::Result<Vec<Cue>, String> {
    let offset_s = at_s - from_s;
    let mut shifted = Vec::new();
    for Cue { start, end, text } in vtt::read(text)? {
        if end <= start || end <= from_s {
            continue;
        }
        let start = (start.max(from_s) + offset_s).max(0.0);
        let end = (end + offset_s).min(film_seconds);
        if end > start + 0.001 {
            shifted.push(Cue { start, end, text });
        }
    }
    Ok(shifted)
}

/// The cues as WebVTT, in the order of their times.
pub fn format_vtt(cues: &[Cue]) -> String {
    let mut sorted = cues.to_vec();
    sorted.sort_by(|a, b| {
        a.start
            .total_cmp(&b.start)
            .then_with(|| a.end.total_cmp(&b.end))
    });
    vtt::write(&sorted, false)
}
