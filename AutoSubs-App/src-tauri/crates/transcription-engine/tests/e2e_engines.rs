//! Layer 2 E2E tests: TinyASR real-model transcription, transcribe-cpp FFI
//! crash-proofing, 14-model capability matrix, proportional word-timing
//! fallback, and concurrent transcription run locking.

use hound::{SampleFormat, WavSpec, WavWriter};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use transcription_engine::engine::{ensure_proportional_word_timings, Engine, EngineConfig};
use transcription_engine::engines::tinyasr::{
    read_maybe_gz, transcribe_tinyasr, transcribe_tinyasr_from_bytes,
};
use transcription_engine::engines::transcribe_cpp::{
    load_model_resilient, model_capabilities, transcribe_cpp,
};
use transcription_engine::manifest::{self, Engine as ModelEngine};
use transcription_engine::types::{Segment, SpeechSegment, TranscribeOptions, WordTimestamp};

/// Serializes tests that touch the process-wide `Engine` run lock so Cargo's
/// parallel test runner cannot cause false lock contention across unrelated tests.
static TEST_RUN_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn bundled_models_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../resources/bundled-models")
}

fn bundled_tinyasr_files() -> Option<(PathBuf, PathBuf, PathBuf)> {
    let dir = bundled_models_dir();
    let asr = dir.join("en-es-it-pt.tzf.gz");
    let lid = dir.join("tinylid.bin.gz");
    let vad = dir.join("silero_vad.onnx.gz");
    if asr.is_file() && lid.is_file() && vad.is_file() {
        Some((asr, lid, vad))
    } else {
        None
    }
}

fn write_wav_i16(path: &Path, samples: &[i16], sample_rate: u32) {
    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec).expect("create wav");
    for &s in samples {
        writer.write_sample(s).expect("write sample");
    }
    writer.finalize().expect("finalize wav");
}

/// Attempts to produce a 16 kHz mono WAV containing real spoken English:
/// 1. `espeak-ng` if installed (fully deterministic, no external file needed).
/// 2. Local fixture `~/Videos/AutoSubs/autosubs-exported-audio-20261231-203611-172874.wav`
///    converted via `ffmpeg` into `out_dir` (never committed).
/// Returns `(path, is_real_speech)`. If neither source exists, synthesizes a
/// deterministic 4-second speech-cadence PCM WAV so structural assertions still run.
fn prepare_english_wav(out_dir: &Path) -> (PathBuf, bool) {
    let wav_path = out_dir.join("english_16k_mono.wav");

    if Command::new("espeak-ng")
        .args([
            "-w",
            wav_path.to_str().unwrap(),
            "Hello world, I am working on reliable subtitles for DaVinci Resolve.",
        ])
        .status()
        .is_ok_and(|s| s.success())
        && wav_path.is_file()
    {
        let converted = out_dir.join("english_espeak_16k.wav");
        let ok = Command::new("ffmpeg")
            .args([
                "-y",
                "-i",
                wav_path.to_str().unwrap(),
                "-ac",
                "1",
                "-ar",
                "16000",
                "-c:a",
                "pcm_s16le",
                converted.to_str().unwrap(),
            ])
            .output()
            .is_ok_and(|o| o.status.success());
        if ok && converted.is_file() {
            return (converted, true);
        }
    }

    if let Some(home) = dirs::home_dir() {
        let local_sample = home
            .join("Videos/AutoSubs/autosubs-exported-audio-20261231-203611-172874.wav");
        if local_sample.is_file() {
            let ok = Command::new("ffmpeg")
                .args([
                    "-y",
                    "-i",
                    local_sample.to_str().unwrap(),
                    "-t",
                    "6",
                    "-ac",
                    "1",
                    "-ar",
                    "16000",
                    "-c:a",
                    "pcm_s16le",
                    wav_path.to_str().unwrap(),
                ])
                .output()
                .is_ok_and(|o| o.status.success());
            if ok && wav_path.is_file() {
                return (wav_path, true);
            }
        }
    }

    // Fallback deterministic speech-like waveform (4 seconds @ 16 kHz).
    let sr = 16_000usize;
    let total = sr * 4;
    let samples: Vec<i16> = (0..total)
        .map(|i| {
            let t = i as f32 / sr as f32;
            let env = if (t > 0.3 && t < 1.6) || (t > 2.1 && t < 3.4) {
                0.35
            } else {
                0.0
            };
            let s = (2.0 * std::f32::consts::PI * 180.0 * t).sin() * 0.6
                + (2.0 * std::f32::consts::PI * 420.0 * t).sin() * 0.4;
            (s * env * i16::MAX as f32) as i16
        })
        .collect();
    write_wav_i16(&wav_path, &samples, sr as u32);
    (wav_path, false)
}

