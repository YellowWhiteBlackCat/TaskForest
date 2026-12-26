use super::*;
use taskforest_core::core::metrics::{PosixSemaphoreConsumers, SemaphoreInventory, SysvShmSegment};
use taskmanager_application::i18n::{Language, with_language};

fn segment(id: i64, key: i64, attached_count: u64, size_bytes: u64) -> SysvShmSegment {
    SysvShmSegment {
        id,
        key,
        perms: 0o600,
        size_bytes,
        creator_pid: Some(4242),
        last_pid: Some(4242),
        attached_count,
    }
}

fn inventory(consumers: Option<Vec<PosixSemaphoreConsumers>>) -> SemaphoreInventory {
    SemaphoreInventory {
        sysv: Vec::new(),
        posix_names: vec!["guard".into()],
        posix_consumers: consumers,
    }
}

#[test]
fn orphan_ipc_summary_and_rows_render_observed_candidates() {
    with_language(Language::En, || {
        let segments = vec![
            segment(327_682, 0, 0, 1024 * 1024),
            segment(327_681, 0x1234, 2, 4 * 1024 * 1024),
        ];
        let semaphores = inventory(Some(Vec::new()));
        assert_eq!(
            orphan_ipc_reclamation_summary(&segments, &semaphores).as_deref(),
            Some("2 candidates · 1.0 MiB reclaimable")
        );
        assert_eq!(
            orphan_ipc_reclamation_rows(&segments, &semaphores),
            vec![
                (
                    "sysv shm 327682".to_owned(),
                    "key 0 · 1.0 MiB · unattached".to_owned()
                ),
                ("posix sem guard".to_owned(), "zero consumers".to_owned()),
            ]
        );
    });
}

#[test]
fn orphan_ipc_stays_absent_without_observed_candidates() {
    with_language(Language::En, || {
        let segments = vec![segment(1, 1, 1, 1024)];
        let unobserved = inventory(None);
        assert_eq!(orphan_ipc_reclamation_summary(&segments, &unobserved), None);
        assert!(orphan_ipc_reclamation_rows(&segments, &unobserved).is_empty());

        let consumed = inventory(Some(vec![PosixSemaphoreConsumers {
            name: "guard".into(),
            pids: vec![7],
        }]));
        assert_eq!(orphan_ipc_reclamation_summary(&segments, &consumed), None);
    });
}

#[test]
fn orphan_ipc_summary_follows_the_active_language() {
    let segments = vec![segment(9, 0, 0, 2 * 1024 * 1024)];
    let semaphores = SemaphoreInventory {
        sysv: Vec::new(),
        posix_names: Vec::new(),
        posix_consumers: Some(Vec::new()),
    };
    with_language(Language::Zh, || {
        assert_eq!(
            orphan_ipc_reclamation_summary(&segments, &semaphores).as_deref(),
            Some("1 项 · 2.0 MiB 可回收")
        );
        assert_eq!(
            orphan_ipc_reclamation_rows(&segments, &semaphores),
            vec![(
                "sysv shm 9".to_owned(),
                "key 0 · 2.0 MiB · 未连接".to_owned()
            )]
        );
    });
}

#[test]
fn orphan_ipc_rows_are_bounded_with_more_marker() {
    with_language(Language::En, || {
        let segments: Vec<SysvShmSegment> = (0..(MAX_DISPLAYED_ORPHAN_IPC as i64 + 2))
            .map(|index| segment(index + 1, index, 0, 64))
            .collect();
        let rows = orphan_ipc_reclamation_rows(&segments, &inventory(Some(Vec::new())));
        assert_eq!(rows.len(), MAX_DISPLAYED_ORPHAN_IPC + 1);
        assert_eq!(
            rows.last(),
            Some(&("More".to_owned(), "… 3 more".to_owned()))
        );
    });
}
