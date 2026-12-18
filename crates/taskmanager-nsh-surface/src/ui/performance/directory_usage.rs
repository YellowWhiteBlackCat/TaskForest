//! Shared directory-usage controls for the Performance disk scene.
//!
//! The owner projection decides which mounts and entries are actionable. Both
//! NSH hosts consume these rows; neither host infers paths or talks to a
//! provider directly.

use taskmanager_application::i18n::t;

use crate::bridge::{PageKind, ViewModel};

/// An action offered by the shared directory-usage projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectoryUsageAction {
    /// Start a bounded scan for the selected disk at `root`.
    Scan(String),
    /// Cancel the selected disk's in-flight scan.
    Cancel,
    /// Start a bounded scan rooted at a visible directory entry.
    Drill(String),
}

impl DirectoryUsageAction {
    /// Stable identity used by each host's transient focus state.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Scan(root) => format!("directory-scan:{root}"),
            Self::Cancel => "directory-cancel".to_owned(),
            Self::Drill(root) => format!("directory-drill:{root}"),
        }
    }
}

/// One actionable cell in the shared directory-usage panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectoryUsageRow {
    /// A visible filesystem mount that can start a scan.
    Scan { root: String },
    /// The selected disk's currently running scan.
    Cancel,
    /// A visible directory entry that can be drilled into.
    Drill { label: String, root: String },
}

impl DirectoryUsageRow {
    /// Stable identity used by terminal list reconciliation and hit testing.
    #[must_use]
    pub fn key(&self) -> String {
        self.action().key()
    }

    /// Localized one-line fallback text for snapshots and terminal cells.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Scan { root } => format!("{} {root}", t("disk.usage_scan")),
            Self::Cancel => t("disk.usage_cancel").to_owned(),
            Self::Drill { label, .. } => format!("▸ {label}"),
        }
    }

    /// Convert the visual row into its shared owner action.
    #[must_use]
    pub fn action(&self) -> DirectoryUsageAction {
        match self {
            Self::Scan { root } => DirectoryUsageAction::Scan(root.clone()),
            Self::Cancel => DirectoryUsageAction::Cancel,
            Self::Drill { root, .. } => DirectoryUsageAction::Drill(root.clone()),
        }
    }
}

/// Project the visible directory-usage controls for the selected disk.
///
/// The control list is intentionally empty outside the Performance disk
/// detail. Mount and drill roots are already bounded and validated by the
/// shared bridge projection; this function preserves that owner decision
/// instead of reconstructing paths in either backend.
#[must_use]
pub fn directory_usage_rows(model: &ViewModel) -> Vec<DirectoryUsageRow> {
    if model.page != PageKind::Performance
        || !model
            .perf_detail
            .as_ref()
            .is_some_and(|detail| detail.key.starts_with("disk:"))
    {
        return Vec::new();
    }

    let mut rows = model
        .disk_usage_mounts
        .iter()
        .cloned()
        .map(|root| DirectoryUsageRow::Scan { root })
        .collect::<Vec<_>>();
    if model.disk_usage_scanning {
        rows.push(DirectoryUsageRow::Cancel);
    }
    rows.extend(model.disk_usage_entries.iter().filter_map(|entry| {
        entry
            .drill_root
            .as_ref()
            .map(|root| DirectoryUsageRow::Drill {
                label: entry.label.clone(),
                root: root.clone(),
            })
    }));
    rows
}

#[cfg(test)]
mod tests {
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
}