fn default_options(model: &str) -> TranscribeOptions {
    TranscribeOptions {
        model: model.to_string(),
        lang: Some("auto".to_string()),
        ..Default::default()
    }
}

fn gzip_bytes(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    enc.write_all(data).expect("gzip write");
    enc.finish().expect("gzip finish")
}

// ---------------------------------------------------------------------------
// 1. TinyASR E2E (real bundled model; skips gracefully if absent in CI)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn tinyasr_bundled_e2e_transcribe_timestamps_lid_and_spacing() {
    let _serial = TEST_RUN_MUTEX.lock().await;
    let Some((_asr, _lid, _vad)) = bundled_tinyasr_files() else {
        eprintln!("SKIP: bundled TinyASR model files not present");
        return;
    };

    let tmp = tempfile::tempdir().expect("tempdir");
    let (wav_path, is_real_speech) = prepare_english_wav(tmp.path());
    let samples = transcription_engine::audio::read_wav(wav_path.to_str().unwrap())
        .expect("read 16k mono wav");
    let duration_sec = samples.len() as f64 / 16_000.0;
    assert!(duration_sec > 0.5, "fixture unexpectedly short: {duration_sec}s");

    let mut opts = default_options("tinyasr:en-es-it-pt");
    opts.lang = Some("auto".to_string());
    opts.enable_vad = Some(false);
    opts.enable_forced_alignment = Some(false);

    let cfg = EngineConfig {
        cache_dir: tmp.path().join("cache"),
        asr_model_path: Some(bundled_models_dir().to_string_lossy().to_string()),
        use_gpu: Some(false),
        ..Default::default()
    };

    let mut engine = Engine::new(cfg);
    let output = engine
        .transcribe_audio(
            wav_path.to_str().unwrap(),
            opts,
            Some(2),
            None,
            None,
            None,
            None,
            None,
        )
        .await
        .expect("TinyASR E2E transcription should succeed");

    // Lock must be released immediately on completion.
    let _reacquired = Engine::try_acquire_run_lock()
        .expect("run lock must be released after transcription");
    drop(_reacquired);

    // Language auto-detection via tinylid must return a pack language.
    assert!(
        ["en", "es", "it", "pt"].contains(&output.language.as_str()),
        "unexpected tinylid language: {}",
        output.language
    );

    if is_real_speech {
        assert_eq!(output.language, "en", "real English audio should detect 'en'");
        assert!(
            !output.segments.is_empty(),
            "expected non-empty segments from real spoken English"
        );
        let full_text = output
            .segments
            .iter()
            .map(|s| s.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            full_text.split_whitespace().count() >= 5,
            "expected multi-word English transcript, got: {full_text:?}"
        );
        assert!(
            full_text.contains(' '),
            "words must be space-separated, got jammed text: {full_text:?}"
        );

        let formatted_text = output
            .formatted_segments
            .iter()
            .map(|s| s.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            formatted_text.contains(' '),
            "formatted subtitle text must preserve spaces between words, got: {formatted_text:?}"
        );
        // Ensure no obviously jammed English word token from missing leading spaces.
        for tok in formatted_text.split_whitespace() {
            assert!(
                tok.chars().count() < 28,
                "suspiciously long/jammed token in formatted text: {tok:?} (full: {formatted_text:?})"
            );
        }

        // Verify monotonic word timestamps and leading-space word boundaries.
        let mut total_words = 0usize;
        let mut prev_word_start = 0.0f64;
        for seg in &output.segments {
            assert!(
                seg.start >= 0.0 && seg.start <= seg.end && seg.end <= duration_sec + 0.5,
                "segment bounds out of range: [{}, {}] for duration {}",
                seg.start,
                seg.end,
                duration_sec
            );
            let words = seg.words.as_ref().expect("TinyASR must emit word timestamps");
            assert!(!words.is_empty(), "segment should contain words");
            for (i, w) in words.iter().enumerate() {
                if i > 0 && !matches!(w.text.trim(), "." | "," | "!" | "?" | ";" | ":") {
                    assert!(
                        w.text.starts_with(' '),
                        "word[{i}] must carry leading-space boundary for formatting.rs, got {:?}",
                        w.text
                    );
                }
                assert!(
                    w.start >= 0.0 && w.start <= w.end && w.end <= duration_sec + 0.5,
                    "word {:?} timestamp out of bounds: [{}, {}] (duration {})",
                    w.text,
                    w.start,
                    w.end,
                    duration_sec
                );
                assert!(
                    w.start + 1e-6 >= prev_word_start,
                    "non-monotonic word start: {} after {} (word {:?})",
                    w.start,
                    prev_word_start,
                    w.text
                );
                prev_word_start = w.start;
                total_words += 1;
            }
        }
        assert!(total_words >= 5, "expected >= 5 words, got {total_words}");
    }
}

