//! Layer 1 E2E tests: Audio Ingestion & Media Edge Cases.
//!
//! Exercises `transcription_engine::audio`, `vad`, `utils` chunk splitting,
//! `post_process::vad_snap`, `align::normalize_samples`, and real `ffmpeg`
//! media normalization when `ffmpeg` is available on `PATH`.

use hound::{SampleFormat, WavSpec, WavWriter};
use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;
use transcription_engine::align::normalize_samples;
use transcription_engine::audio::{prepend_silence, read_wav, write_wav, SAMPLES_PER_MS};
use transcription_engine::post_process::vad_snap::{
    extract_vad_intervals, snap_timestamps_to_vad, VadSnapConfig,
};
use transcription_engine::types::{Segment, SpeechSegment, WordTimestamp};
use transcription_engine::utils::{push_segment_clamped, split_speech_segment};
use transcription_engine::vad::get_segments;

const SR: u32 = 16_000;

fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn espeak_available() -> bool {
    Command::new("espeak-ng")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Mirror of `audio_preprocess::build_args` in `src-tauri` so we exercise the
/// exact normalization flags the desktop app and CLI pass to `ffmpeg`.
fn ffmpeg_normalize_args(input: &Path, output: &Path) -> Vec<String> {
    vec![
        "-nostdin".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-vn".into(),
        "-sn".into(),
        "-dn".into(),
        "-i".into(),
        input.to_string_lossy().into_owned(),
        "-ar".into(),
        "16000".into(),
        "-ac".into(),
        "1".into(),
        "-c:a".into(),
        "pcm_s16le".into(),
        "-map_metadata".into(),
        "-1".into(),
        "-f".into(),
        "wav".into(),
        "-nostats".into(),
        "-y".into(),
        output.to_string_lossy().into_owned(),
    ]
}

fn run_ffmpeg_normalize(input: &Path, output: &Path) -> Result<(), String> {
    let out = Command::new("ffmpeg")
        .args(ffmpeg_normalize_args(input, output))
        .output()
        .map_err(|e| format!("failed to spawn ffmpeg: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "ffmpeg exited with {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

/// Generate a deterministic sine WAV with arbitrary sample rate, channels, and bit depth.
fn write_synthetic_wav(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    bits_per_sample: u16,
    sample_format: SampleFormat,
    duration_sec: f64,
    freq_hz: f64,
) {
    let spec = WavSpec {
        channels,
        sample_rate,
        bits_per_sample,
        sample_format,
    };
    let mut writer = WavWriter::create(path, spec).expect("create synthetic wav");
    let frames = (sample_rate as f64 * duration_sec).round() as usize;
    for i in 0..frames {
        let t = i as f64 / sample_rate as f64;
        let v = (2.0 * PI * freq_hz * t).sin() * 0.5;
        for ch in 0..channels {
            let phase_scale = 1.0 - (ch as f64 * 0.05).min(0.4);
            let s = v * phase_scale;
            match (sample_format, bits_per_sample) {
                (SampleFormat::Int, 16) => {
                    writer.write_sample((s * i16::MAX as f64) as i16).unwrap();
                }
                (SampleFormat::Int, 24) => {
                    let max24 = (1i32 << 23) - 1;
                    writer.write_sample((s * max24 as f64) as i32).unwrap();
                }
                (SampleFormat::Float, 32) => {
                    writer.write_sample(s as f32).unwrap();
                }
                _ => panic!("unsupported synthetic wav spec: {sample_format:?} {bits_per_sample}"),
            }
        }
    }
    writer.finalize().expect("finalize synthetic wav");
}

/// Generate a speech-like modulated tone fixture with two voiced phrases
/// separated by a 1.2s silence gap.
fn synth_speech_like_with_gap(duration_before: f64, gap: f64, duration_after: f64) -> Vec<i16> {
    let to_samples = |sec: f64| (sec * SR as f64).round() as usize;
    let n1 = to_samples(duration_before);
    let ng = to_samples(gap);
    let n2 = to_samples(duration_after);
    let mut out = Vec::with_capacity(n1 + ng + n2);

    let push_phrase = |buf: &mut Vec<i16>, n: usize, f0: f64| {
        for i in 0..n {
            let t = i as f64 / SR as f64;
            // Syllable-rate amplitude modulation (~4 Hz) over harmonic stack.
            let env = (0.55 + 0.45 * (2.0 * PI * 4.0 * t).sin()).max(0.0);
            let wave = 0.50 * (2.0 * PI * f0 * t).sin()
                + 0.30 * (2.0 * PI * f0 * 2.0 * t).sin()
                + 0.20 * (2.0 * PI * f0 * 3.0 * t).sin();
            buf.push((wave * env * 18_000.0) as i16);
        }
    };

    push_phrase(&mut out, n1, 140.0);
    out.resize(n1 + ng, 0);
    push_phrase(&mut out, n2, 185.0);
    out
}

fn rms(samples: &[i16]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum_sq / samples.len() as f64).sqrt()
}

fn make_word(text: &str, start: f64, end: f64) -> WordTimestamp {
    WordTimestamp {
        text: text.to_string(),
        start,
        end,
        probability: Some(0.95),
    }
}

#[test]
fn test_zero_byte_file_fails_cleanly() {
    let dir = TempDir::new().unwrap();
    let empty = dir.path().join("empty.wav");
    fs::write(&empty, []).unwrap();

    let err = read_wav(empty.to_str().unwrap()).expect_err("0-byte wav must fail");
    assert!(!err.to_string().is_empty());

    if ffmpeg_available() {
        let out = dir.path().join("out.wav");
        let ff_err = run_ffmpeg_normalize(&empty, &out).expect_err("ffmpeg must reject 0-byte file");
        assert!(
            ff_err.contains("Invalid data") || ff_err.contains("exited with"),
            "unexpected ffmpeg error: {ff_err}"
        );
    }
}

#[test]
fn test_truncated_and_corrupted_media_fail_cleanly() {
    let dir = TempDir::new().unwrap();

    // 1. Valid 1s WAV truncated to just 20 bytes (mid-header).
    let full = dir.path().join("full.wav");
    write_synthetic_wav(&full, SR, 1, 16, SampleFormat::Int, 1.0, 440.0);
    let full_bytes = fs::read(&full).unwrap();

    let trunc_header = dir.path().join("trunc_header.wav");
    fs::write(&trunc_header, &full_bytes[..20]).unwrap();
    assert!(read_wav(trunc_header.to_str().unwrap()).is_err());

    // 2. Valid header claiming 16,000 samples but payload truncated to 100 bytes.
    let trunc_data = dir.path().join("trunc_data.wav");
    fs::write(&trunc_data, &full_bytes[..44 + 100]).unwrap();
    assert!(read_wav(trunc_data.to_str().unwrap()).is_err());

    // 3. Corrupt header with absurdly large data size (must not OOM or panic).
    let huge_hdr = dir.path().join("huge_hdr.wav");
    let mut bad = full_bytes[..100].to_vec();
    bad[40..44].copy_from_slice(&(0x7FFF_0000u32).to_le_bytes());
    fs::write(&huge_hdr, &bad).unwrap();
    assert!(read_wav(huge_hdr.to_str().unwrap()).is_err());

    // 4. Random non-WAV garbage bytes.
    let garbage = dir.path().join("garbage.mp4");
    fs::write(&garbage, b"\x00\xDE\xAD\xBE\xEFnot-media-content-at-all").unwrap();
    assert!(read_wav(garbage.to_str().unwrap()).is_err());

    // 5. Valid 44-byte header with 0 samples: read_wav returns empty vec cleanly.
    let zero_samples = dir.path().join("zero_samples.wav");
    write_wav(zero_samples.to_str().unwrap(), &[]).unwrap();
    let parsed = read_wav(zero_samples.to_str().unwrap()).unwrap();
    assert!(parsed.is_empty());
    assert!(get_segments("", &parsed).unwrap().is_empty());

    if ffmpeg_available() {
        let out = dir.path().join("out_garbage.wav");
        assert!(run_ffmpeg_normalize(&garbage, &out).is_err());
        let out2 = dir.path().join("out_trunc_hdr.wav");
        assert!(run_ffmpeg_normalize(&trunc_header, &out2).is_err());
    }
}

#[test]
fn test_video_with_no_audio_stream() {
    if !ffmpeg_available() {
        eprintln!("SKIP test_video_with_no_audio_stream: ffmpeg not installed");
        return;
    }
    let dir = TempDir::new().unwrap();
    let video = dir.path().join("silent_video.mp4");
    let synth_out = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x64:d=1",
            "-y",
            video.to_str().unwrap(),
        ])
        .output()
        .expect("generate video without audio");
    assert!(
        synth_out.status.success(),
        "failed to synthesize video: {}",
        String::from_utf8_lossy(&synth_out.stderr)
    );

    assert!(read_wav(video.to_str().unwrap()).is_err());

    let out = dir.path().join("extracted.wav");
    let err = run_ffmpeg_normalize(&video, &out).expect_err("no-audio video must fail");
    assert!(
        err.contains("does not contain any stream") || err.contains("matches no streams"),
        "expected no-stream error, got: {err}"
    );
}

#[test]
fn test_format_validation_and_ffmpeg_normalization_matrix() {
    let dir = TempDir::new().unwrap();

    // Fixture matrix: (name, sample_rate, channels, bits, format, expected_err_substr)
    let cases = [
        ("stereo_16k_16b.wav", 16_000, 2, 16, SampleFormat::Int, "2 channels"),
        ("surround_51_48k_24b.wav", 48_000, 6, 24, SampleFormat::Int, "6 channels"),
        ("mono_48k_16b.wav", 48_000, 1, 16, SampleFormat::Int, "16KHz"),
        ("mono_16k_24b.wav", 16_000, 1, 24, SampleFormat::Int, "16 bits"),
        ("mono_16k_f32.wav", 16_000, 1, 32, SampleFormat::Float, "integer"),
    ];

    let duration_sec = 0.75;
    let has_ffmpeg = ffmpeg_available();

    for (name, sr, ch, bits, fmt, expected_err) in cases {
        let input = dir.path().join(name);
        write_synthetic_wav(&input, sr, ch, bits, fmt, duration_sec, 440.0);

        let err = read_wav(input.to_str().unwrap())
            .expect_err(&format!("read_wav must reject {name}"));
        assert!(
            err.to_string().contains(expected_err),
            "for {name}, expected error containing {expected_err:?}, got: {err}"
        );

        if has_ffmpeg {
            let normalized = dir.path().join(format!("norm_{name}"));
            run_ffmpeg_normalize(&input, &normalized)
                .unwrap_or_else(|e| panic!("ffmpeg failed to normalize {name}: {e}"));
            let samples = read_wav(normalized.to_str().unwrap())
                .unwrap_or_else(|e| panic!("read_wav failed on normalized {name}: {e}"));
            let expected_len = (SR as f64 * duration_sec).round() as usize;
            assert!(
                (samples.len() as isize - expected_len as isize).abs() <= 64,
                "for {name}, got {} samples, expected ~{expected_len}",
                samples.len()
            );
            assert!(
                rms(&samples) > 1_000.0,
                "for {name}, normalized audio unexpectedly silent (rms={})",
                rms(&samples)
            );
        }
    }
}

#[test]
fn test_pure_silence_ten_seconds() {
    let dir = TempDir::new().unwrap();
    let wav = dir.path().join("silence_10s.wav");
    let zeros = vec![0i16; (SR * 10) as usize];
    write_wav(wav.to_str().unwrap(), &zeros).unwrap();

    let read_back = read_wav(wav.to_str().unwrap()).unwrap();
    assert_eq!(read_back.len(), 160_000);
    assert!(read_back.iter().all(|&s| s == 0));

    let norm = normalize_samples(&read_back);
    assert_eq!(norm.len(), 160_000);
    assert!(norm.iter().all(|&v| v == 0.0 && v.is_finite()));

    let segs = get_segments("", &read_back).unwrap();
    assert_eq!(segs.len(), 1);
    assert!((segs[0].start - 0.0).abs() < 1e-9);
    assert!((segs[0].end - 10.0).abs() < 1e-9);
    assert_eq!(segs[0].samples.len(), 160_000);

    if ffmpeg_available() {
        let out = dir.path().join("silence_norm.wav");
        run_ffmpeg_normalize(&wav, &out).unwrap();
        let after = read_wav(out.to_str().unwrap()).unwrap();
        assert_eq!(after.len(), 160_000);
        assert_eq!(rms(&after), 0.0);
    }
}

#[test]
fn test_ultra_short_clip_200ms() {
    let dir = TempDir::new().unwrap();
    let wav = dir.path().join("short_200ms.wav");
    let samples = synth_speech_like_with_gap(0.2, 0.0, 0.0);
    assert_eq!(samples.len(), 3_200);
    write_wav(wav.to_str().unwrap(), &samples).unwrap();

    let read_back = read_wav(wav.to_str().unwrap()).unwrap();
    assert_eq!(read_back, samples);

    let norm = normalize_samples(&read_back);
    assert_eq!(norm.len(), 3_200);
    assert!(norm.iter().all(|v| v.is_finite()));

    let padded = prepend_silence(&norm, 250);
    assert_eq!(padded.len(), 3_200 + 250 * SAMPLES_PER_MS);
    assert!(padded[..250 * SAMPLES_PER_MS].iter().all(|&v| v == 0.0));

    let segs = get_segments("", &read_back).unwrap();
    assert_eq!(segs.len(), 1);
    assert!((segs[0].end - 0.2).abs() < 1e-9);

    if ffmpeg_available() {
        let src_48k = dir.path().join("short_48k_stereo.wav");
        write_synthetic_wav(&src_48k, 48_000, 2, 24, SampleFormat::Int, 0.2, 330.0);
        let out = dir.path().join("short_norm.wav");
        run_ffmpeg_normalize(&src_48k, &out).unwrap();
        let after = read_wav(out.to_str().unwrap()).unwrap();
        assert!(
            (after.len() as isize - 3_200).abs() <= 64,
            "unexpected ultra-short normalized length: {}",
            after.len()
        );
    }
}

#[test]
fn test_special_character_and_unicode_paths() {
    let dir = TempDir::new().unwrap();
    let tricky_names = [
        "my clip with spaces.wav",
        "single 'quotes' & double \"quotes\".wav",
        "hash #1 (final) & mix.wav",
        "हिंदी ऑडियो क्लिप #2 (टेस्ट).wav",
        "日本語 中文 音声テスト (1).wav",
    ];

    let has_ffmpeg = ffmpeg_available();
    for name in tricky_names {
        let sub = dir.path().join("folder #1 ( हिंदी 日本語 )");
        fs::create_dir_all(&sub).unwrap();
        let wav_path: PathBuf = sub.join(name);

        let samples = synth_speech_like_with_gap(0.3, 0.0, 0.0);
        write_wav(wav_path.to_str().unwrap(), &samples)
            .unwrap_or_else(|e| panic!("write_wav failed for {name:?}: {e}"));
        let read_back = read_wav(wav_path.to_str().unwrap())
            .unwrap_or_else(|e| panic!("read_wav failed for {name:?}: {e}"));
        assert_eq!(read_back, samples, "sample mismatch for {name:?}");

        if has_ffmpeg {
            let src = sub.join(format!("src_{name}"));
            write_synthetic_wav(&src, 48_000, 2, 24, SampleFormat::Int, 0.4, 520.0);
            let dst = sub.join(format!("out_{name}"));
            run_ffmpeg_normalize(&src, &dst)
                .unwrap_or_else(|e| panic!("ffmpeg normalize failed for {name:?}: {e}"));
            let out_samples = read_wav(dst.to_str().unwrap())
                .unwrap_or_else(|e| panic!("read_wav failed on ffmpeg output for {name:?}: {e}"));
            assert!(
                (out_samples.len() as isize - 6_400).abs() <= 64,
                "unexpected length for {name:?}: {}",
                out_samples.len()
            );
        }
    }
}

#[test]
fn test_missing_ffmpeg_binary_returns_error_without_panic() {
    let dir = TempDir::new().unwrap();
    let missing_bin = dir.path().join("no_such_ffmpeg_binary");
    let err = Command::new(&missing_bin)
        .arg("-version")
        .env("PATH", dir.path())
        .output()
        .expect_err("nonexistent ffmpeg must return Err");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);

    // Also verify invoking bare `ffmpeg` with an empty PATH fails with NotFound.
    let err2 = Command::new("ffmpeg")
        .arg("-version")
        .env("PATH", dir.path())
        .output()
        .expect_err("ffmpeg absent from PATH must return Err");
    assert_eq!(err2.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn test_spoken_or_synth_fixture_with_silence_gap() {
    let dir = TempDir::new().unwrap();

    // Always exercise deterministic speech-like synth with 1.2s silence gap.
    let synth_samples = synth_speech_like_with_gap(1.5, 1.2, 1.5);
    let synth_wav = dir.path().join("speech_like_gap.wav");
    write_wav(synth_wav.to_str().unwrap(), &synth_samples).unwrap();
    let loaded = read_wav(synth_wav.to_str().unwrap()).unwrap();
    assert_eq!(loaded.len(), (SR as f64 * 4.2).round() as usize);
    // Verify the middle 1.2s gap is truly silent.
    let gap_start = (1.5 * SR as f64).round() as usize;
    let gap_end = (2.7 * SR as f64).round() as usize;
    assert_eq!(rms(&loaded[gap_start..gap_end]), 0.0);
    assert!(rms(&loaded[..gap_start]) > 1_000.0);
    assert!(rms(&loaded[gap_end..]) > 1_000.0);

    // Optional real spoken English fixture via espeak-ng when available.
    if !espeak_available() {
        eprintln!("SKIP espeak-ng spoken fixture check: espeak-ng not installed");
        return;
    }
    let spoken_raw = dir.path().join("spoken_espeak.wav");
    let status = Command::new("espeak-ng")
        .args([
            "-w",
            spoken_raw.to_str().unwrap(),
            "Hello world. Testing audio ingestion pipeline.",
        ])
        .status()
        .expect("run espeak-ng");
    assert!(status.success(), "espeak-ng failed");

    if ffmpeg_available() {
        let spoken_norm = dir.path().join("spoken_norm.wav");
        run_ffmpeg_normalize(&spoken_raw, &spoken_norm).unwrap();
        let spoken = read_wav(spoken_norm.to_str().unwrap()).unwrap();
        assert!(spoken.len() > SR as usize, "spoken fixture too short");
        assert!(rms(&spoken) > 500.0, "spoken fixture unexpectedly quiet");
    }
}

#[test]
fn test_long_timeline_chunk_stitching_and_vad_boundaries() {
    // Build a 125s continuous speech-like signal with 1.2s silence gaps near
    // 29.0s, 58.0s, and 87.5s, and a deliberate loud stretch across 117s..125s.
    let total_sec = 125.0;
    let total_samples = (total_sec * SR as f64) as usize;
    let mut samples: Vec<i16> = (0..total_samples)
        .map(|i| {
            let t = i as f64 / SR as f64;
            ((2.0 * PI * 220.0 * t).sin() * 10_000.0) as i16
        })
        .collect();
    for gap_center in [29.4, 58.5, 87.5] {
        let g0 = ((gap_center - 0.6) * SR as f64) as usize;
        let g1 = ((gap_center + 0.6) * SR as f64) as usize;
        samples[g0..g1].fill(0);
    }

    let offset = 120.5;
    let seg = SpeechSegment {
        start: offset,
        end: offset + total_sec,
        samples,
        speaker_id: Some("SPEAKER_00".to_string()),
    };

    let chunks = split_speech_segment(&seg, 30.0);
    assert!(chunks.len() >= 4, "expected >=4 chunks, got {}", chunks.len());

    // 1. Exact sample conservation: zero dropped or duplicated samples.
    let stitched: Vec<i16> = chunks.iter().flat_map(|c| c.samples.iter().copied()).collect();
    assert_eq!(stitched.len(), seg.samples.len(), "sample count drifted across chunks");
    assert_eq!(stitched, seg.samples, "samples mutated or duplicated across chunk edges");

    // 2. Exact contiguous timestamps with zero drift.
    assert!((chunks[0].start - offset).abs() < 1e-9);
    for (i, chunk) in chunks.iter().enumerate() {
        let dur_from_samples = chunk.samples.len() as f64 / SR as f64;
        assert!(
            ((chunk.end - chunk.start) - dur_from_samples).abs() < 1e-9,
            "chunk {i} timestamp drift: span={} vs samples={dur_from_samples}",
            chunk.end - chunk.start
        );
        assert_eq!(chunk.speaker_id.as_deref(), Some("SPEAKER_00"));
        if i > 0 {
            assert_eq!(
                chunk.start, chunks[i - 1].end,
                "gap or overlap between chunk {} and {i}",
                i - 1
            );
        }
    }
    assert!((chunks.last().unwrap().end - (offset + total_sec)).abs() < 1e-9);

    // 3. Verify chunk edges stitched with `push_segment_clamped` and VAD snapping
    //    preserve every word and remain strictly non-overlapping.
    let mut transcript: Vec<Segment> = Vec::new();
    let expected_words = [
        "one", "two", "three", "four", "five", "six", "seven", "eight",
    ];
    let chunk_edges = [
        (offset + 28.0, offset + 29.8, vec![("one", 28.0, 28.7), ("two", 28.7, 29.8)]),
        (offset + 29.4, offset + 31.0, vec![("three", 29.4, 30.1), ("four", 30.1, 31.0)]),
        (offset + 57.5, offset + 59.1, vec![("five", 57.5, 58.3), ("six", 58.3, 59.1)]),
        (offset + 58.8, offset + 60.5, vec![("seven", 58.8, 59.6), ("eight", 59.6, 60.5)]),
    ];
    for (start, end, words_raw) in chunk_edges {
        let words: Vec<WordTimestamp> = words_raw
            .into_iter()
            .map(|(w, s, e)| make_word(w, offset + s, offset + e))
            .collect();
        let text = words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        push_segment_clamped(
            &mut transcript,
            Segment {
                start,
                end,
                text,
                words: Some(words),
                speaker_id: None,
            },
        );
    }

    let vad_intervals = extract_vad_intervals(
        &[
            SpeechSegment {
                start: 27.9,
                end: 31.2,
                samples: vec![],
                speaker_id: None,
            },
            SpeechSegment {
                start: 57.4,
                end: 60.7,
                samples: vec![],
                speaker_id: None,
            },
        ],
        offset,
    );
    snap_timestamps_to_vad(&mut transcript, &vad_intervals, &VadSnapConfig::default());

    // All 8 words survive in order with no duplicates and no overlaps.
    let actual_words: Vec<&str> = transcript
        .iter()
        .flat_map(|s| s.words.as_deref().unwrap_or(&[]))
        .map(|w| w.text.as_str())
        .collect();
    assert_eq!(actual_words, expected_words);

    for pair in transcript.windows(2) {
        assert!(
            pair[0].end <= pair[1].start + 1e-9,
            "overlapping segments across chunk boundary: {} > {}",
            pair[0].end,
            pair[1].start
        );
    }
    let all_word_ts: Vec<&WordTimestamp> = transcript
        .iter()
        .flat_map(|s| s.words.as_deref().unwrap_or(&[]))
        .collect();
    for pair in all_word_ts.windows(2) {
        assert!(
            pair[0].end <= pair[1].start + 1e-9,
            "overlapping words across chunk boundary: '{}' ({}) > '{}' ({})",
            pair[0].text,
            pair[0].end,
            pair[1].text,
            pair[1].start
        );
    }
    for w in &all_word_ts {
        assert!(w.end >= w.start, "inverted word timestamp for '{}'", w.text);
        assert!(w.start >= offset && w.end <= offset + total_sec);
    }
}
