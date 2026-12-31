use eyre::{bail, Result};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Runtime};
use tauri_plugin_shell::ShellExt;
use tokio::process::Command as TokioCommand;

/// Extract audio peaks efficiently using ffmpeg without full decoding.
/// Uses ffmpeg to decode audio at a very low sample rate and streams raw PCM to stdout,
/// then computes peak values for waveform visualization. No temporary files needed.
/// Returns normalized peaks (0.0-1.0) for the requested number of bars.
#[tauri::command]
pub async fn extract_audio_peaks(
    app: AppHandle,
    input: String,
    count: usize,
) -> Result<Vec<f32>, String> {
    let count = count.clamp(10, 2000);
    let input_path = expand_tilde(&input);
    
    let args = build_ffmpeg_args(&input_path);
    let (success, _code, stdout, stderr) = run_ffmpeg(&app, &args).await
        .map_err(|e| format!("ffmpeg execution failed: {}", e))?;
    
    if !success {
        let stderr_str = String::from_utf8_lossy(&stderr);
        return Err(format!("ffmpeg failed: {}", stderr_str));
    }
    
    let samples = convert_pcm_to_f32(&stdout);
    if samples.is_empty() {
        return Ok(vec![0.0; count]);
    }
    
    let peaks = compute_peaks(&samples, count);
    Ok(normalize_peaks(peaks))
}

fn build_ffmpeg_args(input_path: &str) -> Vec<String> {
    vec![
        "-nostdin".to_string(),
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-i".to_string(),
        input_path.to_string(),
        "-vn".to_string(),
        "-sn".to_string(),
        "-dn".to_string(),
        "-ar".to_string(),
        "4000".to_string(),
        "-ac".to_string(),
        "1".to_string(),
        "-c:a".to_string(),
        "pcm_s16le".to_string(),
        "-f".to_string(),
        "s16le".to_string(),
        "-".to_string(),
    ]
}

fn convert_pcm_to_f32(pcm_data: &[u8]) -> Vec<f32> {
    pcm_data
        .chunks_exact(2)
        .map(|chunk| {
            let sample = i16::from_le_bytes([chunk[0], chunk[1]]);
            sample as f32 / i16::MAX as f32
        })
        .collect()
}

fn compute_peaks(samples: &[f32], count: usize) -> Vec<f32> {
    let bin_size = (samples.len() / count).max(1);
    let mut peaks = Vec::with_capacity(count);

    for i in 0..count {
        let start = i * bin_size;
        if start >= samples.len() {
            peaks.push(0.0);
            continue;
        }
        let end = ((i + 1) * bin_size).min(samples.len());
        let bin = &samples[start..end];
        if bin.is_empty() {
            peaks.push(0.0);
        } else {
            let rms = (bin.iter().map(|&v| v * v).sum::<f32>() / bin.len() as f32).sqrt();
            peaks.push(rms);
        }
    }

    peaks
}

fn normalize_peaks(mut peaks: Vec<f32>) -> Vec<f32> {
    let global_max = peaks.iter().cloned().fold(0.0_f32, f32::max);
    if global_max > 0.0 {
        for peak in peaks.iter_mut() {
            *peak /= global_max;
        }
    }
    peaks
}

/// Expand a leading `~` in a file path to the user's home directory.
/// Windows does not expand `~` natively; Rust's PathBuf does not either.
fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix('~') {
        if let Some(home) = dirs::home_dir() {
            let rest = rest.trim_start_matches('/').trim_start_matches('\\');
            return home.join(rest).to_string_lossy().into_owned();
        }
    }
    path.to_string()
}

/// Parse the source channel count out of FFmpeg's
/// "Rematrix is needed between N channels and mono ..." error.
///
/// The auto-aresample filter prints this when asked to downmix audio whose
/// `channel_layout` is unknown and whose channel count is > 2 — a typical
/// shape for multi-track DAW exports (e.g. a 60-track DaVinci Resolve
/// timeline rendered as one WAV — see issue #500). The phrasing has been
/// stable across FFmpeg 6.x / 7.x / 8.x.
fn parse_rematrix_channel_count(stderr: &str) -> Option<u32> {
    const PREFIX: &str = "Rematrix is needed between ";
    const SUFFIX: &str = " channels and mono";

    let after_prefix = stderr.find(PREFIX)?;
    let tail = &stderr[after_prefix + PREFIX.len()..];
    let digit_end = tail.find(|c: char| !c.is_ascii_digit())?;
    if digit_end == 0 {
        return None;
    }
    if !tail[digit_end..].starts_with(SUFFIX) {
        return None;
    }
    let n: u32 = tail[..digit_end].parse().ok()?;
    if n > 0 { Some(n) } else { None }
}

