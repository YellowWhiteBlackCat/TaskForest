use super::*;
use taskforest_core::core::process_telemetry::{
    MemoryRegion, VmaPermissionMutation, VmaPermissions, VmaSnapshotDiff,
};
use taskmanager_application::i18n::{Language, t, with_language};

fn region(start: u64, end: u64, perms: &str, path: Option<&str>) -> MemoryRegion {
    let mut chars = perms.chars();
    MemoryRegion {
        start,
        end,
        readable: chars.next() == Some('r'),
        writable: chars.next() == Some('w'),
        executable: chars.next() == Some('x'),
        shared: chars.next() == Some('s'),
        file_offset: 0,
        inode: 7,
        pathname: path.map(ToOwned::to_owned),
    }
}

fn compared(diff: VmaSnapshotDiff) -> VmaSnapshotState {
    VmaSnapshotState::Compared(diff)
}

#[test]
fn vma_diff_summary_and_rows_render_all_three_change_kinds() {
    with_language(Language::En, || {
        let diff = VmaSnapshotDiff {
            added: vec![region(
                0x7f00_0000_0000,
                0x7f00_0000_2000,
                "rwxs",
                Some("/dev/shm/taskforest-demo"),
            )],
            permission_mutations: vec![VmaPermissionMutation {
                region: region(0x1000, 0x2000, "r-xp", Some("/opt/app/main")),
                previous_permissions: VmaPermissions {
                    readable: true,
                    writable: true,
                    executable: true,
                    shared: false,
                },
            }],
            released: vec![region(0x3000, 0x4000, "r--p", None)],
            complete: true,
        };
        let state = compared(diff);
        assert_eq!(vma_diff_summary(&state), "VMA snapshot diff: +1 · ~1 · -1");
        let rows = vma_diff_rows(&state);
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[0],
            "+ 0x7f0000000000-0x7f0000002000 rwxs /dev/shm/taskforest-demo"
        );
        assert_eq!(rows[1], "~ 0x1000-0x2000 rwxp → r-xp /opt/app/main");
        assert_eq!(rows[2], "- 0x3000-0x4000 r--p —");
    });
}

#[test]
fn vma_diff_summary_keeps_baseline_empty_and_partial_states_typed() {
    with_language(Language::En, || {
        let baseline = VmaSnapshotState::BaselineOnly;
        assert_eq!(
            vma_diff_summary(&baseline),
            format!(
                "{}: {}",
                t("proc_insights.vma_diff"),
                t("proc_insights.vma_diff_baseline")
            )
        );
        assert!(vma_diff_rows(&baseline).is_empty());

        let clean = compared(VmaSnapshotDiff {
            complete: true,
            ..VmaSnapshotDiff::default()
        });
        assert_eq!(
            vma_diff_summary(&clean),
            format!(
                "{}: {}",
                t("proc_insights.vma_diff"),
                t("proc_insights.vma_diff_no_changes")
            )
        );
        assert!(vma_diff_rows(&clean).is_empty());

        let partial = compared(VmaSnapshotDiff {
            released: vec![region(0x1000, 0x2000, "r-xp", None)],
            complete: false,
            ..VmaSnapshotDiff::default()
        });
        assert_eq!(
            vma_diff_summary(&partial),
            format!(
                "{}: +0 · ~0 · -1 · {}",
                t("proc_insights.vma_diff"),
                t("proc_insights.vma_diff_partial")
            )
        );
    });
}

#[test]
fn vma_diff_rows_bound_the_list_with_the_more_rows_marker() {
    with_language(Language::En, || {
        let added = (0..6_u64)
            .map(|index| {
                region(
                    0x1000 + index * 0x1000,
                    0x1800 + index * 0x1000,
                    "rw-p",
                    Some("[anon]"),
                )
            })
            .collect();
        let state = compared(VmaSnapshotDiff {
            added,
            complete: true,
            ..VmaSnapshotDiff::default()
        });
        let rows = vma_diff_rows(&state);
        assert_eq!(rows.len(), MAX_VMA_DIFF_ROWS + 1);
        assert_eq!(rows[MAX_VMA_DIFF_ROWS], more_rows_label(2));
        assert_eq!(
            vma_permission_code(VmaPermissions {
                readable: true,
                writable: false,
                executable: true,
                shared: false,
            }),
            "r-xp"
        );
    });
}
