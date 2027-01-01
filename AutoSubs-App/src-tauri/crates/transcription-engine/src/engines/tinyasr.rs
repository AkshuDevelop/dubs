//! Pure-Rust TinyASR engine backend (38 INT4 `.tzf.gz` language packs, 75 languages).
//!
//! Models remain gzip-compressed on disk and are decompressed strictly in RAM via
//! `flate2::read::GzDecoder` on load. Supports optional `tinylid` spoken language
//! identification, native word timestamps, punctuation, capitalization, and safe
//! CPU thread capping.

use crate::types::{
    LabeledProgressFn, NewSegmentFn, ProgressType, Segment, SegmentStage, SpeechSegment,
    TranscribeOptions, WordTimestamp,
};
use eyre::{eyre, Context, Result};
use flate2::read::GzDecoder;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::Ordering;

/// Decompresses a `.gz` file entirely in memory. If the file does not end with
/// `.gz`, reads the raw bytes directly.
pub fn read_maybe_gz(path: &Path) -> Result<Vec<u8>> {
    let raw = fs::read(path).with_context(|| format!("Failed to read {}", path.display()))?;
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gz"))
    {
        decompress_gz(&raw).with_context(|| format!("Failed to decompress {}", path.display()))
    } else {
        Ok(raw)
    }
}

/// Decompresses gzip bytes entirely in RAM.
pub fn decompress_gz(compressed: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = GzDecoder::new(compressed);
    let mut out = Vec::with_capacity(compressed.len().saturating_mul(2));
    decoder
        .read_to_end(&mut out)
        .context("Invalid gzip stream")?;
    Ok(out)
}

/// Safe CPU thread count capped to available logical cores (conservative floor 1).
fn safe_thread_count() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(2)
}

/// Converts mono i16 PCM samples in `[-32768, 32767]` to f32 in `[-1.0, 1.0]`.
fn i16_to_f32(samples: &[i16]) -> Vec<f32> {
    const SCALE: f32 = 1.0 / 32768.0;
    samples.iter().map(|&s| s as f32 * SCALE).collect()
}

/// Joins `tinyasr::Word` items into readable display text respecting `join`
/// (CJK characters / Khmer syllables join without a leading space).
fn format_words_text(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        let t = w.text.trim();
        if t.is_empty() {
            continue;
        }
        if i > 0 && !w.join && !out.is_empty() {
            out.push(' ');
        }
        out.push_str(t);
    }
    out
}

/// Maps a base ISO language code to the TinyASR pack id that contains it, so
/// `tinylid` can emit a helpful hint when audio appears to be in another pack.
pub fn pack_for_language(lang: &str) -> Option<&'static str> {
    let base = lang.to_ascii_lowercase();
    let code = base.split(['-', '_']).next().unwrap_or(&base);
    match code {
        "en" | "es" | "it" | "pt" => Some("tinyasr:en-es-it-pt"),
        "hi" | "mr" | "ur" => Some("tinyasr:hi-mr-ur"),
        "ta" | "te" | "kn" | "ml" => Some("tinyasr:ta-te-kn-ml"),
        "gu" | "pa" | "si" | "or" | "as" => Some("tinyasr:gu-bn-pa-si-or-as"),
        "bn" => Some("tinyasr:bn"),
        "zh" => Some("tinyasr:zh"),
        "yue" => Some("tinyasr:yue"),
        "ja" => Some("tinyasr:ja"),
        "ko" => Some("tinyasr:ko"),
        "fr" | "de" => Some("tinyasr:fr-de"),
        "ar" => Some("tinyasr:ar"),
        "ru" | "uk" => Some("tinyasr:en-ru-uk"),
        "id" | "ms" => Some("tinyasr:id-ms"),
        "vi" => Some("tinyasr:vi"),
        "th" | "lo" => Some("tinyasr:th-lo"),
        "tr" | "az" => Some("tinyasr:tr-az"),
        "nl" | "sv" | "no" | "nb" | "nn" | "da" | "is" | "af" => Some("tinyasr:nl-sv-no-da-is-af"),
        "pl" | "cs" | "sk" => Some("tinyasr:pl-cs-sk"),
        "bg" | "sr" | "hr" | "bs" | "sl" | "mk" => Some("tinyasr:bg-sr-hr-bs-sl-mk"),
        "ro" | "sq" => Some("tinyasr:ro-sq"),
        "hu" | "fi" | "et" => Some("tinyasr:hu-fi-et"),
        "lt" | "lv" => Some("tinyasr:lt-lv"),
        "el" => Some("tinyasr:el"),
        "he" => Some("tinyasr:he"),
        "fa" => Some("tinyasr:fa"),
        "km" => Some("tinyasr:en-km"),
        "am" => Some("tinyasr:am"),
        "be" => Some("tinyasr:be"),
        "ka" | "hy" => Some("tinyasr:ka-hy"),
        "kk" | "ky" => Some("tinyasr:kk-ky"),
        "ku" => Some("tinyasr:ku"),
        "mn" => Some("tinyasr:mn"),
        "my" => Some("tinyasr:my"),
        "tg" => Some("tinyasr:tg"),
        "tk" => Some("tinyasr:tk"),
        "tt" | "ba" => Some("tinyasr:tt-ba"),
        "uz" => Some("tinyasr:uz"),
        _ => None,
    }
}