/// Build a pan filter that mixes all `channels` source channels equally
/// into a single mono channel. e.g. for 3 channels:
/// `pan=mono|c0=0.333333*c0+0.333333*c1+0.333333*c2`.
fn build_equal_mix_pan_filter(channels: u32) -> String {
    let weight = 1.0_f64 / channels as f64;
    let mut expr = String::with_capacity(channels as usize * 16);
    expr.push_str("pan=mono|c0=");
    for i in 0..channels {
        if i > 0 {
            expr.push('+');
        }
        expr.push_str(&format!("{:.6}*c{}", weight, i));
    }
    expr
}

pub fn build_args(
    input_lossy: &str,
    output_lossy: &str,
    downmix_filter: Option<&str>,
    additional_ffmpeg_args: Option<&Vec<String>>,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-nostdin".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-vn".into(),
        "-sn".into(),
        "-dn".into(),
        "-i".into(),
        input_lossy.into(),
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
    ];
    if let Some(filter) = downmix_filter {
        args.push("-af".into());
        args.push(filter.into());
    }
    if let Some(extra) = additional_ffmpeg_args {
        args.extend(extra.clone());
    }
    args.push("-y".into());
    args.push(output_lossy.into());
    args
}

/// Actionable error message when `ffmpeg` cannot be found on the system.
pub fn missing_ffmpeg_message() -> String {
    #[cfg(target_os = "linux")]
    {
        "ffmpeg is not installed or not found in PATH. Install it with your package manager (e.g. Arch: `sudo pacman -S ffmpeg`, Debian/Ubuntu: `sudo apt install ffmpeg`, Fedora: `sudo dnf install ffmpeg`).".to_string()
    }
    #[cfg(target_os = "macos")]
    {
        "ffmpeg is not installed or not found in PATH. Install it via Homebrew (`brew install ffmpeg`) and try again.".to_string()
    }
    #[cfg(target_os = "windows")]
    {
        "ffmpeg is not installed or not found in PATH. Reinstall the app or install ffmpeg and add it to your PATH.".to_string()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        "ffmpeg is not installed or not found in PATH. Please install ffmpeg and try again.".to_string()
    }
}

fn ffmpeg_spawn_error(err: std::io::Error) -> eyre::Report {
    if err.kind() == std::io::ErrorKind::NotFound {
        eyre::eyre!("{}", missing_ffmpeg_message())
    } else {
        eyre::eyre!("failed to run ffmpeg: {}", err)
    }
}

fn is_no_audio_stream_error(stderr: &str) -> bool {
    stderr.contains("Output file does not contain any stream")
        || stderr.contains("matches no streams")
        || stderr.contains("does not contain any stream")
}

/// Inspect a RIFF/WAVE file's `data` chunk length without loading PCM into memory.
///
/// Checking `file_len <= 44` misses empty WAV files produced by FFmpeg, which
/// include a `LIST/INFO` encoder chunk and are typically 78 bytes with 0 audio samples.
pub fn wav_data_bytes(path: &std::path::Path) -> Result<u64> {
    use std::io::{Read, Seek, SeekFrom};

    let mut file = fs::File::open(path)?;
    let file_len = file.metadata()?.len();
    if file_len < 12 {
        bail!("invalid WAV file ({} bytes): {}", file_len, path.display());
    }

    let mut header = [0u8; 12];
    file.read_exact(&mut header)?;
    if &header[0..4] != b"RIFF" || &header[8..12] != b"WAVE" {
        bail!("file is not a valid RIFF/WAVE file: {}", path.display());
    }

    let mut pos: u64 = 12;
    while pos + 8 <= file_len {
        file.seek(SeekFrom::Start(pos))?;
        let mut chunk_hdr = [0u8; 8];
        file.read_exact(&mut chunk_hdr)?;
        let chunk_id = &chunk_hdr[0..4];
        let chunk_size = u32::from_le_bytes([
            chunk_hdr[4],
            chunk_hdr[5],
            chunk_hdr[6],
            chunk_hdr[7],
        ]) as u64;
        let payload_start = pos + 8;

        if chunk_id == b"data" {
            // Streaming/unknown size sentinel: fall back to remaining bytes.
            if chunk_size == u32::MAX as u64 {
                return Ok(file_len.saturating_sub(payload_start));
            }
            return Ok(chunk_size.min(file_len.saturating_sub(payload_start)));
        }

        // RIFF chunks are padded to an even byte boundary.
        let padded = chunk_size.saturating_add(chunk_size & 1);
        pos = match payload_start.checked_add(padded) {
            Some(next) => next,
            None => break,
        };
    }

    bail!("WAV file is missing a data chunk: {}", path.display())
}

