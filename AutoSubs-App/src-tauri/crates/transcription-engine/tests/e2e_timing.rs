use transcription_engine::engine::ensure_proportional_word_timings;
use transcription_engine::formatting::{process_segments_until, CueTiming, PostProcessConfig};
use transcription_engine::types::{Segment, WordTimestamp};

fn word(text: &str, start: f64, end: f64) -> WordTimestamp {
    WordTimestamp {
        text: text.to_string(),
        start,
        end,
        probability: None,
    }
}

#[test]
fn monotonic_clamping_and_zero_overlaps_across_media_bounds() {
    let media_end = 5.0;
    // Deliberately include negative start, overlapping cues, and overshoot past media_end.
    let segments = vec![
        Segment {
            start: -0.5,
            end: 2.2,
            text: "First cue here.".into(),
            words: Some(vec![
                word("First", -0.5, 0.6),
                word(" cue", 0.5, 1.4),
                word(" here.", 1.3, 2.2),
            ]),
            speaker_id: None,
        },
        Segment {
            start: 1.8,
            end: 6.5,
            text: "Second cue overshoots.".into(),
            words: Some(vec![
                word("Second", 1.8, 3.0),
                word(" cue", 3.0, 4.1),
                word(" overshoots.", 4.1, 6.5),
            ]),
            speaker_id: None,
        },
    ];

    let mut cfg = PostProcessConfig::latin();
    cfg.max_lines = 1;
    cfg.max_chars_per_line = 30;
    cfg.apply_timing(&CueTiming {
        min_gap: Some(0.05),
        ..Default::default()
    })
    .unwrap();

    let cues = process_segments_until(&segments, &cfg, media_end);
    assert!(cues.len() >= 2, "expected at least 2 cues, got {}", cues.len());

    let mut prev_end = 0.0;
    for cue in &cues {
        assert!(cue.start >= 0.0, "negative cue start: {}", cue.start);
        assert!(
            cue.end <= media_end + 1e-6,
            "cue end {} exceeds media_end {}",
            cue.end,
            media_end
        );
        assert!(
            cue.start >= prev_end - 1e-6,
            "overlap detected: prev_end={prev_end}, start={}",
            cue.start
        );
        assert!(cue.end >= cue.start, "inverted cue: {:?}", cue);
        prev_end = cue.end;
    }
}

#[test]
fn cue_splitting_preserves_real_word_timestamps() {
    // Non-uniform word durations: if the splitter equal-divided character counts,
    // the second cue's start would not match the real timestamp of "slowly" (3.5s).
    let segments = vec![Segment {
        start: 0.2,
        end: 6.0,
        text: "Alpha beta gamma delta. Slowly spoken words here.".into(),
        words: Some(vec![
            word("Alpha", 0.2, 0.4),
            word(" beta", 0.4, 0.6),
            word(" gamma", 0.6, 0.8),
            word(" delta.", 0.8, 1.0),
            word(" Slowly", 3.5, 4.8),
            word(" spoken", 4.8, 5.2),
            word(" words", 5.2, 5.6),
            word(" here.", 5.6, 6.0),
        ]),
        speaker_id: None,
    }];

    let mut cfg = PostProcessConfig::latin();
    cfg.max_lines = 2;
    cfg.max_chars_per_line = 26;
    cfg.split_gap_sec = 0.5;
    cfg.min_sub_dur = 0.45;
    cfg.apply_timing(&CueTiming {
        min_gap: Some(0.0),
        ..Default::default()
    })
    .unwrap();

    let cues = process_segments_until(&segments, &cfg, 10.0);
    assert_eq!(cues.len(), 2, "expected 2 cues, got {:?}", cues);
    assert_eq!(cues[0].start, 0.2);
    assert_eq!(cues[1].start, 3.5, "second cue must start at real word timestamp 3.5s");
    assert_eq!(cues[1].end, 6.0, "second cue must end at real word timestamp 6.0s");

    for cue in &cues {
        let lines: Vec<&str> = cue.text.split('\n').collect();
        assert!(lines.len() <= 2, "cue exceeded 2 lines: {:?}", cue.text);
        for line in lines {
            assert!(
                line.chars().count() <= cfg.max_chars_per_line,
                "line exceeded max_chars_per_line ({}): {:?}",
                cfg.max_chars_per_line,
                line
            );
        }
    }
}

#[test]
fn readability_floor_enforces_045s_without_overlapping_next_cue() {
    let segments = vec![
        // Very short cue with plenty of room before the next cue -> floored to >= 0.45s.
        Segment {
            start: 0.0,
            end: 0.12,
            text: "Go!".into(),
            words: Some(vec![word("Go!", 0.0, 0.12)]),
            speaker_id: None,
        },
        // Very short cue tightly followed by another cue -> must NOT overlap.
        Segment {
            start: 2.0,
            end: 2.1,
            text: "Wait.".into(),
            words: Some(vec![word("Wait.", 2.0, 2.1)]),
            speaker_id: None,
        },
        Segment {
            start: 2.25,
            end: 3.0,
            text: "Now stop.".into(),
            words: Some(vec![word("Now", 2.25, 2.5), word(" stop.", 2.5, 3.0)]),
            speaker_id: None,
        },
    ];

    let mut cfg = PostProcessConfig::latin();
    cfg.min_sub_dur = 0.0; // Explicitly request 0; readability floor still applies when room allows.
    cfg.max_lines = 1;
    cfg.max_chars_per_line = 12;
    cfg.split_gap_sec = 0.5;
    cfg.apply_timing(&CueTiming {
        min_duration: Some(0.0),
        min_gap: Some(0.0),
        ..Default::default()
    })
    .unwrap();

    let cues = process_segments_until(&segments, &cfg, 5.0);
    assert_eq!(cues.len(), 3, "expected 3 cues, got {:?}", cues);

    let first_dur = cues[0].end - cues[0].start;
    assert!(
        first_dur >= 0.45 - 1e-6,
        "expected readability floor >= 0.45s when gap allows, got {first_dur}"
    );

    // Second cue is squeezed by third cue at 2.25s, so it must stop at 2.25s without overlapping.
    assert!(
        cues[1].end <= cues[2].start + 1e-6,
        "cue 1 ({}) overlapped cue 2 ({})",
        cues[1].end,
        cues[2].start
    );
    assert_eq!(cues[1].end, 2.25);
}

#[test]
fn ensure_proportional_word_timings_preserves_valid_and_fixes_degenerate() {
    let mut segments = vec![
        Segment {
            start: 1.0,
            end: 3.0,
            text: "Real words".into(),
            words: Some(vec![word("Real", 1.0, 1.3), word(" words", 2.2, 3.0)]),
            speaker_id: None,
        },
        Segment {
            start: 4.0,
            end: 4.0,
            text: "Fixed fallback".into(),
            words: Some(vec![word("Fixed", 0.0, 0.0), word(" fallback", 0.0, 0.0)]),
            speaker_id: None,
        },
    ];

    ensure_proportional_word_timings(&mut segments);

    // Valid words are untouched.
    let w0 = segments[0].words.as_ref().unwrap();
    assert_eq!((w0[0].start, w0[0].end), (1.0, 1.3));
    assert_eq!((w0[1].start, w0[1].end), (2.2, 3.0));

    // Degenerate 0.0 -> 0.0 words are repaired monotonically.
    let w1 = segments[1].words.as_ref().unwrap();
    assert!(w1.len() == 2);
    assert!(w1[0].start >= 4.0);
    assert!(w1[0].end > w1[0].start);
    assert!(w1[1].start >= w1[0].end);
    assert!(w1[1].end > w1[1].start);
}