/// Core in-memory TinyASR transcription helper shared by the pipeline and unit tests.
pub fn transcribe_tinyasr_from_bytes(
    asr_bytes: &[u8],
    vad_bytes: &[u8],
    lid_bytes: Option<&[u8]>,
    samples_f32: &[f32],
    requested_lang: Option<&str>,
    offset_sec: f64,
    time_base_sec: f64,
    speaker_id: Option<&str>,
    abort_check: Option<&(dyn Fn() -> bool + Send + Sync)>,
) -> Result<(Vec<Segment>, Option<String>)> {
    let mut models = tinyasr::Models::load(tinyasr::Files {
        asr: asr_bytes,
        vad: vad_bytes,
    })
    .map_err(|e| eyre!("TinyASR model load failed: {e}"))?;

    models.set_threads(safe_thread_count());

    let available_langs = models.langs();
    if available_langs.is_empty() {
        return Err(eyre!("TinyASR model reports no supported languages"));
    }

    // Resolve language: honor explicit match, or detect with tinylid when "auto"/omitted.
    let requested = requested_lang
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"));

    let chosen_lang: String = match requested {
        Some(lang) => {
            if available_langs.iter().any(|c| {
                c.eq_ignore_ascii_case(lang)
                    || c.split(['-', '_'])
                        .next()
                        .is_some_and(|b| b.eq_ignore_ascii_case(lang))
            }) {
                lang.to_string()
            } else {
                let hint = pack_for_language(lang)
                    .map(|p| format!(" Install '{p}' to transcribe '{lang}'."))
                    .unwrap_or_default();
                return Err(eyre!(
                    "Loaded TinyASR pack supports [{}], not '{lang}'.{hint}",
                    available_langs.join(", ")
                ));
            }
        }
        None => {
            if let Some(lid_raw) = lid_bytes {
                match tinyasr::lid::Model::from_bytes(lid_raw) {
                    Ok(mut lid) => {
                        let _ = lid.set_vad(vad_bytes);
                        let probs = lid.predict(samples_f32, tinyasr::lid::Mode::Fast);
                        let top = lid.top(&probs, 3);
                        if let Some((top_lang, top_prob)) = top.first() {
                            if *top_prob >= 0.55
                                && !available_langs.iter().any(|c| {
                                    c.eq_ignore_ascii_case(top_lang)
                                        || c.split(['-', '_'])
                                            .next()
                                            .is_some_and(|b| b.eq_ignore_ascii_case(top_lang))
                                })
                            {
                                if let Some(other_pack) = pack_for_language(top_lang) {
                                    tracing::warn!(
                                        "tinylid detected '{}' ({:.0}% confidence), which is not in the active TinyASR pack [{}]. Consider installing '{}'.",
                                        top_lang,
                                        top_prob * 100.0,
                                        available_langs.join(", "),
                                        other_pack
                                    );
                                }
                            }
                        }
                        lid.detect(samples_f32, &available_langs)
                            .map(|(l, _)| l)
                            .unwrap_or_else(|| available_langs[0].to_string())
                    }
                    Err(e) => {
                        tracing::warn!("tinylid failed to load ({e}); defaulting to '{}'", available_langs[0]);
                        available_langs[0].to_string()
                    }
                }
            } else {
                available_langs[0].to_string()
            }
        }
    };

    let mut tx = tinyasr::Transcription::new(&models, &chosen_lang, tinyasr::DEFAULT_BEAM)
        .map_err(|e| eyre!("TinyASR session error: {e}"))?;

    // Feed audio in 1-second chunks so cancellation is responsive on long files.
    const CHUNK: usize = tinyasr::SAMPLE_RATE as usize;
    for chunk in samples_f32.chunks(CHUNK) {
        if crate::engines::SHOULD_CANCEL.load(Ordering::Relaxed)
            || abort_check.is_some_and(|f| f())
        {
            return Err(eyre!("Transcription cancelled"));
        }
        tx.push(chunk);
    }
    tx.finish();

    let min_time = (time_base_sec + offset_sec).max(0.0);
    let max_time = (min_time + samples_f32.len() as f64 / tinyasr::SAMPLE_RATE as f64).max(min_time);
    let mut prev_seg_end = min_time;
    let mut segments = Vec::new();
    for piece in tx {
        if crate::engines::SHOULD_CANCEL.load(Ordering::Relaxed)
            || abort_check.is_some_and(|f| f())
        {
            return Err(eyre!("Transcription cancelled"));
        }
        if piece.is_empty() {
            continue;
        }
        let text = format_words_text(&piece);
        if text.trim().is_empty() {
            continue;
        }
        let mut words: Vec<WordTimestamp> = Vec::with_capacity(piece.len());
        let mut prev_word_end = prev_seg_end;
        for w in &piece {
            let trimmed = w.text.trim();
            if trimmed.is_empty() {
                continue;
            }
            // `formatting.rs` treats a leading space as the word boundary;
            // tokens without one are merged into the previous word.
            let text = if !words.is_empty() && !w.join {
                format!(" {trimmed}")
            } else {
                trimmed.to_string()
            };
            let raw_start = time_base_sec + offset_sec + w.start as f64;
            let raw_end = time_base_sec + offset_sec + w.end as f64;
            let start = raw_start.clamp(prev_word_end, max_time);
            let end = raw_end.clamp(start, max_time);
            prev_word_end = end;
            words.push(WordTimestamp {
                text,
                start,
                end,
                probability: None,
            });
        }
        let start = words.first().map(|w| w.start).unwrap_or(prev_seg_end).clamp(prev_seg_end, max_time);
        let end = words.last().map(|w| w.end).unwrap_or(start).clamp(start, max_time);
        prev_seg_end = end;
        segments.push(Segment {
            start,
            end,
            text,
            words: Some(words),
            speaker_id: speaker_id.map(str::to_string),
        });
    }

    Ok((segments, Some(chosen_lang)))
}