async fn run_ffmpeg_program(
    program: &str,
    args: &[String],
) -> Result<(bool, Option<i32>, Vec<u8>, Vec<u8>)> {
    let sys = TokioCommand::new(program)
        .args(args)
        .output()
        .await
        .map_err(ffmpeg_spawn_error)?;
    Ok((sys.status.success(), sys.status.code(), sys.stdout, sys.stderr))
}

pub async fn run_ffmpeg<R: Runtime>(
    app: &AppHandle<R>,
    args: &[String],
) -> Result<(bool, Option<i32>, Vec<u8>, Vec<u8>)> {
    let sidecar_command = app.shell().sidecar("ffmpeg");
    let result = match sidecar_command {
        Ok(cmd) => match cmd.args(args.to_vec()).output().await {
            Ok(o) => {
                let stderr_str = String::from_utf8_lossy(&o.stderr);
                if !o.status.success() && stderr_str.contains("shim file") {
                    tracing::warn!("ffmpeg sidecar shim error, falling back to system ffmpeg");
                    run_ffmpeg_program("ffmpeg", args).await?
                } else {
                    (o.status.success(), o.status.code(), o.stdout, o.stderr)
                }
            }
            Err(_) => {
                tracing::warn!("ffmpeg sidecar unavailable, falling back to system ffmpeg");
                run_ffmpeg_program("ffmpeg", args).await?
            }
        },
        Err(e) => {
            tracing::warn!("ffmpeg sidecar init error: {}. Falling back to system ffmpeg", e);
            run_ffmpeg_program("ffmpeg", args).await?
        }
    };
    Ok(result)
}

