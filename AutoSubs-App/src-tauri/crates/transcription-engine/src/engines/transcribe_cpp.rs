//! Unified `transcribe.cpp` (v0.6.0) GGUF engine backend.
//!
//! Powers all 14 modern GGUF ASR models with Vulkan (AMD/Intel/NVIDIA),
//! optional CUDA, and `tinyBLAS` CPU fallback.
//!
//! - **GPU-to-CPU Resilience:** If Vulkan/CUDA model load fails (e.g. missing
//!   ICD, VRAM OOM, driver mismatch), automatically retries on CPU (`Backend::Cpu`)
//!   and logs a non-fatal warning for the UI.
//! - **Universal Timestamps:** Models with native token/word timestamps emit
//!   word-level timings directly; models without native timestamps return
//!   segment text with `words: None` so `engine.rs` automatically routes them
//!   through Silero VAD + MMS forced alignment.

use crate::types::{
    LabeledProgressFn, NewSegmentFn, ProgressType, Segment, SegmentStage, SpeechSegment,
    TranscribeOptions, WordTimestamp,
};
use eyre::{eyre, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use transcribe_cpp::{
    Backend, Diarize, Model, ModelOptions, RunOptions, Task, TimestampKind,
};

/// Capability flags for each supported `transcribe-cpp` GGUF model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TranscribeCppCaps {
    pub has_native_timestamps: bool,
    pub has_translation: bool,
    pub has_diarization: bool,
}

/// Returns capability flags for a `transcribe-cpp` model id.
pub fn model_capabilities(model_id: &str) -> TranscribeCppCaps {
    match model_id {
        "parakeet-tdt_ctc-110m"
        | "parakeet-tdt-0.6b-v2"
        | "parakeet-unified-en-0.6b"
        | "parakeet-tdt-0.6b-v3"
        | "parakeet-ultra"
        | "cohere-transcribe-2.0-nano"
        | "cohere-transcribe-2.0" => TranscribeCppCaps {
            has_native_timestamps: true,
            has_translation: false,
            has_diarization: false,
        },
        "multitalker-parakeet-streaming-0.6b-v1" => TranscribeCppCaps {
            has_native_timestamps: true,
            has_translation: false,
            has_diarization: true,
        },
        "canary-180m-flash" | "canary-1b-v2" => TranscribeCppCaps {
            has_native_timestamps: false,
            has_translation: true,
            has_diarization: false,
        },
        "qwen3-asr-0.6b"
        | "qwen3-asr-1.7b"
        | "granite-speech-5.0-470m-turboctc"
        | "canary-qwen-2.5b" => TranscribeCppCaps {
            has_native_timestamps: false,
            has_translation: false,
            has_diarization: false,
        },
        _ => TranscribeCppCaps {
            has_native_timestamps: false,
            has_translation: false,
            has_diarization: false,
        },
    }
}

/// Converts mono i16 PCM samples in `[-32768, 32767]` to f32 in `[-1.0, 1.0]`.
fn i16_to_f32(samples: &[i16]) -> Vec<f32> {
    const SCALE: f32 = 1.0 / 32768.0;
    samples.iter().map(|&s| s as f32 * SCALE).collect()
}

/// Recursively collects `.gguf` files under `dir`.
fn collect_gguf_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_gguf_files(&p, out);
        } else if p
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf"))
        {
            out.push(p);
        }
    }
}

/// Locate the `.gguf` file from either a direct file path or a model directory
/// (including nested Hugging Face snapshot subdirectories).
fn resolve_gguf_path(model_path: &Path) -> Result<PathBuf> {
    if model_path.is_file() {
        return Ok(model_path.to_path_buf());
    }
    if model_path.is_dir() {
        let mut entries = Vec::new();
        collect_gguf_files(model_path, &mut entries);
        entries.sort();
        if let Some(first) = entries.into_iter().next() {
            return Ok(first);
        }
    }
    Err(eyre!(
        "No .gguf model file found at '{}'",
        model_path.display()
    ))
}

