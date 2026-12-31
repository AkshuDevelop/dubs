use crate::transcription_api::{FrontendTranscribeOptions, density_char_limits, transcribe_audio};
use std::fs;
use tauri::test::{mock_builder, mock_context, noop_assets};

#[cfg(test)]
mod tests {
    use super::*;

    // Both integration fixtures drive the same process-wide transcription API.
    static TRANSCRIPTION_TEST: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[test]
    fn density_char_limits_profiles() {
        let en = density_char_limits("en".into());
        assert_eq!((en.less, en.standard, en.more), (27, 38, 49));

        let ja = density_char_limits("ja".into());
        assert_eq!((ja.less, ja.standard, ja.more), (14, 20, 26));

        let auto = density_char_limits("auto".into());
        assert_eq!((auto.less, auto.standard, auto.more), (en.less, en.standard, en.more));
    }

    #[test]
    fn caption_styles_resolve_per_language() {
        use crate::transcription_api::caption_styles;
        let en = caption_styles(Some("en".into()), None);
        assert_eq!((en.film.max_lines_per_subtitle, en.film.custom_density_unit, en.film.amount), (2, "chars", 42));
        assert_eq!(en.film.reading_speed, 20.0);
        assert_eq!((en.social.custom_density_unit, en.social.amount), ("words", 3));
        assert_eq!((en.youtube.max_lines_per_subtitle, en.youtube.amount), (1, 42));

        let ja = caption_styles(Some("ja".into()), None);
        assert_eq!((ja.film.amount, ja.film.reading_speed), (16, 7.0));
        assert_eq!(caption_styles(Some("auto".into()), None).film, en.film);

        // A transcript whose model reported no language gets its text's script.
        let detected = caption_styles(Some("auto".into()), Some("今日はいい天気ですね".into()));
        assert_eq!(detected.film, ja.film);
        // A reported language wins over the text.
        assert_eq!(caption_styles(Some("en".into()), Some("今日は".into())).film, en.film);
    }

    #[test]
    fn partial_timing_waits_for_the_style() {
        use crate::transcription_api::FrontendCueTiming;
        // A maximum alone is checked once the style's minimum is known.
        let max_only = FrontendCueTiming { max_cue_duration: Some(0.9), ..Default::default() };
        assert!(max_only.to_engine().is_ok());
        let crossed = FrontendCueTiming { min_cue_duration: Some(4.0), max_cue_duration: Some(2.0), ..Default::default() };
        assert!(crossed.to_engine().is_err());
        let negative = FrontendCueTiming { min_cue_gap: Some(-1.0), ..Default::default() };
        assert!(negative.to_engine().is_err());
    }