#[tokio::test]
async fn tinyasr_mid_run_cancellation_exits_cleanly_without_leaking_locks() {
    let _serial = TEST_RUN_MUTEX.lock().await;
    let Some((asr_path, lid_path, vad_path)) = bundled_tinyasr_files() else {
        eprintln!("SKIP: bundled TinyASR model files not present");
        return;
    };

    let tmp = tempfile::tempdir().expect("tempdir");
    let (wav_path, _) = prepare_english_wav(tmp.path());
    let samples = transcription_engine::audio::read_wav(wav_path.to_str().unwrap())
        .expect("read wav");
    let samples_f32: Vec<f32> = samples.iter().map(|&s| s as f32 / 32768.0).collect();

    let asr_bytes = read_maybe_gz(&asr_path).expect("decompress asr");
    let vad_bytes = read_maybe_gz(&vad_path).expect("decompress vad");
    let lid_bytes = read_maybe_gz(&lid_path).expect("decompress lid");

    // Cancel after the second chunk check so cancellation happens mid-run.
    let checks = Arc::new(AtomicUsize::new(0));
    let checks_cb = checks.clone();
    let abort = move || checks_cb.fetch_add(1, Ordering::SeqCst) >= 1;

    let err = transcribe_tinyasr_from_bytes(
        &asr_bytes,
        &vad_bytes,
        Some(&lid_bytes),
        &samples_f32,
        Some("en"),
        0.0,
        0.0,
        None,
        Some(&abort),
    )
    .expect_err("mid-run cancellation must return Err");

    assert!(
        err.to_string().to_lowercase().contains("cancel"),
        "expected cancellation error, got: {err}"
    );
    assert!(
        checks.load(Ordering::SeqCst) >= 2,
        "expected abort callback to be polled mid-run"
    );

    // Ensure process-wide run lock is free and a follow-up run works cleanly.
    let _guard = Engine::try_acquire_run_lock().expect("no leaked run lock");
    drop(_guard);

    let short = &samples_f32[..samples_f32.len().min(16_000)];
    let res = transcribe_tinyasr_from_bytes(
        &asr_bytes,
        &vad_bytes,
        Some(&lid_bytes),
        short,
        Some("en"),
        0.0,
        0.0,
        None,
        None,
    );
    assert!(
        res.is_ok(),
        "subsequent TinyASR run after cancellation failed: {:?}",
        res.err()
    );
}