/// Converts audio/video files to mono 16kHz 16-bit PCM WAV using FFmpeg.
/// This is the only preprocessing step needed before passing audio to whisper-diarize-rs.
/// Handles both audio files and video files (extracts audio stream only).
///
/// If the first invocation fails with `Rematrix is needed between N channels
/// and mono` — which happens when the input has >2 channels and an unknown
/// channel layout — we retry once with an explicit `pan` filter that mixes
/// all source channels equally into mono (issue #500).
pub async fn normalize<R: Runtime>(
    app: AppHandle<R>,
    input: PathBuf,
    output: PathBuf,
    additional_ffmpeg_args: Option<Vec<String>>,
) -> std::result::Result<(), String> {
    async fn normalize_inner<R: Runtime>(
        app: &AppHandle<R>,
        input: PathBuf,
        output: PathBuf,
        additional_ffmpeg_args: Option<Vec<String>>,
    ) -> Result<()> {
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }

        tracing::info!(
            "audio normalization: converting to mono 16kHz PCM16 WAV ({} -> {})",
            input.display(),
            output.display()
        );

        let input_lossy = input.to_string_lossy().into_owned();
        let output_lossy = output.to_string_lossy().into_owned();

        // Expand ~ to home directory (Windows doesn't expand tilde natively)
        let input_lossy = expand_tilde(&input_lossy);
        let output_lossy = expand_tilde(&output_lossy);

        // First attempt: let FFmpeg auto-downmix. This handles mono, stereo,
        // 5.1, 7.1, and any other input whose channel_layout is known.
        let args = build_args(
            &input_lossy,
            &output_lossy,
            None,
            additional_ffmpeg_args.as_ref(),
        );
        tracing::debug!("Running ffmpeg with args: {:?}", args);
        let (success, code, stdout, stderr) = run_ffmpeg(app, &args).await?;

        if !stdout.is_empty() {
            tracing::debug!("ffmpeg stdout: {}", String::from_utf8_lossy(&stdout));
        }
        if !stderr.is_empty() {
            tracing::debug!("ffmpeg stderr: {}", String::from_utf8_lossy(&stderr));
        }

        if !success {
            let stderr_str = String::from_utf8_lossy(&stderr);
            // The auto-aresample path fails on multi-channel inputs with
            // unknown layout. Recover the channel count from the error
            // and retry with an explicit equal-mix pan filter.
            if let Some(channels) = parse_rematrix_channel_count(&stderr_str) {
                tracing::warn!(
                    "audio normalization: ffmpeg could not auto-downmix \
                     {} channels with unknown layout; retrying with \
                     explicit pan filter (#500)",
                    channels
                );
                let filter = build_equal_mix_pan_filter(channels);
                let retry_args = build_args(
                    &input_lossy,
                    &output_lossy,
                    Some(&filter),
                    additional_ffmpeg_args.as_ref(),
                );
                tracing::debug!("Running ffmpeg (retry) with args: {:?}", retry_args);
                let (retry_success, retry_code, _retry_stdout, retry_stderr) =
                    run_ffmpeg(app, &retry_args).await?;
                if !retry_success {
                    bail!(
                        "ffmpeg failed (after pan-filter retry for {} channels) \
                         with exit code: {:?}\nStderr: {}",
                        channels,
                        retry_code,
                        String::from_utf8_lossy(&retry_stderr)
                    );
                }
            } else if is_no_audio_stream_error(&stderr_str) {
                bail!(
                    "Input media contains no audio stream (exit code: {:?}).\nStderr: {}",
                    code,
                    stderr_str
                );
            } else {
                bail!(
                    "ffmpeg failed with exit code: {:?}\nStderr: {}",
                    code,
                    stderr_str
                );
            }
        }

        if !output.exists() {
            bail!("ffmpeg succeeded but output file was not created");
        }

        let data_bytes = wav_data_bytes(&output)?;
        if data_bytes == 0 {
            let out_meta = fs::metadata(&output)?;
            bail!(
                "ffmpeg produced an empty WAV file ({} bytes, 0 audio bytes): {}",
                out_meta.len(),
                output.display()
            );
        }

        tracing::info!("audio normalization: success -> {}", output.display());
        Ok(())
    }

    normalize_inner(&app, input, output, additional_ffmpeg_args)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rematrix_60_channels_from_real_log() {
        // Verbatim shape from issue #500.
        let stderr = "[auto_aresample_0 @ 000002455e2a1000] [SWR @ 000002455e2a1140] \
            Rematrix is needed between 60 channels and mono but there is not \
            enough information to do it\n\
            [auto_aresample_0 @ 000002455e2a1000] Failed to configure output pad";
        assert_eq!(parse_rematrix_channel_count(stderr), Some(60));
    }

    #[test]
    fn parse_rematrix_various_channel_counts() {
        let mk = |n: u32| format!("Rematrix is needed between {} channels and mono ...", n);
        assert_eq!(parse_rematrix_channel_count(&mk(3)), Some(3));
        assert_eq!(parse_rematrix_channel_count(&mk(8)), Some(8));
        assert_eq!(parse_rematrix_channel_count(&mk(128)), Some(128));
    }

    #[test]
    fn parse_rematrix_no_match() {
        assert_eq!(parse_rematrix_channel_count(""), None);
        assert_eq!(parse_rematrix_channel_count("some other ffmpeg error"), None);
        // Wrong direction — output to surround, not mono.
        assert_eq!(
            parse_rematrix_channel_count("Rematrix is needed between 2 channels and 5.1"),
            None
        );
    }

    #[test]
    fn build_pan_filter_three_channels() {
        assert_eq!(
            build_equal_mix_pan_filter(3),
            "pan=mono|c0=0.333333*c0+0.333333*c1+0.333333*c2"
        );
    }

    #[test]
    fn build_pan_filter_60_channels_shape() {
        let f = build_equal_mix_pan_filter(60);
        assert!(f.starts_with("pan=mono|c0=0.016667*c0+0.016667*c1+"));
        assert!(f.ends_with("+0.016667*c59"));
        assert_eq!(f.matches('+').count(), 59);
        assert_eq!(f.matches('*').count(), 60);
    }

    #[test]
    fn build_args_without_filter_has_no_af() {
        let args = build_args("/in.wav", "/out.wav", None, None);
        assert!(args.iter().any(|s| s == "-i"));
        assert!(args.iter().any(|s| s == "/in.wav"));
        assert!(args.iter().any(|s| s == "/out.wav"));
        assert!(!args.iter().any(|s| s == "-af"));
        assert!(args.iter().any(|s| s == "-y"));
    }

    #[test]
    fn build_args_with_filter_inserts_af_before_extras() {
        let extras = vec!["-threads".to_string(), "2".to_string()];
        let args = build_args(
            "/in.wav",
            "/out.wav",
            Some("pan=mono|c0=c0"),
            Some(&extras),
        );
        let af_idx = args.iter().position(|s| s == "-af").expect("-af present");
        assert_eq!(args[af_idx + 1], "pan=mono|c0=c0");
        let threads_idx = args.iter().position(|s| s == "-threads").unwrap();
        let y_idx = args.iter().position(|s| s == "-y").unwrap();
        assert!(af_idx < threads_idx, "-af must come before user extras");
        assert!(threads_idx < y_idx, "extras must come before -y");
    }

    #[tokio::test]
    async fn missing_ffmpeg_returns_actionable_install_error() {
        let err = run_ffmpeg_program("definitely-missing-ffmpeg-bin-xyz", &[])
            .await
            .expect_err("missing ffmpeg must fail cleanly");
        let msg = err.to_string();
        assert!(msg.contains("ffmpeg is not installed"), "got: {msg}");
        #[cfg(target_os = "linux")]
        {
            assert!(msg.contains("pacman -S ffmpeg"), "got: {msg}");
            assert!(msg.contains("apt install ffmpeg"), "got: {msg}");
            assert!(msg.contains("dnf install ffmpeg"), "got: {msg}");
        }
    }

    #[test]
    fn wav_data_bytes_detects_78_byte_empty_ffmpeg_wav() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty_with_list.wav");

        // Build a 78-byte RIFF/WAVE matching ffmpeg's 0-sample output:
        // RIFF(12) + fmt (24) + LIST/INFO (34) + data (8) = 78 bytes.
        let mut buf = Vec::with_capacity(78);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(70u32).to_le_bytes());
        buf.extend_from_slice(b"WAVE");
        buf.extend_from_slice(b"fmt ");
        buf.extend_from_slice(&(16u32).to_le_bytes());
        buf.extend_from_slice(&(1u16).to_le_bytes()); // PCM
        buf.extend_from_slice(&(1u16).to_le_bytes()); // mono
        buf.extend_from_slice(&(16000u32).to_le_bytes());
        buf.extend_from_slice(&(32000u32).to_le_bytes());
        buf.extend_from_slice(&(2u16).to_le_bytes());
        buf.extend_from_slice(&(16u16).to_le_bytes());
        buf.extend_from_slice(b"LIST");
        buf.extend_from_slice(&(26u32).to_le_bytes());
        buf.extend_from_slice(b"INFOISFT");
        buf.extend_from_slice(&(14u32).to_le_bytes());
        buf.extend_from_slice(b"Lavf61.0.100\0\0");
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&(0u32).to_le_bytes());
        assert_eq!(buf.len(), 78);

        fs::write(&path, &buf).unwrap();
        assert_eq!(wav_data_bytes(&path).unwrap(), 0);
    }

    #[test]
    fn wav_data_bytes_counts_real_pcm_payload_and_rejects_bad_headers() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.wav");
        let mut buf = Vec::with_capacity(44 + 6400);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36u32 + 6400).to_le_bytes());
        buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&(16u32).to_le_bytes());
        buf.extend_from_slice(&(1u16).to_le_bytes());
        buf.extend_from_slice(&(1u16).to_le_bytes());
        buf.extend_from_slice(&(16000u32).to_le_bytes());
        buf.extend_from_slice(&(32000u32).to_le_bytes());
        buf.extend_from_slice(&(2u16).to_le_bytes());
        buf.extend_from_slice(&(16u16).to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&(6400u32).to_le_bytes());
        buf.resize(44 + 6400, 0);
        fs::write(&good, &buf).unwrap();
        assert_eq!(wav_data_bytes(&good).unwrap(), 6400);

        let empty = dir.path().join("zero.wav");
        fs::write(&empty, []).unwrap();
        assert!(wav_data_bytes(&empty).is_err());

        let garbage = dir.path().join("garbage.wav");
        fs::write(&garbage, b"not a riff wave file at all").unwrap();
        assert!(wav_data_bytes(&garbage).is_err());
    }

    #[test]
    fn no_audio_stream_classifier_matches_ffmpeg_stderr() {
        assert!(is_no_audio_stream_error(
            "[out#0/wav @ 0x1] Output file does not contain any stream"
        ));
        assert!(is_no_audio_stream_error("Stream map '0:a' matches no streams."));
        assert!(!is_no_audio_stream_error("Invalid data found when processing input"));
    }
}