    #[test]
    fn reformat_keeps_the_media_end_across_ipc_calls() {
        use tauri::{
            WebviewWindowBuilder,
            ipc::{CallbackFn, InvokeBody},
            test::{INVOKE_KEY, get_ipc_response},
            webview::InvokeRequest,
        };
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![crate::transcription_api::reformat_subtitles])
            .build(mock_context(noop_assets()))
            .unwrap();
        let view = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let reformat = |segments, options| {
            get_ipc_response(
                &view,
                InvokeRequest {
                    cmd: "reformat_subtitles".into(),
                    callback: CallbackFn(0),
                    error: CallbackFn(1),
                    url: "tauri://localhost".parse().unwrap(),
                    body: InvokeBody::Json(serde_json::json!({
                        "segments": segments, "options": options
                    })),
                    headers: Default::default(),
                    invoke_key: INVOKE_KEY.into(),
                },
            )
            .unwrap()
            .deserialize::<serde_json::Value>()
            .unwrap()
        };
        let raw = serde_json::json!([{ "start": 41.7, "end": 41.9, "text": "Ending" }]);
        let prepared = reformat(raw.clone(), serde_json::json!({
            "mediaEnd": 42.0, "textDensity": "custom", "customMaxCharsPerLine": 100000
        }));
        assert_eq!(prepared[0]["end"], 42.0);
        let displayed = reformat(prepared, serde_json::json!({
            "mediaEnd": 42.0, "textDensity": "single", "textCase": "uppercase"
        }));
        assert_eq!(displayed[0]["text"], "ENDING");
        assert_eq!(displayed[0]["end"], 42.0);
        assert_eq!(reformat(raw.clone(), serde_json::json!({"mediaEnd": 43.2}))[0]["end"], 42.7);
        assert_eq!(reformat(raw, serde_json::json!({}))[0]["end"], 42.7);
    }

    /// Phase 3 smoke test: loads the real bundled TinyASR pack (`en-es-it-pt.tzf.gz`,
    /// `silero_vad.onnx.gz`, `tinylid.bin.gz`) strictly from compressed bytes in RAM
    /// and runs a 2-second synthetic 16 kHz mono buffer through `transcribe_tinyasr_from_bytes`.
    #[test]
    fn tinyasr_bundled_smoke() {
        let bundled_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("bundled-models");
        let asr_gz = bundled_dir.join("en-es-it-pt.tzf.gz");
        let vad_gz = bundled_dir.join("silero_vad.onnx.gz");
        let lid_gz = bundled_dir.join("tinylid.bin.gz");

        if !asr_gz.is_file() || !vad_gz.is_file() {
            eprintln!("skipping tinyasr_bundled_smoke: bundled models not fetched");
            return;
        }

        let asr_bytes = transcription_engine::engines::tinyasr::read_maybe_gz(&asr_gz)
            .expect("decompress en-es-it-pt.tzf.gz");
        let vad_bytes = transcription_engine::engines::tinyasr::read_maybe_gz(&vad_gz)
            .expect("decompress silero_vad.onnx.gz");
        let lid_bytes = if lid_gz.is_file() {
            Some(
                transcription_engine::engines::tinyasr::read_maybe_gz(&lid_gz)
                    .expect("decompress tinylid.bin.gz"),
            )
        } else {
            None
        };

        // 2 seconds of silence + low-level tone at 16 kHz mono f32.
        let samples: Vec<f32> = (0..32_000)
            .map(|i| if i < 16_000 { 0.0 } else { (i as f32 * 0.01).sin() * 0.001 })
            .collect();

        let (segments, detected_lang) =
            transcription_engine::engines::tinyasr::transcribe_tinyasr_from_bytes(
                &asr_bytes,
                &vad_bytes,
                lid_bytes.as_deref(),
                &samples,
                Some("en"),
                0.0,
                0.0,
                None,
                None,
            )
            .expect("tinyasr transcription should succeed on bundled pack");

        assert_eq!(detected_lang.as_deref(), Some("en"));
        // Verify timestamps remain monotonic for any returned segments/words.
        let mut prev_end = 0.0f64;
        for seg in &segments {
            assert!(seg.start >= prev_end - 1e-6);
            assert!(seg.end >= seg.start);
            prev_end = seg.end;
        }

        assert_eq!(
            transcription_engine::engines::tinyasr::pack_for_language("hi"),
            Some("tinyasr:hi-mr-ur")
        );
        assert_eq!(
            transcription_engine::engines::tinyasr::pack_for_language("ja"),
            Some("tinyasr:ja")
        );
    }

    #[test]
    fn manifest_contains_all_38_tinyasr_packs() {
        let count = transcription_engine::manifest::MANIFEST
            .models
            .iter()
            .filter(|m| m.engine == transcription_engine::manifest::Engine::TinyAsr)
            .count();
        assert_eq!(count, 38, "expected all 38 TinyASR language packs in models.json");

        let default_pack = transcription_engine::manifest::MANIFEST
            .models
            .iter()
            .find(|m| m.id == "tinyasr:en-es-it-pt")
            .expect("bundled default tinyasr:en-es-it-pt missing");
        assert!(default_pack.bundled);
    }
}