/// Loads a GGUF model with GPU-to-CPU fallback resilience.
/// Returns `(model, fell_back_to_cpu_message)`.
pub fn load_model_resilient(
    gguf_path: &Path,
    use_gpu: bool,
) -> Result<(Model, Option<String>)> {
    if use_gpu {
        let gpu_opts = ModelOptions {
            backend: Backend::Auto,
            ..Default::default()
        };
        match Model::load_with(gguf_path, &gpu_opts) {
            Ok(model) => return Ok((model, None)),
            Err(err) => {
                let msg = format!(
                    "GPU initialization failed ({err}); falling back to CPU (tinyBLAS)"
                );
                tracing::warn!("{msg}");
                let cpu_opts = ModelOptions {
                    backend: Backend::Cpu,
                    ..Default::default()
                };
                let model = Model::load_with(gguf_path, &cpu_opts)
                    .map_err(|e| eyre!("CPU fallback also failed for {}: {e}", gguf_path.display()))?;
                return Ok((model, Some(msg)));
            }
        }
    }

    let cpu_opts = ModelOptions {
        backend: Backend::Cpu,
        ..Default::default()
    };
    let model = Model::load_with(gguf_path, &cpu_opts)
        .map_err(|e| eyre!("Failed to load {}: {e}", gguf_path.display()))?;
    Ok((model, None))
}

