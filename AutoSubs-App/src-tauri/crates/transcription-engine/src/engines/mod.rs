//! Transcription engine backends.
//!
//! Legacy Whisper and ONNX ASR backends have been removed in Phase 1.
//! Phase 3 adds `tinyasr` (pure Rust, 38 packs / 75 languages) and
//! Phase 4 adds `transcribe-cpp` (14 GGUF models, Vulkan/CUDA/CPU).

use crate::engine::EngineConfig;
use crate::manifest::Engine as ModelEngine;
use crate::types::{
    LabeledProgressFn, NewSegmentFn, Segment, SpeechSegment, TranscribeOptions,
};
use eyre::{eyre, Result};
use std::path::Path;
use std::sync::atomic::AtomicBool;

pub mod onnx;
pub mod tinyasr;

/// Shared cancellation flag checked by active engine backends.
pub static SHOULD_CANCEL: AtomicBool = AtomicBool::new(false);

#[allow(clippy::too_many_arguments)]
pub async fn run_engine(
    engine_kind: ModelEngine,
    model_path: &Path,
    speech_segments: Vec<SpeechSegment>,
    options: &TranscribeOptions,
    _native_target: Option<&str>,
    _cfg: &EngineConfig,
    progress: Option<&LabeledProgressFn>,
    new_segment_callback: Option<&NewSegmentFn>,
    abort_callback: Option<Box<dyn Fn() -> bool + Send + Sync>>,
) -> Result<(Vec<Segment>, Option<String>)> {
    match engine_kind {
        ModelEngine::TinyAsr => {
            tinyasr::transcribe_tinyasr(
                model_path,
                speech_segments,
                options,
                progress,
                new_segment_callback,
                abort_callback,
            )
            .await
        }
        other => Err(eyre!(
            "Engine {:?} for model '{}' is not yet enabled (transcribe-cpp arrives in Phase 4)",
            other,
            options.model
        )),
    }
}