#[tokio::test]
async fn tinyasr_corrupt_and_truncated_models_return_err_without_panic() {
    let Some((real_asr, real_lid, real_vad)) = bundled_tinyasr_files() else {
        eprintln!("SKIP: bundled TinyASR model files not present");
        return;
    };

    let tmp = tempfile::tempdir().expect("tempdir");
    let speech = vec![SpeechSegment {
        start: 0.0,
        end: 1.0,
        samples: vec![0i16; 16_000],
        speaker_id: None,
    }];
    let opts = default_options("tinyasr:en-es-it-pt");

    // Helper to build an isolated flat dir with companion files + custom ASR payload.
    let make_dir = |name: &str, asr_bytes: &[u8]| -> PathBuf {
        let dir = tmp.path().join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("en-es-it-pt.tzf.gz"), asr_bytes).unwrap();
        fs::copy(&real_vad, dir.join("silero_vad.onnx.gz")).unwrap();
        fs::copy(&real_lid, dir.join("tinylid.bin.gz")).unwrap();
        dir
    };

    // 1. Empty .tzf.gz
    let empty_dir = make_dir("empty", &[]);
    assert!(
        transcribe_tinyasr(&empty_dir, speech.clone(), &opts, None, None, None)
            .await
            .is_err(),
        "empty .tzf.gz must fail cleanly"
    );

    // 2. Truncated real .tzf.gz (first 1024 bytes)
    let real_bytes = fs::read(&real_asr).unwrap();
    let trunc_dir = make_dir("truncated", &real_bytes[..1024.min(real_bytes.len())]);
    assert!(
        transcribe_tinyasr(&trunc_dir, speech.clone(), &opts, None, None, None)
            .await
            .is_err(),
        "truncated .tzf.gz must fail cleanly"
    );

    // 3. Random garbage bytes (invalid gzip)
    let garbage: Vec<u8> = (0..4096u32).map(|i| ((i * 73 + 19) & 0xff) as u8).collect();
    let garbage_dir = make_dir("garbage_gz", &garbage);
    assert!(
        transcribe_tinyasr(&garbage_dir, speech.clone(), &opts, None, None, None)
            .await
            .is_err(),
        "corrupt gzip .tzf.gz must fail cleanly"
    );

    // 4. Valid gzip stream wrapping random garbage (exercises tinyasr::Models::load)
    let valid_gz_garbage = gzip_bytes(&garbage);
    let inner_dir = make_dir("garbage_tzf", &valid_gz_garbage);
    assert!(
        transcribe_tinyasr(&inner_dir, speech, &opts, None, None, None)
            .await
            .is_err(),
        "valid gzip with garbage TZF payload must fail cleanly"
    );
}

// ---------------------------------------------------------------------------
// 2. transcribe-cpp FFI safety, GPU->CPU fallback & 14-model capability matrix
// ---------------------------------------------------------------------------