/// Entry point called by `engines::run_engine` for `Engine::TranscribeCpp`.
#[allow(clippy::too_many_arguments)]
pub async fn transcribe_cpp(
    model_path: &Path,
    speech_segments: Vec<SpeechSegment>,
    options: &TranscribeOptions,
    native_target: Option<&str>,
    use_gpu: Option<bool>,
    progress: Option<&LabeledProgressFn>,
    new_segment_callback: Option<&NewSegmentFn>,
    abort_callback: Option<Box<dyn Fn() -> bool + Send + Sync>>,
) -> Result<(Vec<Segment>, Option<String>)> {
    if let Some(cb) = progress {
        cb(0, ProgressType::Analyze, "progressSteps.analyze.loading");
    }

    let gguf_path = resolve_gguf_path(model_path)?;
    let caps = model_capabilities(&options.model);
    let want_gpu = use_gpu.unwrap_or(true);

    let (model, fallback_notice) = load_model_resilient(&gguf_path, want_gpu)?;
    if let Some(notice) = &fallback_notice {
        tracing::warn!("transcribe-cpp: {notice}");
        if let Some(cb) = progress {
            cb(50, ProgressType::Analyze, notice);
        }
    }
    let mut session = model
        .session()
        .map_err(|e| eyre!("Failed to open transcribe-cpp session: {e}"))?;

    if let Some(cb) = progress {
        cb(100, ProgressType::Analyze, "progressSteps.analyze.loading");
    }

    let offset_sec = options.offset.unwrap_or(0.0);
    let language_hint = options
        .lang
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("auto"))
        .map(str::to_string);

    let mut run_opts = RunOptions::default();
    run_opts.language = language_hint.clone();
    run_opts.timestamps = if caps.has_native_timestamps {
        TimestampKind::Word
    } else {
        TimestampKind::None
    };

    if caps.has_translation {
        if let Some(target) = native_target {
            run_opts.task = Task::Translate;
            run_opts.target_language = Some(target.to_string());
        }
    }

    if caps.has_diarization && options.enable_diarize.unwrap_or(false) {
        run_opts.diarize = Diarize::On;
    }

    let total = speech_segments.len().max(1);
    let mut all_segments = Vec::new();
    let mut detected_lang: Option<String> = language_hint;
    let mut prev_seg_end = offset_sec.max(0.0);

    for (idx, seg) in speech_segments.into_iter().enumerate() {
        if crate::engines::SHOULD_CANCEL.load(Ordering::Relaxed)
            || abort_callback.as_ref().is_some_and(|f| f())
        {
            return Err(eyre!("Transcription cancelled"));
        }

        let pcm = i16_to_f32(&seg.samples);
        if pcm.is_empty() {
            continue;
        }

        let transcript = session
            .run(&pcm, &run_opts)
            .map_err(|e| eyre!("transcribe-cpp inference failed: {e}"))?;

        if detected_lang.is_none() {
            if let Some(lang) = transcript.language.clone().filter(|s| !s.is_empty()) {
                detected_lang = Some(lang);
            }
        }

        let text = transcript.text.trim().to_string();
        if text.is_empty() {
            continue;
        }

        let clip_dur = pcm.len() as f64 / 16_000.0;
        let base = (seg.start + offset_sec).max(0.0).max(prev_seg_end);
        let seg_max = ((seg.end + offset_sec).max(seg.start + offset_sec + clip_dur)).max(base);
        let words = if caps.has_native_timestamps && !transcript.words.is_empty() {
            let mut mapped: Vec<WordTimestamp> = Vec::with_capacity(transcript.words.len());
            let mut prev_word_end = base;
            for w in &transcript.words {
                let trimmed = w.text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                // `formatting.rs` treats a leading space as the word boundary;
                // preserve spaces between words unless the token already had none
                // and is pure punctuation attached to the previous word.
                let is_leading_punct = trimmed.len() == 1
                    && matches!(
                        trimmed.chars().next(),
                        Some('.' | ',' | '!' | '?' | ';' | ':' | ')')
                    );
                let text = if !mapped.is_empty() && !is_leading_punct {
                    format!(" {trimmed}")
                } else {
                    trimmed.to_string()
                };
                let start = (base + (w.t0_ms.max(0) as f64 / 1000.0)).clamp(prev_word_end, seg_max);
                let end = (base + (w.t1_ms.max(0) as f64 / 1000.0)).clamp(start, seg_max);
                prev_word_end = end;
                mapped.push(WordTimestamp {
                    text,
                    start,
                    end,
                    probability: None,
                });
            }
            if mapped.is_empty() || mapped.iter().all(|w| w.end <= w.start) {
                None
            } else {
                Some(mapped)
            }
        } else {
            // Non-timestamp models leave `words: None` so `engine.rs` routes
            // them through Silero VAD + MMS Forced Alignment.
            None
        };

        let speaker_id = if caps.has_diarization {
            transcript
                .speaker_segments
                .first()
                .map(|s| format!("SPEAKER_{}", s.speaker_id))
                .or_else(|| seg.speaker_id.clone())
        } else {
            seg.speaker_id.clone()
        };

        let out_start = words
            .as_ref()
            .and_then(|ws| ws.first().map(|w| w.start))
            .unwrap_or(base)
            .clamp(prev_seg_end, seg_max);
        let out_end = words
            .as_ref()
            .and_then(|ws| ws.last().map(|w| w.end))
            .unwrap_or((seg.end + offset_sec).clamp(out_start, seg_max))
            .clamp(out_start, seg_max);
        prev_seg_end = out_end;

        let out_seg = Segment {
            start: out_start,
            end: out_end,
            text,
            words,
            speaker_id,
        };

        let out_idx = all_segments.len();
        if let Some(cb) = new_segment_callback {
            cb(out_idx, &out_seg, SegmentStage::Transcribe);
        }
        all_segments.push(out_seg);

        if let Some(cb) = progress {
            let pct = (((idx + 1) as f64 / total as f64) * 100.0).round() as i32;
            cb(
                pct.clamp(0, 100),
                ProgressType::Transcribe,
                "progressSteps.transcribe.transcribing",
            );
        }
    }

    Ok((all_segments, detected_lang))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_flags_match_model_matrix() {
        let parakeet = model_capabilities("parakeet-unified-en-0.6b");
        assert!(parakeet.has_native_timestamps);
        assert!(!parakeet.has_translation);

        let canary = model_capabilities("canary-1b-v2");
        assert!(!canary.has_native_timestamps);
        assert!(canary.has_translation);

        let multi = model_capabilities("multitalker-parakeet-streaming-0.6b-v1");
        assert!(multi.has_native_timestamps);
        assert!(multi.has_diarization);

        let qwen = model_capabilities("qwen3-asr-1.7b");
        assert!(!qwen.has_native_timestamps);
        assert!(!qwen.has_translation);
    }
}
