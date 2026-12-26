//! Shared directory-usage row identity and localized action text.

use super::*;

#[test]
fn action_rows_keep_stable_identity_and_owner_payload() {
    let scan = DirectoryUsageRow::Scan {
        root: "/".to_owned(),
    };
    assert_eq!(scan.key(), "directory-scan:/");
    assert_eq!(scan.action(), DirectoryUsageAction::Scan("/".to_owned()));
    assert_eq!(scan.action().key(), "directory-scan:/");

    let cancel = DirectoryUsageRow::Cancel;
    assert_eq!(cancel.key(), "directory-cancel");
    assert_eq!(cancel.action(), DirectoryUsageAction::Cancel);
    assert_eq!(cancel.action().key(), "directory-cancel");

    let drill = DirectoryUsageRow::Drill {
        label: "var/log".to_owned(),
        root: "/var/log".to_owned(),
    };
    assert_eq!(drill.key(), "directory-drill:/var/log");
    assert_eq!(
        drill.action(),
        DirectoryUsageAction::Drill("/var/log".to_owned())
    );
    assert_eq!(drill.action().key(), "directory-drill:/var/log");
}

#[test]
fn action_text_uses_shared_locale_keys() {
    assert_eq!(
        DirectoryUsageRow::Scan {
            root: "/home".to_owned(),
        }
        .text(),
        format!("{} /home", t("disk.usage_scan"))
    );
    assert_eq!(
        DirectoryUsageRow::Cancel.text(),
        t("disk.usage_cancel").to_owned()
    );
    assert_eq!(
        DirectoryUsageRow::Drill {
            label: "home".to_owned(),
            root: "/home".to_owned(),
        }
        .text(),
        "▸ home"
    );
}