#[tokio::test]
async fn transcribe_cpp_ffi_handles_bad_files_and_unicode_paths_without_crashing() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let speech = vec![SpeechSegment {
        start: 0.0,
        end: 1.0,
        samples: vec![0i16; 16_000],
        speaker_id: None,
    }];
    let opts = default_options("parakeet-tdt_ctc-110m");

    // 1. Empty file
    let empty = tmp.path().join("empty.gguf");
    fs::write(&empty, b"").unwrap();
    assert!(transcribe_cpp(&empty, speech.clone(), &opts, None, Some(false), None, None, None).await.is_err());
    assert!(load_model_resilient(&empty, true).is_err());
    assert!(load_model_resilient(&empty, false).is_err());

    // 2. Random garbage bytes
    let garbage = tmp.path().join("garbage.gguf");
    let junk: Vec<u8> = (0..8192u32).map(|i| ((i.wrapping_mul(2654435761)) >> 24) as u8).collect();
    fs::write(&garbage, &junk).unwrap();
    assert!(transcribe_cpp(&garbage, speech.clone(), &opts, None, Some(false), None, None, None).await.is_err());
    assert!(load_model_resilient(&garbage, true).is_err());

    // 3. Truncated GGUF header (valid magic + version + huge counts, cut short)
    let truncated = tmp.path().join("truncated.gguf");
    let mut header = Vec::new();
    header.extend_from_slice(b"GGUF");
    header.extend_from_slice(&3u32.to_le_bytes()); // version 3
    header.extend_from_slice(&10_000u64.to_le_bytes()); // tensor_count
    header.extend_from_slice(&5_000u64.to_le_bytes()); // metadata_kv_count
    header.extend_from_slice(&[0u8; 8]); // truncated body
    fs::write(&truncated, &header).unwrap();
    assert!(transcribe_cpp(&truncated, speech.clone(), &opts, None, Some(true), None, None, None).await.is_err());
    assert!(load_model_resilient(&truncated, true).is_err());
    assert!(load_model_resilient(&truncated, false).is_err());

    // 4. Missing path
    let missing = tmp.path().join("does_not_exist.gguf");
    assert!(transcribe_cpp(&missing, speech.clone(), &opts, None, Some(true), None, None, None).await.is_err());
    assert!(load_model_resilient(&missing, true).is_err());

    // 5. Path with spaces and Unicode (CJK + Arabic + Devanagari)
    let unicode_dir = tmp.path().join("my models/日本語 نموذج हिंदी");
    fs::create_dir_all(&unicode_dir).unwrap();
    let unicode_path = unicode_dir.join("test model (v1).gguf");
    fs::write(&unicode_path, b"not a real gguf").unwrap();
    assert!(
        transcribe_cpp(&unicode_path, speech, &opts, None, Some(true), None, None, None)
            .await
            .is_err(),
        "unicode/spaces invalid GGUF path must return Err cleanly"
    );
    assert!(load_model_resilient(&unicode_path, true).is_err());
}

#[test]
fn all_14_gguf_models_have_exact_capability_flags_matching_manifest() {
    let manifest_json: serde_json::Value =
        serde_json::from_str(manifest::MANIFEST_JSON).expect("parse models.json");
    let models = manifest_json["models"]
        .as_array()
        .expect("models array");

    let gguf_entries: Vec<&serde_json::Value> = models
        .iter()
        .filter(|m| m["engine"].as_str() == Some("transcribe_cpp"))
        .collect();
    assert_eq!(gguf_entries.len(), 14, "expected exactly 14 GGUF models");

    for entry in &gguf_entries {
        let id = entry["id"].as_str().expect("id");
        assert_eq!(manifest::engine_for(id), Some(ModelEngine::TranscribeCpp));

        let info = &entry["info"];
        let ts_desc = info["timestamps"].as_str().expect("info.timestamps");
        let expected_native_ts = ts_desc.to_ascii_lowercase().contains("native");
        let expected_translation = info["hasTranslation"].as_bool().expect("info.hasTranslation");
        let expected_diarization = info["hasDiarization"].as_bool().expect("info.hasDiarization");

        let caps = model_capabilities(id);
        assert_eq!(
            caps.has_native_timestamps, expected_native_ts,
            "{id}: has_native_timestamps mismatch (manifest={ts_desc:?})"
        );
        assert_eq!(
            caps.has_translation, expected_translation,
            "{id}: has_translation mismatch"
        );
        assert_eq!(
            caps.has_diarization, expected_diarization,
            "{id}: has_diarization mismatch"
        );
    }

    // Explicitly verify all 6 non-timestamp models listed in the spec.
    for id in [
        "qwen3-asr-0.6b",
        "qwen3-asr-1.7b",
        "canary-180m-flash",
        "canary-1b-v2",
        "granite-speech-5.0-470m-turboctc",
        "canary-qwen-2.5b",
    ] {
        let caps = model_capabilities(id);
        assert!(
            !caps.has_native_timestamps,
            "{id} must NOT claim native timestamps"
        );
    }
}

