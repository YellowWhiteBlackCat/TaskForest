use super::*;
use taskforest_core::LimitValue;
use taskforest_core::core::process_telemetry::ThreadWaitKind;
use taskforest_core::core::process_telemetry::{ProcessThreadInfo, ThreadState};

#[test]
fn format_open_files_saturation_variants() {
    assert_eq!(
        format_open_files_saturation(
            42,
            Some(LimitValue::Value(1024)),
            Some(LimitValue::Value(4096)),
            "∞",
        ),
        Some("42 / 1024 (4%) [max 4096]".to_string())
    );
    assert_eq!(
        format_open_files_saturation(
            512,
            Some(LimitValue::Value(1024)),
            Some(LimitValue::Value(1024)),
            "∞",
        ),
        Some("512 / 1024 (50%)".to_string())
    );
    assert_eq!(
        format_open_files_saturation(
            10,
            Some(LimitValue::Value(100)),
            Some(LimitValue::Unlimited),
            "Unlimited",
        ),
        Some("10 / 100 (10%) [max Unlimited]".to_string())
    );
    assert_eq!(
        format_open_files_saturation(
            10,
            Some(LimitValue::Unlimited),
            Some(LimitValue::Unlimited),
            "∞",
        ),
        Some("10 / ∞".to_string())
    );
    assert_eq!(format_open_files_saturation(10, None, None, "∞"), None);
}

#[test]
fn uninterruptible_ratio_uses_the_observed_inventory_and_keeps_real_zero() {
    let process = |pid: u32, name: &str, status: &str| {
        let mut process = ProcessItem::new(pid, name);
        process.status = status.to_owned();
        process
    };
    let processes = vec![
        process(1, "blocked-a", "D"),
        process(2, "sleeping", "S"),
        process(3, "running", "R"),
        process(4, "blocked-b", "D"),
    ];
    assert_eq!(uninterruptible_process_count(Some(&processes)), Some(2));
    assert_eq!(uninterruptible_process_ratio(Some(&processes)), Some(50.0));
    assert_eq!(
        uninterruptible_process_summary(Some(&processes)),
        Some(format!("{} 2 · 50.0%", t("proc.d_state")))
    );

    let healthy = vec![process(5, "sleeping", "S")];
    assert_eq!(uninterruptible_process_ratio(Some(&healthy)), Some(0.0));
    assert_eq!(
        uninterruptible_process_summary(Some(&healthy)),
        Some(format!("{} 0 · 0.0%", t("proc.d_state")))
    );
    assert_eq!(uninterruptible_process_ratio(Some(&[])), None);
    assert_eq!(uninterruptible_process_summary(None), None);
}

#[test]
fn zombie_thread_summary_counts_only_zombie_threads() {
    let thread = |tid: u32, state: ThreadState| ProcessThreadInfo {
        tid,
        comm: "worker".into(),
        state,
        cpu_time_secs: None,
        cpu_percent: None,
        wchan: None,
        run_queue_wait_ns: None,
        wait_kind: None,
        voluntary_context_switches: None,
        involuntary_context_switches: None,
    };
    assert_eq!(zombie_thread_summary(&[]), None, "empty fleet, no verdict");
    assert_eq!(
        zombie_thread_summary(&[
            thread(1, ThreadState::Sleep),
            thread(2, ThreadState::Stopped),
            thread(3, ThreadState::Dead),
        ]),
        None,
        "measured zero zombies yields no leak line"
    );
    assert_eq!(
        zombie_thread_summary(&[
            thread(1, ThreadState::Zombie),
            thread(2, ThreadState::Sleep),
            thread(3, ThreadState::Zombie),
        ])
        .as_deref(),
        Some(format!("{}: 2", t("proc_insights.zombie_threads")).as_str())
    );
}

#[test]
fn off_cpu_blocking_summary_breaks_down_by_wait_kind() {
    let thread = |tid: u32, wait_kind: Option<ThreadWaitKind>, ns: Option<u64>| ProcessThreadInfo {
        tid,
        comm: "worker".into(),
        state: ThreadState::Sleep,
        cpu_time_secs: None,
        cpu_percent: None,
        wchan: None,
        run_queue_wait_ns: ns,
        wait_kind,
        voluntary_context_switches: None,
        involuntary_context_switches: None,
    };
    assert_eq!(
        off_cpu_blocking_summary(&[thread(1, None, None)]),
        None,
        "unclassified waits yield no breakdown"
    );
    assert_eq!(
        off_cpu_blocking_summary(&[
            thread(1, Some(ThreadWaitKind::RunQueue), Some(2_500_000)),
            thread(2, Some(ThreadWaitKind::KernelLock), None),
            thread(3, Some(ThreadWaitKind::RunQueue), Some(1_500_000)),
        ])
        .as_deref(),
        Some(format!("{}: runq 2 · 4.0ms · lock 1", t("proc_insights.off_cpu")).as_str()),
        "runqueue waits sum their sampled durations; unsampled lock waits count only"
    );
}

