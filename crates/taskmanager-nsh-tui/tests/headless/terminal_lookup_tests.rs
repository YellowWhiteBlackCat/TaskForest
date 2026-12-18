//! Terminal frame lookups: directory cursor fallback and process-row match.

use super::*;

fn rows() -> Vec<DirectoryUsageRow> {
    vec![
        DirectoryUsageRow::Scan {
            root: "/".to_owned(),
        },
        DirectoryUsageRow::Cancel,
        DirectoryUsageRow::Drill {
            label: "var/log".to_owned(),
            root: "/var/log".to_owned(),
        },
    ]
}

#[test]
fn first_directory_action_is_focused_when_cursor_is_unset() {
    let rows = rows();
    assert_eq!(
        directory_cursor_for_rows(&rows, None).as_deref(),
        Some("directory-scan:/")
    );
}

#[test]
fn refresh_keeps_valid_focus_and_stale_focus_returns_to_first() {
    let rows = rows();
    assert_eq!(
        directory_cursor_for_rows(&rows, Some("directory-drill:/var/log")).as_deref(),
        Some("directory-drill:/var/log")
    );
    assert_eq!(
        directory_cursor_for_rows(&rows, Some("missing")).as_deref(),
        Some("directory-scan:/")
    );
}