#[test]
fn non_timestamp_models_never_emit_zero_zero_word_timestamps_without_aligner() {
    let mut segments = vec![
        // Typical non-timestamp GGUF output when MMS aligner is absent (`words: None`).
        Segment {
            start: 1.25,
            end: 3.75,
            text: "Hello from Qwen ASR".to_string(),
            words: None,
            speaker_id: None,
        },
        // Worst-case degenerate segment bounds (0.0 -> 0.0, empty words).
        Segment {
            start: 0.0,
            end: 0.0,
            text: "Canary fallback timing".to_string(),
            words: Some(Vec::new()),
            speaker_id: Some("SPEAKER_0".to_string()),
        },
        // Degenerate all-zero word timestamps.
        Segment {
            start: 4.0,
            end: 5.5,
            text: "Granite Turbo CTC".to_string(),
            words: Some(vec![
                WordTimestamp { text: "Granite".into(), start: 0.0, end: 0.0, probability: None },
                WordTimestamp { text: " Turbo".into(), start: 0.0, end: 0.0, probability: None },
                WordTimestamp { text: " CTC".into(), start: 0.0, end: 0.0, probability: None },
            ]),
            speaker_id: None,
        },
        // Valid native word timestamps must be preserved untouched.
        Segment {
            start: 6.0,
            end: 7.0,
            text: "Native Parakeet".to_string(),
            words: Some(vec![
                WordTimestamp { text: "Native".into(), start: 6.05, end: 6.32, probability: Some(0.95) },
                WordTimestamp { text: " Parakeet".into(), start: 6.35, end: 6.95, probability: Some(0.98) },
            ]),
            speaker_id: None,
        },
    ];

    ensure_proportional_word_timings(&mut segments);

    for seg in &segments[..3] {
        assert!(seg.end > seg.start, "segment {:?} must have positive duration", seg.text);
        let words = seg.words.as_ref().expect("words must be populated");
        assert!(!words.is_empty());
        let mut prev_end = seg.start;
        for (i, w) in words.iter().enumerate() {
            if i > 0 {
                assert!(
                    w.text.starts_with(' '),
                    "word[{i}] {:?} must have leading space",
                    w.text
                );
            }
            assert!(w.start >= prev_end - 1e-9, "non-monotonic word start");
            assert!(w.end > w.start, "word {:?} must not collapse to 0.0 -> 0.0", w.text);
            prev_end = w.end;
        }
        assert!((words.first().unwrap().start - seg.start).abs() < 1e-9);
        assert!((words.last().unwrap().end - seg.end).abs() < 1e-9);
    }

    // Valid native timestamps untouched.
    let native = segments[3].words.as_ref().unwrap();
    assert_eq!(native[0].start, 6.05);
    assert_eq!(native[0].end, 6.32);
    assert_eq!(native[0].probability, Some(0.95));
    assert_eq!(native[1].start, 6.35);
    assert_eq!(native[1].end, 6.95);
}

// ---------------------------------------------------------------------------
// 3. Concurrent transcription run lock test
// ---------------------------------------------------------------------------

#[tokio::test]
async fn concurrent_transcription_run_lock_rejects_overlapping_runs() {
    let _serial = TEST_RUN_MUTEX.lock().await;
    let tmp = tempfile::tempdir().expect("tempdir");
    let wav_path = tmp.path().join("dummy.wav");
    write_wav_i16(&wav_path, &[0i16; 16_000], 16_000);

    let guard = Engine::try_acquire_run_lock().expect("first run lock should succeed");

    // Second lock attempt must fail cleanly.
    let lock_err = Engine::try_acquire_run_lock()
        .expect_err("overlapping run lock must be rejected");
    assert!(
        lock_err.to_string().to_lowercase().contains("already in progress"),
        "unexpected lock error: {lock_err}"
    );

    // An overlapping Engine::transcribe_audio call must also be rejected immediately.
    let mut engine = Engine::new(EngineConfig {
        cache_dir: tmp.path().join("cache"),
        ..Default::default()
    });
    let run_err = engine
        .transcribe_audio(
            wav_path.to_str().unwrap(),
            default_options("tinyasr:en-es-it-pt"),
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .await
        .err()
        .expect("overlapping transcribe_audio must be rejected");
    assert!(
        run_err.to_string().to_lowercase().contains("already in progress"),
        "unexpected transcribe_audio lock error: {run_err}"
    );

    // Releasing the guard allows the next run immediately.
    drop(guard);
    let _next = Engine::try_acquire_run_lock().expect("lock must be reusable after drop");
}
