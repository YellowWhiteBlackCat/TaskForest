//! Pure row/cursor lookups shared by the terminal frame and its key lanes.

use super::*;

pub(super) fn directory_cursor_for_rows(
    rows: &[DirectoryUsageRow],
    cursor: Option<&str>,
) -> Option<String> {
    cursor
        .filter(|key| rows.iter().any(|row| row.key() == *key))
        .map(str::to_owned)
        .or_else(|| rows.first().map(DirectoryUsageRow::key))
}

// Callers may inspect the projected row, but only Session validates it at
// activation; a branch is not authority to act on an OS process.
pub(super) fn model_process_row(
    model: &ViewModel,
    index: usize,
    target: &ProcessRowTarget,
) -> Option<ProcRow> {
    model
        .rows
        .get(index)
        .filter(|row| row.target().as_ref() == Some(target))
        .cloned()
}

#[cfg(test)]
#[path = "../../tests/headless/terminal_lookup_tests.rs"]
mod tests;
