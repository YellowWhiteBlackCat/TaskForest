use taskforest_core::core::history::HistoryBookmarkError;
use taskmanager_application::i18n::{Language, t, with_language};

use super::{
    history_bookmark_error_text, history_bookmark_outside_text, history_bookmark_row_text,
};

#[test]
fn marker_text_combines_elapsed_clock_and_label() {
    assert_eq!(
        history_bookmark_row_text(600_000, "Baseline"),
        "10:00 · Baseline"
    );
    assert_eq!(
        history_bookmark_row_text(3_723_000, "Late spike"),
        "1:02:03 · Late spike"
    );
}

#[test]
fn outside_marker_and_validation_errors_use_localized_copy() {
    with_language(Language::En, || {
        assert_eq!(
            history_bookmark_outside_text("Old incident"),
            format!("Old incident · {}", t("history.bookmark.outside_window"))
        );
        assert_eq!(
            history_bookmark_error_text(HistoryBookmarkError::MissingTimestamp),
            t("history.bookmark.missing_timestamp")
        );
        assert_eq!(
            history_bookmark_error_text(HistoryBookmarkError::EmptyLabel),
            t("history.bookmark.empty_label")
        );
    });
}