/// Recursively collects files matching any of `suffixes` (case-insensitive) under `dir`.
fn collect_files_with_suffix(dir: &Path, suffixes: &[&str], out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_with_suffix(&p, suffixes, out);
        } else if p.is_file() {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if suffixes.iter().any(|s| name.ends_with(s)) {
                out.push(p);
            }
        }
    }
}

/// Resolves the requested TinyASR `.tzf.gz` / `.tzf` model file from either a
/// direct file path, a flat directory (e.g. `bundled-models/`), or a nested
/// Hugging Face snapshot directory (`snapshots/<rev>/models/<pack>.tzf.gz`).
///
/// All 38 TinyASR packs share the `TelegramMessenger/TinyASR` repo, so multiple
/// packs can live in the same snapshot folder. Matching the requested pack name
/// guarantees we never load the wrong language pack.
fn resolve_tinyasr_file(model_path: &Path, model_id: &str) -> Result<std::path::PathBuf> {
    if model_path.is_file() {
        return Ok(model_path.to_path_buf());
    }
    if !model_path.is_dir() {
        return Err(eyre!("TinyASR model path does not exist: {}", model_path.display()));
    }

    let mut found = Vec::new();
    collect_files_with_suffix(model_path, &[".tzf.gz", ".tzf"], &mut found);
    found.sort();

    if found.is_empty() {
        return Err(eyre!(
            "No .tzf.gz model file found in {}",
            model_path.display()
        ));
    }

    let pack = model_id
        .strip_prefix("tinyasr:")
        .unwrap_or(model_id)
        .trim()
        .to_ascii_lowercase();

    if !pack.is_empty() {
        let want_gz = format!("{pack}.tzf.gz");
        let want_raw = format!("{pack}.tzf");
        if let Some(exact) = found.iter().find(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            name == want_gz || name == want_raw
        }) {
            return Ok(exact.clone());
        }
        if found.len() > 1 {
            return Err(eyre!(
                "Requested TinyASR pack '{pack}.tzf.gz' not found in {} (found {} other pack(s))",
                model_path.display(),
                found.len()
            ));
        }
    }

    Ok(found.into_iter().next().unwrap())
}

/// Resolves `silero_vad.onnx.gz` and `tinylid.bin.gz` alongside `model_path`,
/// inside `root_dir`, or inside `root_dir/models/`.
fn find_companion_file(
    asr_file: &Path,
    root_dir: &Path,
    filename: &str,
) -> Option<std::path::PathBuf> {
    let uncompressed = filename.trim_end_matches(".gz");
    let mut search_dirs = Vec::new();
    if let Some(parent) = asr_file.parent() {
        search_dirs.push(parent.to_path_buf());
    }
    if root_dir.is_dir() {
        search_dirs.push(root_dir.to_path_buf());
        search_dirs.push(root_dir.join("models"));
    }
    for dir in search_dirs {
        let gz = dir.join(filename);
        if gz.is_file() {
            return Some(gz);
        }
        let raw = dir.join(uncompressed);
        if raw.is_file() {
            return Some(raw);
        }
    }
    None
}

