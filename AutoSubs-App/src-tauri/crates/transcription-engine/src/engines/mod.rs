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

/// Shared cancellation flag checked by active engine backends.
pub static SHOULD_CANCEL: AtomicBool = AtomicBool::new(false);

#[allow(clippy::too_many_arguments)]
pub async fn run_engine(
    engine_kind: ModelEngine,
    _model_path: &Path,
    _speech_segments: Vec<SpeechSegment>,
    options: &TranscribeOptions,
    _native_target: Option<&str>,
    _cfg: &EngineConfig,
    _progress: Option<&LabeledProgressFn>,
    _new_segment_callback: Option<&NewSegmentFn>,
    _abort_callback: Option<Box<dyn Fn() -> bool + Send + Sync>>,
) -> Result<(Vec<Segment>, Option<String>)> {
    Err(eyre!(
        "Engine {:?} for model '{}' is not yet enabled (TinyASR arrives in Phase 3, transcribe-cpp in Phase 4)",
        engine_kind,
        options.model
    ))
}
