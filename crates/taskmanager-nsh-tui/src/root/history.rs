//! Legacy history keyboard vocabulary shared by the terminal routes.

use taskforest_core::core::history::HistoryWindow;

/// Map the original terminal range keys to the owner history windows.
/// Unknown digits intentionally remain unhandled for future page commands.
pub(super) fn history_window_for_key(key: &str) -> Option<HistoryWindow> {
    match key {
        "1" => HistoryWindow::ALL.first().copied(),
        "2" => HistoryWindow::ALL.get(1).copied(),
        "3" => HistoryWindow::ALL.get(2).copied(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_window_keys_use_the_owner_vocabulary() {
        assert_eq!(history_window_for_key("1"), Some(HistoryWindow::OneHour));
        assert_eq!(
            history_window_for_key("2"),
            Some(HistoryWindow::TwentyFourHours)
        );
        assert_eq!(
            history_window_for_key("3"),
            Some(HistoryWindow::SevenDays)
        );
        assert_eq!(history_window_for_key("4"), None);
        assert_eq!(history_window_for_key("f"), None);
    }
}