/// Entry point called by `engines::run_engine` for `Engine::TinyAsr`.
#[allow(clippy::too_many_arguments)]
pub async fn transcribe_tinyasr(
    model_path: &Path,
    speech_segments: Vec<SpeechSegment>,
    options: &TranscribeOptions,
    progress: Option<&LabeledProgressFn>,
    new_segment_callback: Option<&NewSegmentFn>,
    abort_callback: Option<Box<dyn Fn() -> bool + Send + Sync>>,
) -> Result<(Vec<Segment>, Option<String>)> {
    if let Some(cb) = progress {
        cb(0, ProgressType::Analyze, "progressSteps.analyze.loading");
    }

    let asr_file = resolve_tinyasr_file(model_path, &options.model)?;

    let vad_file = find_companion_file(&asr_file, model_path, "silero_vad.onnx.gz")
        .ok_or_else(|| eyre!("Missing companion silero_vad.onnx.gz next to {}", asr_file.display()))?;
    let lid_file = find_companion_file(&asr_file, model_path, "tinylid.bin.gz");

    let asr_bytes = read_maybe_gz(&asr_file)?;
    let vad_bytes = read_maybe_gz(&vad_file)?;
    let lid_bytes = lid_file.as_deref().and_then(|p| read_maybe_gz(p).ok());

    if let Some(cb) = progress {
        cb(100, ProgressType::Analyze, "progressSteps.analyze.loading");
    }

    let offset_sec = options.offset.unwrap_or(0.0);
    let requested_lang = options.lang.clone();
    let total = speech_segments.len().max(1);
    let mut all_segments = Vec::new();
    let mut detected_lang: Option<String> = None;

    for (idx, seg) in speech_segments.into_iter().enumerate() {
        if let Some(ref abort) = abort_callback {
            if abort() {
                return Err(eyre!("Transcription cancelled"));
            }
        }
        let samples_f32 = i16_to_f32(&seg.samples);
        let (mut piece_segs, lang) = transcribe_tinyasr_from_bytes(
            &asr_bytes,
            &vad_bytes,
            lid_bytes.as_deref(),
            &samples_f32,
            requested_lang.as_deref().or(detected_lang.as_deref()),
            offset_sec,
            seg.start,
            seg.speaker_id.as_deref(),
            abort_callback.as_deref(),
        )?;
        if detected_lang.is_none() {
            detected_lang = lang;
        }
        for s in piece_segs.drain(..) {
            let out_idx = all_segments.len();
            if let Some(cb) = new_segment_callback {
                cb(out_idx, &s, SegmentStage::Transcribe);
            }
            all_segments.push(s);
        }
        if let Some(cb) = progress {
            let pct = (((idx + 1) as f64 / total as f64) * 100.0).round() as i32;
            cb(pct.clamp(0, 100), ProgressType::Transcribe, "progressSteps.transcribe.transcribing");
        }
    }

    Ok((all_segments, detected_lang))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_tinyasr_finds_nested_hf_snapshot_and_matches_pack() {
        let tmp = tempfile::tempdir().unwrap();
        let snap = tmp.path().join("snapshots").join("0b8ad96c");
        let models_dir = snap.join("models");
        fs::create_dir_all(&models_dir).unwrap();
        let en = models_dir.join("en-es-it-pt.tzf.gz");
        let hi = models_dir.join("hi-mr-ur.tzf.gz");
        let vad = models_dir.join("silero_vad.onnx.gz");
        let lid = models_dir.join("tinylid.bin.gz");
        fs::write(&en, b"en").unwrap();
        fs::write(&hi, b"hi").unwrap();
        fs::write(&vad, b"vad").unwrap();
        fs::write(&lid, b"lid").unwrap();

        assert_eq!(
            resolve_tinyasr_file(&snap, "tinyasr:en-es-it-pt").unwrap(),
            en
        );
        assert_eq!(
            resolve_tinyasr_file(&snap, "tinyasr:hi-mr-ur").unwrap(),
            hi
        );
        assert!(resolve_tinyasr_file(&snap, "tinyasr:ja").is_err());

        assert_eq!(
            find_companion_file(&en, &snap, "silero_vad.onnx.gz"),
            Some(vad)
        );
        assert_eq!(
            find_companion_file(&en, &snap, "tinylid.bin.gz"),
            Some(lid)
        );
    }

    #[test]
    fn resolve_tinyasr_supports_flat_bundled_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let en = tmp.path().join("en-es-it-pt.tzf.gz");
        let vad = tmp.path().join("silero_vad.onnx.gz");
        fs::write(&en, b"en").unwrap();
        fs::write(&vad, b"vad").unwrap();

        assert_eq!(
            resolve_tinyasr_file(tmp.path(), "tinyasr:en-es-it-pt").unwrap(),
            en
        );
        assert_eq!(
            find_companion_file(&en, tmp.path(), "silero_vad.onnx.gz"),
            Some(vad)
        );
    }
}