#[test]
fn handle_leak_trend_shares_the_memory_trend_classifier() {
    let rising: Vec<f32> = (0..60).map(|index| (128 + index) as f32).collect();
    assert_eq!(
        handle_leak_trend_summary(&rising).as_deref(),
        Some(t("proc_insights.handle_trend_growing"))
    );
    let flat = vec![64.0; 60];
    assert_eq!(
        handle_leak_trend_summary(&flat).as_deref(),
        Some(t("proc_insights.handle_trend_stable"))
    );
    let falling: Vec<f32> = (0..60).map(|index| (256 - index) as f32).collect();
    assert_eq!(
        handle_leak_trend_summary(&falling).as_deref(),
        Some(t("proc_insights.handle_trend_shrinking"))
    );
    assert_eq!(
        handle_leak_trend_summary(&[128.0, 129.0]),
        None,
        "fewer than six samples yield no verdict"
    );
    assert_eq!(
        handle_leak_trend_summary(&[0.0; 60]),
        None,
        "a zero-based history has no relative trend"
    );
}

#[test]
fn memory_leak_trend_summary_classifies_long_term_direction() {
    use taskmanager_application::i18n::t;

    let rising: Vec<f32> = (0..60).map(|index| (256 + index) as f32 * 1024.0).collect();
    assert_eq!(
        memory_leak_trend_summary(&rising),
        Some(t("proc_insights.memory_trend_growing").to_owned())
    );
    let falling: Vec<f32> = (0..60).map(|index| (316 - index) as f32 * 1024.0).collect();
    assert_eq!(
        memory_leak_trend_summary(&falling),
        Some(t("proc_insights.memory_trend_shrinking").to_owned())
    );
    let flat = vec![1024.0; 60];
    assert_eq!(
        memory_leak_trend_summary(&flat),
        Some(t("proc_insights.memory_trend_stable").to_owned())
    );
    assert_eq!(memory_leak_trend_summary(&[1.0, 2.0, 3.0]), None);
    assert_eq!(memory_leak_trend_summary(&[]), None);
    let mut sparse = rising.clone();
    sparse[0] = f32::NAN;
    assert_eq!(
        memory_leak_trend_summary(&sparse),
        Some(t("proc_insights.memory_trend_growing").to_owned()),
        "non-finite samples are excluded, never classified"
    );
}

#[test]
fn memfd_seal_names_decode_known_bits_and_keep_unknown_hex() {
    assert_eq!(memfd_seal_names(0), "");
    assert_eq!(memfd_seal_names(0x1), "F_SEAL_WRITE");
    assert_eq!(
        memfd_seal_names(0x7),
        "F_SEAL_WRITE+F_SEAL_SHRINK+F_SEAL_GROW"
    );
    assert_eq!(
        memfd_seal_names(0xf),
        "F_SEAL_WRITE+F_SEAL_SHRINK+F_SEAL_GROW+F_SEAL_SEAL"
    );
    assert_eq!(
        memfd_seal_names(0x10),
        "0x10",
        "unknown bits stay visible as hex"
    );
}

#[test]
fn open_file_row_renders_decoded_memfd_seals() {
    let mut open = taskforest_core::core::process_telemetry::OpenFileEntry {
        fd: 11,
        kind: taskforest_core::core::process_telemetry::OpenFileKind::File,
        target: Some("/memfd:telemetry (deleted)".into()),
        deleted: true,
        seals: Some(0x5),
    };
    let row = format_open_file_row(&open, "unreadable");
    assert!(
        row.contains("F_SEAL_WRITE+F_SEAL_GROW"),
        "seal names decode onto the open-file row: {row}"
    );
    open.seals = Some(0);
    let row = format_open_file_row(&open, "unreadable");
    assert!(
        row.contains(&format!(
            "{} {}",
            t("proc_insights.seals"),
            t("proc_insights.seals_none")
        )),
        "a zero mask renders the honest none marker: {row}"
    );
}
