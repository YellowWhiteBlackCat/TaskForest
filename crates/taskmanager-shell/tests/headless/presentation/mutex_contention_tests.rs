use super::*;
use taskforest_core::core::process_telemetry::{MutexContentionEntry, MutexContentionProjection};
use taskmanager_application::i18n::{Language, t, with_language};

#[test]
fn mutex_contention_summary_renders_bounded_ranked_entries() {
    with_language(Language::En, || {
        let projection = MutexContentionProjection {
            sampled_intervals: 3,
            entries: vec![
                MutexContentionEntry {
                    uaddr: 0x7f5c_0a32_e400,
                    sampled_wait_ms: 30_000,
                    longest_wait_ms: 22_500,
                    active_waiters: 2,
                },
                MutexContentionEntry {
                    uaddr: 0x55d0_0010,
                    sampled_wait_ms: 1_250,
                    longest_wait_ms: 1_250,
                    active_waiters: 1,
                },
            ],
        };
        let summary = mutex_contention_summary(&projection).expect("contention renders");
        assert!(summary.starts_with("Mutex contention: "), "{summary}");
        assert!(
            summary.contains("0x7f5c0a32e400 30.0 s sampled · longest 22.5 s · 2 waiting"),
            "{summary}"
        );
        assert!(
            summary.contains("0x55d00010 1.2 s sampled · longest 1.2 s · 1 waiting"),
            "{summary}"
        );
        assert!(summary.find("0x7f5c0a32e400") < summary.find("0x55d00010"));
    });
}

#[test]
fn mutex_contention_summary_keeps_baseline_and_empty_states_honest() {
    with_language(Language::En, || {
        let empty = MutexContentionProjection::default();
        assert_eq!(mutex_contention_summary(&empty), None);

        let baseline = MutexContentionProjection {
            sampled_intervals: 0,
            entries: vec![MutexContentionEntry {
                uaddr: 0x1000,
                sampled_wait_ms: 0,
                longest_wait_ms: 0,
                active_waiters: 2,
            }],
        };
        let summary = mutex_contention_summary(&baseline).expect("baseline renders");
        assert_eq!(
            summary,
            format!(
                "{}: {} · 2 {}",
                t("proc_insights.mutex_profiler"),
                t("proc_insights.mutex_sampling"),
                t("proc_insights.futex_waiting")
            )
        );
    });
}

#[test]
fn mutex_contention_summary_marks_hidden_entries() {
    with_language(Language::En, || {
        let entries = (0..6_u64)
            .map(|index| MutexContentionEntry {
                uaddr: 0x1000 + index * 0x100,
                sampled_wait_ms: 5_000,
                longest_wait_ms: 1_000,
                active_waiters: 1,
            })
            .collect();
        let projection = MutexContentionProjection {
            sampled_intervals: 1,
            entries,
        };
        let summary = mutex_contention_summary(&projection).expect("summary");
        assert!(summary.contains(&more_rows_label(2)), "{summary}");
        assert_eq!(
            summary.matches("sampled ·").count(),
            MAX_DISPLAYED_MUTEX_CONTENTION
        );
    });
}
