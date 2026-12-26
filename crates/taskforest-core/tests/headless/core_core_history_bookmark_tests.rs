//! Pure behavior for persisted history timeline bookmarks.

use crate::core::history::{
    HistoryBookmark, HistoryBookmarkConfig, HistoryBookmarkError, MAX_HISTORY_BOOKMARK_LABEL_CHARS,
    MAX_HISTORY_BOOKMARKS, history_bookmark_in_span, history_bookmark_offset_ms,
    normalize_history_bookmarks, remove_history_bookmark, sanitize_history_bookmark,
    set_history_bookmark, sorted_history_bookmarks,
};

fn record(timestamp_ms: u64, label: &str) -> HistoryBookmarkConfig {
    HistoryBookmarkConfig {
        timestamp_ms,
        label: label.to_owned(),
    }
}

#[test]
fn sanitize_trims_collapses_and_bounds_incident_labels() {
    let normalized = sanitize_history_bookmark(&record(1_000, "  GPU   spike\n after\tload "))
        .expect("valid bookmark");
    assert_eq!(normalized.label, "GPU spike after load");

    let long = "x".repeat(200);
    let bounded = sanitize_history_bookmark(&record(1_000, &long)).expect("bounded bookmark");
    assert_eq!(
        bounded.label.chars().count(),
        MAX_HISTORY_BOOKMARK_LABEL_CHARS
    );
}

#[test]
fn missing_timestamp_and_empty_label_are_rejected_honestly() {
    assert_eq!(
        sanitize_history_bookmark(&record(0, "Incident")),
        Err(HistoryBookmarkError::MissingTimestamp)
    );
    assert_eq!(
        sanitize_history_bookmark(&record(1_000, " \t\n ")),
        Err(HistoryBookmarkError::EmptyLabel)
    );
    assert_eq!(
        HistoryBookmarkError::MissingTimestamp.stable_code(),
        "missing_timestamp"
    );
    assert_eq!(
        HistoryBookmarkError::EmptyLabel.i18n_key(),
        "history.bookmark.empty_label"
    );
}

#[test]
fn set_replaces_same_timestamp_sorts_and_retains_the_newest_bounded_window() {
    let mut bookmarks = Vec::new();
    let first = set_history_bookmark(&mut bookmarks, &record(2_000, "First")).expect("first");
    assert_eq!(
        first,
        HistoryBookmark {
            timestamp_ms: 2_000,
            label: "First".to_owned(),
        }
    );
    set_history_bookmark(&mut bookmarks, &record(1_000, "Earlier")).expect("earlier");
    set_history_bookmark(&mut bookmarks, &record(2_000, "Replaced")).expect("replace");
    assert_eq!(
        bookmarks
            .iter()
            .map(|entry| (entry.timestamp_ms, entry.label.as_str()))
            .collect::<Vec<_>>(),
        [(1_000, "Earlier"), (2_000, "Replaced")]
    );

    for index in 0..(MAX_HISTORY_BOOKMARKS as u64 + 5) {
        set_history_bookmark(&mut bookmarks, &record(10_000 + index, "bounded"))
            .expect("bounded bookmark");
    }
    assert_eq!(bookmarks.len(), MAX_HISTORY_BOOKMARKS);
    assert_eq!(bookmarks[0].timestamp_ms, 10_005);
    assert_eq!(
        bookmarks.last().map(|entry| entry.timestamp_ms),
        Some(10_000 + MAX_HISTORY_BOOKMARKS as u64 + 4)
    );
}

#[test]
fn normalization_drops_invalid_duplicates_and_preserves_order() {
    let mut bookmarks = vec![
        record(3_000, "  Third  "),
        record(0, "bad timestamp"),
        record(1_000, "First"),
        record(3_000, "Third updated"),
        record(2_000, "   "),
    ];
    normalize_history_bookmarks(&mut bookmarks);
    assert_eq!(
        bookmarks
            .iter()
            .map(|entry| (entry.timestamp_ms, entry.label.as_str()))
            .collect::<Vec<_>>(),
        [(1_000, "First"), (3_000, "Third updated")]
    );
    assert_eq!(
        sorted_history_bookmarks(&bookmarks),
        vec![
            HistoryBookmark {
                timestamp_ms: 1_000,
                label: "First".to_owned(),
            },
            HistoryBookmark {
                timestamp_ms: 3_000,
                label: "Third updated".to_owned(),
            },
        ]
    );
}

#[test]
fn removal_matches_only_the_exact_timestamp() {
    let mut bookmarks = vec![record(1_000, "A"), record(2_000, "B")];
    assert!(remove_history_bookmark(&mut bookmarks, 1_000));
    assert_eq!(bookmarks, vec![record(2_000, "B")]);
    assert!(!remove_history_bookmark(&mut bookmarks, 1_000));
    assert!(!remove_history_bookmark(&mut bookmarks, 3_000));
}

#[test]
fn span_offsets_never_invent_a_position_outside_the_recorded_span() {
    assert!(history_bookmark_in_span(1_500, 1_000, 2_000));
    assert!(history_bookmark_in_span(1_000, 1_000, 2_000));
    assert!(history_bookmark_in_span(2_000, 1_000, 2_000));
    assert!(!history_bookmark_in_span(999, 1_000, 2_000));
    assert!(!history_bookmark_in_span(2_001, 1_000, 2_000));
    assert!(!history_bookmark_in_span(1_500, 2_000, 2_000));
    assert_eq!(history_bookmark_offset_ms(1_500, 1_000, 2_000), Some(500));
    assert_eq!(history_bookmark_offset_ms(999, 1_000, 2_000), None);
}
