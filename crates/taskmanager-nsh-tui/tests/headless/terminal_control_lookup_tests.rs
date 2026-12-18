//! Terminal keyboard-lookup helpers: directory action focus by stable key.

use super::*;

#[test]
fn keyboard_focus_routes_scan_cancel_and_drill_by_stable_key() {
    let rows = vec![
        DirectoryUsageRow::Scan {
            root: "/".to_owned(),
        },
        DirectoryUsageRow::Cancel,
        DirectoryUsageRow::Drill {
            label: "var/log".to_owned(),
            root: "/var/log".to_owned(),
        },
    ];
    assert_eq!(
        directory_action_for_key(&rows, None),
        Some(DirectoryUsageAction::Scan("/".to_owned()))
    );
    assert_eq!(
        directory_action_for_key(&rows, Some("directory-cancel")),
        Some(DirectoryUsageAction::Cancel)
    );
    assert_eq!(
        directory_action_for_key(&rows, Some("directory-drill:/var/log")),
        Some(DirectoryUsageAction::Drill("/var/log".to_owned()))
    );
}
