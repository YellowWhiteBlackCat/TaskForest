//! Terminal history range-key vocabulary.

use super::*;

#[test]
fn legacy_window_keys_use_the_owner_vocabulary() {
    assert_eq!(history_window_for_key("1"), Some(HistoryWindow::OneHour));
    assert_eq!(
        history_window_for_key("2"),
        Some(HistoryWindow::TwentyFourHours)
    );
    assert_eq!(history_window_for_key("3"), Some(HistoryWindow::SevenDays));
    assert_eq!(history_window_for_key("4"), None);
    assert_eq!(history_window_for_key("f"), None);
}
