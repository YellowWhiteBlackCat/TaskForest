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
#[path = "../../tests/headless/terminal_history_tests.rs"]
mod tests;
