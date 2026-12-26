use super::*;
use taskforest_core::core::device_state::DeviceState;

fn stat_line(comm: &str, state: &str, utime: u64, stime: u64) -> String {
    // Fields after `)`: state(3) ppid(4) pgrp(5) session(6) tty_nr(7)
    // tpgid(8) flags(9) minflt(10) cminflt(11) majflt(12) cmajflt(13)
    // utime(14) stime(15). Fields 4..=13 are ten placeholder tokens,
    // giving utime tail-index 11 and stime tail-index 12.
    let middle = "1 2 3 4 5 6 7 8 9 10";
    format!("42 ({comm}) {state} {middle} {utime} {stime}")
}

/// Same as [`stat_line`] but with the full field tail through field 19
/// (nice), so the parser's nice field is exercised.
fn stat_line_with_nice(comm: &str, state: &str, utime: u64, stime: u64, nice: i16) -> String {
    // After stime (field 15) the tail carries cutime(16), cstime(17) and
    // priority(18) before nice at tail-index 16 (field 19).
    let middle = "1 2 3 4 5 6 7 8 9 10";
    format!("42 ({comm}) {state} {middle} {utime} {stime} 11 12 13 {nice}")
}

#[test]
fn parse_handles_spaced_comm_and_cpu_counters() {
    let parsed = parse_thread_stat(&stat_line("worker thread", "R", 1_200, 800))
        .expect("valid stat line parses");
    assert_eq!(parsed.comm, "worker thread");
    assert_eq!(parsed.state_char, 'R');
    assert_eq!(parsed.utime, 1_200);
    assert_eq!(parsed.stime, 800);
}

#[test]
fn parse_rejects_malformed_lines() {
    assert_eq!(parse_thread_stat("no parens here"), None);
    assert_eq!(parse_thread_stat("42 )reversed( S 1"), None);
    assert_eq!(parse_thread_stat("42 (comm) S"), None); // too few fields
    assert_eq!(
        parse_thread_stat("42 (comm) S 1 2 3 4 5 6 7 8 9 10 notanum 5"),
        None // non-numeric utime
    );
}

#[test]
fn cpu_seconds_use_proc_clk_tck_divisor() {
    // Real test of the parse + divisor math: feed a fixture /proc stat line
    // (utime field 14 + stime field 15 in clock ticks) through the parser
    // and assert cpu_seconds = (utime + stime) / PROC_CLK_TCK — the exact
    // computation `collect_threads_from_proc_dir` performs on a live thread.
    // No /proc dependency: this exercises the parse + the formula directly.
    let parsed =
        parse_thread_stat(&stat_line("worker", "R", 1_200, 800)).expect("valid stat line parses");
    let cpu_seconds = (parsed.utime + parsed.stime) as f64 / PROC_CLK_TCK as f64;
    // 1200 user + 800 kernel == 2000 ticks; at 100 ticks/s == 20.0 s.
    assert_eq!(parsed.utime, 1_200);
    assert_eq!(parsed.stime, 800);
    assert_eq!(cpu_seconds, 20.0);
    // The divisor is the documented _SC_CLK_TCK value on mainstream Linux.
    assert_eq!(PROC_CLK_TCK, 100);

    // Asymmetric case: 100 ticks user + 0 kernel == 1.0 s — pins the
    // boundary so a regression that drops utime or stime is caught.
    let idle = parse_thread_stat(&stat_line("idle", "S", 100, 0)).expect("valid stat line parses");
    assert_eq!((idle.utime + idle.stime) as f64 / PROC_CLK_TCK as f64, 1.0);
}

#[test]
fn thread_state_char_round_trips_canonical_letters() {
    assert_eq!(ThreadState::from_char('R'), ThreadState::Running);
    assert_eq!(ThreadState::from_char('S'), ThreadState::Sleep);
    assert_eq!(
        ThreadState::from_char('D'),
        ThreadState::UninterruptibleSleep
    );
    assert_eq!(ThreadState::from_char('Z'), ThreadState::Zombie);
    assert_eq!(ThreadState::from_char('I'), ThreadState::Idle);
    assert_eq!(ThreadState::from_char('q'), ThreadState::Other);
    assert_eq!(ThreadState::from_char('R').as_short_label(), "R");
    assert_eq!(ThreadState::from_char('q').as_short_label(), "?");
}

#[cfg(target_os = "linux")]
#[test]
fn collect_from_proc_dir_returns_sorted_threads_or_typed_state() {
    use std::path::PathBuf;

    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-threads-{}", std::process::id()));
    let task_dir: PathBuf = root.join("task");
    // 432 before 99 to prove ascending-tid sort.
    std::fs::create_dir_all(task_dir.join("432")).expect("create tid dir");
    std::fs::create_dir_all(task_dir.join("99")).expect("create tid dir");
    std::fs::write(
        task_dir.join("432").join("stat"),
        stat_line("worker", "R", 250, 50),
    )
    .expect("write tid stat");
    std::fs::write(
        task_dir.join("99").join("stat"),
        stat_line("main", "S", 10_000, 0),
    )
    .expect("write tid stat");
    std::fs::write(task_dir.join("99").join("wchan"), "futex_wait_queue_me\n")
        .expect("write wait channel");
    std::fs::write(task_dir.join("99").join("schedstat"), "100 2500000 1\n")
        .expect("write scheduler statistics");

    let facet = collect_threads_from_proc_dir(&root, 5_000);
    assert_eq!(facet.state, DeviceState::healthy(5_000));
    let tids: Vec<u32> = facet.threads.iter().map(|thread| thread.tid).collect();
    assert_eq!(tids, vec![99, 432]);
    assert_eq!(facet.threads[0].comm, "main");
    assert_eq!(facet.threads[0].state, ThreadState::Sleep);
    // 10000 ticks / 100 == 100.0 s
    assert_eq!(facet.threads[0].cpu_time_secs, Some(100.0));
    assert_eq!(facet.threads[0].cpu_percent, None);
    assert_eq!(facet.threads[0].run_queue_wait_ns, Some(2_500_000));
    assert_eq!(facet.threads[0].wait_kind, Some(ThreadWaitKind::KernelLock));
    assert_eq!(facet.threads[1].cpu_time_secs, Some(3.0));
    assert_eq!(facet.threads[1].cpu_percent, None);

    std::fs::remove_dir_all(&root).expect("remove fixture");
    let stale = collect_threads_from_proc_dir(&root, 6_000);
    assert_eq!(stale.state.status, DeviceStatus::Stale);
    assert!(stale.threads.is_empty());
}

#[test]
fn scheduler_wait_parser_rejects_missing_or_malformed_fields() {
    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-schedstat-{}", std::process::id()));
    std::fs::write(&root, "100 2500000 1\n").expect("write schedstat");
    assert_eq!(read_run_queue_wait_ns(&root), Some(2_500_000));
    std::fs::write(&root, "100 nope 1\n").expect("write malformed schedstat");
    assert_eq!(read_run_queue_wait_ns(&root), None);
    std::fs::remove_file(root).expect("remove schedstat fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn cpu_rate_is_warm_only_and_resets_on_process_identity_change() {
    use std::path::PathBuf;

    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-thread-rate-{}", std::process::id()));
    let task_dir: PathBuf = root.join("task/17");
    std::fs::create_dir_all(&task_dir).expect("create thread rate fixture");
    std::fs::write(task_dir.join("stat"), stat_line("worker", "R", 1_000, 0))
        .expect("write first thread stat");

    let identity = ProcessIdentity {
        pid: 42,
        start_token: 7,
    };
    let mut rates = ThreadCpuRateTracker::default();
    let clock_ticks = Ok(PROC_CLK_TCK);
    let first = collect_threads_with_cpu_rate(&root, identity, 1_000, &clock_ticks, &mut rates);
    assert_eq!(first.threads[0].cpu_percent, None);

    std::fs::write(task_dir.join("stat"), stat_line("worker", "R", 1_100, 0))
        .expect("write second thread stat");
    let warm = collect_threads_with_cpu_rate(&root, identity, 2_000, &clock_ticks, &mut rates);
    assert_eq!(warm.threads[0].cpu_percent, Some(100.0));

    let replacement = ProcessIdentity {
        pid: 42,
        start_token: 8,
    };
    let reused = collect_threads_with_cpu_rate(&root, replacement, 3_000, &clock_ticks, &mut rates);
    assert_eq!(reused.threads[0].cpu_percent, None);

    std::fs::write(task_dir.join("stat"), stat_line("worker", "R", 1_200, 0))
        .expect("write replacement thread stat");
    let replacement_warm =
        collect_threads_with_cpu_rate(&root, replacement, 4_000, &clock_ticks, &mut rates);
    assert_eq!(replacement_warm.threads[0].cpu_percent, Some(100.0));

    std::fs::write(task_dir.join("stat"), stat_line("worker", "R", 1_300, 0))
        .expect("write old-generation thread stat");
    let old_generation =
        collect_threads_with_cpu_rate(&root, identity, 5_000, &clock_ticks, &mut rates);
    assert_eq!(old_generation.threads[0].cpu_percent, None);

    let unavailable_clock = Err(FailureKind::TemporarilyUnavailable);
    let clock_gap =
        collect_threads_with_cpu_rate(&root, identity, 6_000, &unavailable_clock, &mut rates);
    assert_eq!(clock_gap.threads[0].cpu_percent, None);

    std::fs::write(task_dir.join("stat"), stat_line("worker", "R", 1_400, 0))
        .expect("write post-gap thread stat");
    let after_clock_gap =
        collect_threads_with_cpu_rate(&root, identity, 7_000, &clock_ticks, &mut rates);
    assert_eq!(after_clock_gap.threads[0].cpu_percent, None);

    std::fs::remove_dir_all(&root).expect("remove thread rate fixture");
}

#[test]
fn read_context_switches_parses_status_counters() {
    let root = crate::test_support::repo_temp_dir().join("taskforest-ctx-switches");
    std::fs::create_dir_all(&root).expect("create ctx-switch fixture dir");
    let status = root.join("status");
    std::fs::write(
        &status,
        "Name:\tworker\nvoluntary_ctxt_switches:\t1234\nnonvoluntary_ctxt_switches:\t56\n",
    )
    .expect("write status fixture");
    assert_eq!(read_context_switches(&status), (Some(1234), Some(56)));

    std::fs::write(&status, "Name:\tworker\n").expect("rewrite sparse status");
    assert_eq!(
        read_context_switches(&status),
        (None, None),
        "absent counters stay typed absences, never fabricated zeroes"
    );
    assert_eq!(
        read_context_switches(&root.join("missing")),
        (None, None),
        "a missing status file yields typed absences"
    );
    std::fs::remove_dir_all(&root).expect("remove ctx-switch fixture");
}

#[test]
fn parse_thread_stat_reads_the_nice_field() {
    let parsed = parse_thread_stat(&stat_line_with_nice("worker", "R", 1_200, 800, -4))
        .expect("valid stat line parses");
    assert_eq!(parsed.nice, Some(-4));
    let missing =
        parse_thread_stat(&stat_line("worker", "R", 1_200, 800)).expect("valid stat line parses");
    assert_eq!(
        missing.nice, None,
        "a stat tail without field 19 leaves nice absent, never defaulted"
    );
    let clamped = parse_thread_stat(&stat_line_with_nice("worker", "R", 1_200, 800, 19))
        .expect("valid stat line parses");
    assert_eq!(clamped.nice, Some(19));
}

#[test]
fn read_cpu_affinity_parses_the_allowed_list() {
    use taskforest_core::CpuAffinityList;

    let root = crate::test_support::repo_temp_dir().join("taskforest-affinity");
    std::fs::create_dir_all(&root).expect("create affinity fixture dir");
    let status = root.join("status");
    std::fs::write(
        &status,
        "Name:\tworker\nCpus_allowed_list:\t0-3,7,9-10\nvoluntary_ctxt_switches:\t1\n",
    )
    .expect("write status fixture");
    let affinity = read_cpu_affinity(&status).expect("affinity parses");
    assert_eq!(affinity.cores, vec![0, 1, 2, 3, 7, 9, 10]);
    assert_eq!(affinity.range_text(), "0-3,7,9-10");

    std::fs::write(&status, "Name:\tworker\n").expect("rewrite sparse status");
    assert_eq!(
        read_cpu_affinity(&status),
        None,
        "an absent list line yields no affinity, never an unrestricted set"
    );
    std::fs::write(&status, "Name:\tworker\nCpus_allowed_list:\tnot-a-list\n")
        .expect("rewrite malformed status");
    assert_eq!(read_cpu_affinity(&status), None);
    assert_eq!(
        read_cpu_affinity(&root.join("missing")),
        None,
        "a missing status file yields no affinity"
    );
    assert_eq!(
        CpuAffinityList::parse(""),
        None,
        "empty lists are absent, not an empty core set"
    );
    std::fs::remove_dir_all(&root).expect("remove affinity fixture");
}

#[test]
fn read_futex_wait_parses_a_blocked_futex_syscall() {
    use taskforest_core::FutexWaitParameters;

    let root = crate::test_support::repo_temp_dir().join("taskforest-futex-wait");
    std::fs::create_dir_all(&root).expect("create futex fixture dir");
    let syscall_file = root.join("syscall");
    let Some(futex_syscall) = FUTEX_SYSCALL else {
        // No known futex syscall number on this target: the read stays absent.
        assert_eq!(read_futex_wait(&syscall_file), None);
        std::fs::remove_dir_all(&root).expect("remove futex fixture");
        return;
    };
    std::fs::write(
        &syscall_file,
        format!(
            "{futex_syscall} 0x7fd13eefe700 0x189 0x0 0x0 0x0 0xffffffff 0x7fd13eefe5f8 0x7fd13f8b45c2\n"
        ),
    )
    .expect("write futex syscall fixture");
    assert_eq!(
        read_futex_wait(&syscall_file),
        Some(FutexWaitParameters {
            uaddr: 0x7fd1_3eef_e700,
            op: 0x189,
            value: 0,
        })
    );

    std::fs::write(&syscall_file, "running\n").expect("write running marker");
    assert_eq!(
        read_futex_wait(&syscall_file),
        None,
        "a running thread has no blocked futex parameters"
    );
    std::fs::write(
        &syscall_file,
        format!("{futex_syscall} 0x7fd13eefe700 0x1 0x1 0x0 0x0 0x0 0x0 0x0\n"),
    )
    .expect("write futex wake line");
    assert_eq!(
        read_futex_wait(&syscall_file),
        None,
        "a FUTEX_WAKE is not a wait"
    );
    assert_eq!(
        read_futex_wait(&root.join("missing")),
        None,
        "a missing syscall file yields no parameters"
    );
    std::fs::remove_dir_all(&root).expect("remove futex fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn read_static_tls_sizing_reads_pt_tls_from_the_executable_elf() {
    let root = crate::test_support::repo_temp_dir().join("taskforest-tls-elf");
    std::fs::create_dir_all(&root).expect("create tls fixture dir");
    let elf = root.join("exe-fixture");
    let mut bytes = vec![0u8; 64 + 56];
    bytes[..4].copy_from_slice(b"\x7fELF");
    bytes[4] = 2; // ELFCLASS64
    bytes[5] = 1; // ELFDATA2LSB
    bytes[32..40].copy_from_slice(&64_u64.to_le_bytes()); // e_phoff
    bytes[54..56].copy_from_slice(&56_u16.to_le_bytes()); // e_phentsize
    bytes[56..58].copy_from_slice(&1_u16.to_le_bytes()); // e_phnum
    bytes[64..68].copy_from_slice(&7_u32.to_le_bytes()); // PT_TLS
    bytes[64 + 32..64 + 40].copy_from_slice(&16_u64.to_le_bytes()); // p_filesz
    bytes[64 + 40..64 + 48].copy_from_slice(&48_u64.to_le_bytes()); // p_memsz
    bytes[64 + 48..64 + 56].copy_from_slice(&16_u64.to_le_bytes()); // p_align
    std::fs::write(&elf, &bytes).expect("write elf fixture");
    assert_eq!(
        read_elf_tls_from_path(&elf),
        Some(ThreadLocalStorageSizing {
            static_block_bytes: Some(48),
            initialized_bytes: Some(16),
            align_bytes: Some(16),
        })
    );

    // The procfs `exe` link resolves to the same executable, including with a
    // ` (deleted)` suffix on the target.
    let proc_dir = root.join("proc/42");
    std::fs::create_dir_all(&proc_dir).expect("create proc fixture dir");
    std::os::unix::fs::symlink(&elf, proc_dir.join("exe")).expect("link exe");
    assert_eq!(
        read_static_tls_sizing(&proc_dir),
        Some(ThreadLocalStorageSizing {
            static_block_bytes: Some(48),
            initialized_bytes: Some(16),
            align_bytes: Some(16),
        })
    );

    // A non-ELF script or a missing executable yields no sizing.
    let script = root.join("script.sh");
    std::fs::write(&script, "#!/bin/sh\necho hi\n").expect("write script fixture");
    assert_eq!(read_elf_tls_from_path(&script), None);
    assert_eq!(read_elf_tls_from_path(&root.join("missing")), None);
    assert_eq!(read_static_tls_sizing(&root.join("missing-proc")), None);
    std::fs::remove_dir_all(&root).expect("remove tls fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn thread_churn_diffs_consecutive_topology_frames() {
    use taskforest_core::ThreadChurn;

    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-thread-churn-{}", std::process::id()));
    let task = root.join("task");
    std::fs::create_dir_all(task.join("17")).expect("create thread dir");
    std::fs::write(task.join("17/stat"), stat_line("main", "S", 100, 0)).expect("write stat");

    let identity = ProcessIdentity {
        pid: 42,
        start_token: 7,
    };
    let mut rates = ThreadCpuRateTracker::default();
    let clock_ticks = Ok(PROC_CLK_TCK);

    // The first frame establishes the baseline; it has no previous frame and
    // must not claim zero churn as an observation.
    let first = collect_threads_with_cpu_rate(&root, identity, 1_000, &clock_ticks, &mut rates);
    assert_eq!(first.churn, None);

    // A new thread appears.
    std::fs::create_dir_all(task.join("18")).expect("create spawned thread dir");
    std::fs::write(task.join("18/stat"), stat_line("worker", "R", 10, 0)).expect("write stat");
    let second = collect_threads_with_cpu_rate(&root, identity, 2_000, &clock_ticks, &mut rates);
    assert_eq!(
        second.churn,
        Some(ThreadChurn {
            spawned: 1,
            exited: 0
        })
    );

    // A previously observed thread disappears.
    std::fs::remove_dir_all(task.join("17")).expect("remove exited thread dir");
    let third = collect_threads_with_cpu_rate(&root, identity, 3_000, &clock_ticks, &mut rates);
    assert_eq!(
        third.churn,
        Some(ThreadChurn {
            spawned: 0,
            exited: 1
        })
    );

    // A stable frame is a real zero-churn observation.
    let stable = collect_threads_with_cpu_rate(&root, identity, 4_000, &clock_ticks, &mut rates);
    let churn = stable
        .churn
        .expect("stable frame carries a churn observation");
    assert_eq!(churn.spawned, 0);
    assert_eq!(churn.exited, 0);
    assert_eq!(churn.total(), 0);

    // A reused PID with a new start token refreshes the baseline instead of
    // inheriting the previous process's thread set.
    let replacement = ProcessIdentity {
        pid: 42,
        start_token: 8,
    };
    let reused = collect_threads_with_cpu_rate(&root, replacement, 5_000, &clock_ticks, &mut rates);
    assert_eq!(reused.churn, None);

    std::fs::remove_dir_all(&root).expect("remove thread churn fixture");
}

#[test]
fn read_active_timer_count_counts_timer_entries_and_keeps_absence_typed() {
    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-thread-timers-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create timer fixture");
    assert_eq!(
        read_active_timer_count(&root),
        None,
        "a missing /proc/<pid>/timers stays typed absent"
    );
    std::fs::write(root.join("timers"), "").expect("write empty timers file");
    assert_eq!(read_active_timer_count(&root), Some(0));
    std::fs::write(
        root.join("timers"),
        "ID: 0\nsignal: 0/0\nnotify: none/pid.1\nClockID: 0\n\
         ID: 1\nsignal: 0/0\nnotify: signal/2\nClockID: 1\n",
    )
    .expect("write timer entries");
    assert_eq!(read_active_timer_count(&root), Some(2));
    std::fs::remove_dir_all(&root).expect("remove timer fixture");
}

#[test]
fn wakeup_frequency_tracks_voluntary_switch_deltas_and_resets_on_gaps() {
    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-thread-wakeups-{}", std::process::id()));
    let task_dir = root.join("task/17");
    std::fs::create_dir_all(&task_dir).expect("create wakeup fixture");
    std::fs::write(task_dir.join("stat"), stat_line("worker", "S", 100, 0)).expect("write stat");
    std::fs::write(
        task_dir.join("status"),
        "voluntary_ctxt_switches:\t100\nnonvoluntary_ctxt_switches:\t5\n",
    )
    .expect("write status");
    std::fs::write(root.join("timers"), "ID: 0\nClockID: 0\n").expect("write timers");

    let identity = ProcessIdentity {
        pid: 42,
        start_token: 7,
    };
    let mut rates = ThreadCpuRateTracker::default();
    let clock_ticks = Ok(PROC_CLK_TCK);
    let first = collect_threads_with_cpu_rate(&root, identity, 1_000, &clock_ticks, &mut rates);
    let frequency = first
        .wakeup_frequency
        .expect("timers keep the fact observed");
    assert_eq!(frequency.wakeups_per_second, None);
    assert_eq!(frequency.sampled_threads, 0);
    assert_eq!(frequency.active_timers, Some(1));

    std::fs::write(task_dir.join("stat"), stat_line("worker", "S", 200, 0)).expect("write stat");
    std::fs::write(
        task_dir.join("status"),
        "voluntary_ctxt_switches:\t120\nnonvoluntary_ctxt_switches:\t5\n",
    )
    .expect("write status");
    let warm = collect_threads_with_cpu_rate(&root, identity, 2_000, &clock_ticks, &mut rates);
    let frequency = warm
        .wakeup_frequency
        .expect("warm sample carries a frequency");
    assert_eq!(frequency.wakeups_per_second, Some(20.0));
    assert_eq!(frequency.sampled_threads, 1);
    assert_eq!(frequency.active_timers, Some(1));

    std::fs::write(
        task_dir.join("status"),
        "voluntary_ctxt_switches:\t90\nnonvoluntary_ctxt_switches:\t5\n",
    )
    .expect("write regressed status");
    let regressed = collect_threads_with_cpu_rate(&root, identity, 3_000, &clock_ticks, &mut rates);
    let frequency = regressed.wakeup_frequency.expect("timers remain observed");
    assert_eq!(frequency.wakeups_per_second, None);
    assert_eq!(frequency.sampled_threads, 0);

    let replacement = ProcessIdentity {
        pid: 42,
        start_token: 8,
    };
    let reused = collect_threads_with_cpu_rate(&root, replacement, 4_000, &clock_ticks, &mut rates);
    let frequency = reused.wakeup_frequency.expect("timers remain observed");
    assert_eq!(frequency.wakeups_per_second, None);
    assert_eq!(frequency.sampled_threads, 0);
    std::fs::remove_dir_all(&root).expect("remove wakeup fixture");
}

#[test]
#[ignore = "host-dependent: reads the live /proc/self timer table"]
fn live_process_threads_report_timer_count() {
    let threads = collect_threads_from_proc_dir(Path::new("/proc/self"), 1_000);
    assert_eq!(
        threads.state.status,
        taskforest_core::core::device_state::DeviceStatus::Healthy
    );
    let frequency = threads
        .wakeup_frequency
        .expect("live procfs exposes the timer table");
    assert!(frequency.active_timers.is_some());
    eprintln!(
        "live process wakeup telemetry: timers={:?}, threads={}",
        frequency.active_timers,
        threads.threads.len()
    );
}

#[test]
#[ignore = "host-dependent: reads the live /proc/self task syscall table"]
fn live_contended_mutex_feeds_mutex_contention_tracker() {
    use std::sync::{Arc, Mutex};
    use taskforest_core::core::device_state::DeviceStatus;
    use taskforest_core::core::process_telemetry::{MutexContentionTracker, ProcessIdentity};

    let lock = Arc::new(Mutex::new(()));
    let guard = lock.lock().expect("main owns fixture lock");
    let waiter_lock = Arc::clone(&lock);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let waiter = std::thread::spawn(move || {
        let _ = ready_tx.send(());
        let _held = waiter_lock.lock().expect("waiter blocks on fixture lock");
    });
    ready_rx.recv().expect("waiter started");

    let mut first = collect_threads_from_proc_dir(Path::new("/proc/self"), 1_000);
    for _ in 0..100 {
        if first
            .threads
            .iter()
            .any(|thread| thread.futex_wait.is_some())
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        first = collect_threads_from_proc_dir(Path::new("/proc/self"), 1_000);
    }
    assert_eq!(first.state.status, DeviceStatus::Healthy);
    assert!(
        first
            .threads
            .iter()
            .any(|thread| thread.futex_wait.is_some()),
        "live waiter enters a futex wait: {:?}",
        first.threads
    );

    let second = collect_threads_from_proc_dir(Path::new("/proc/self"), 1_100);
    let identity = ProcessIdentity {
        pid: std::process::id(),
        start_token: 1,
    };
    let mut tracker = MutexContentionTracker::default();
    let baseline = tracker
        .observe(identity, &first)
        .expect("live baseline projects");
    assert_eq!(baseline.sampled_intervals, 0);
    assert!(!baseline.is_empty());
    let compared = tracker
        .observe(identity, &second)
        .expect("live second sample projects");
    assert_eq!(compared.sampled_intervals, 1);
    assert!(
        compared
            .entries
            .iter()
            .any(|entry| entry.sampled_wait_ms == 100 && entry.active_waiters >= 1),
        "live waiter accumulates the sampled interval: {compared:?}"
    );

    drop(guard);
    waiter.join().expect("waiter releases after guard drop");
}

/// `read_elf_tls_from_path` rejects each malformed ELF header boundary
/// independently. Every guard in the magic/class/data chain and the
/// `entry_size`/`entry_count` range guards is driven on the side that must
/// reject, so a mutation of any single guard is observable even when an
/// earlier guard would short-circuit.
#[cfg(target_os = "linux")]
#[test]
fn read_elf_tls_rejects_each_header_boundary_independently() {
    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskforest-tls-bounds-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create tls bounds fixture dir");

    // Valid magic but a wrong class byte: the class guard must reject.
    let mut wrong_class = vec![0u8; 64];
    wrong_class[..4].copy_from_slice(b"\x7fELF");
    wrong_class[4] = 1;
    wrong_class[5] = 1;
    let path = root.join("wrong-class");
    std::fs::write(&path, &wrong_class).expect("write wrong-class fixture");
    assert_eq!(read_elf_tls_from_path(&path), None);

    // Valid magic and class but a wrong data-encoding byte: the data guard
    // must reject.
    let mut wrong_data = vec![0u8; 64];
    wrong_data[..4].copy_from_slice(b"\x7fELF");
    wrong_data[4] = 2;
    wrong_data[5] = 2;
    let path = root.join("wrong-data");
    std::fs::write(&path, &wrong_data).expect("write wrong-data fixture");
    assert_eq!(read_elf_tls_from_path(&path), None);

    // Entry size below the minimum: the range guard must reject.
    let mut small_entry = vec![0u8; 64 + 56];
    small_entry[..4].copy_from_slice(b"\x7fELF");
    small_entry[4] = 2;
    small_entry[5] = 1;
    small_entry[32..40].copy_from_slice(&64_u64.to_le_bytes());
    small_entry[54..56].copy_from_slice(&55_u16.to_le_bytes());
    small_entry[56..58].copy_from_slice(&1_u16.to_le_bytes());
    let path = root.join("small-entry");
    std::fs::write(&path, &small_entry).expect("write small-entry fixture");
    assert_eq!(read_elf_tls_from_path(&path), None);

    // Entry size above the maximum: the range guard must reject.
    let mut large_entry = vec![0u8; 64 + 4_096];
    large_entry[..4].copy_from_slice(b"\x7fELF");
    large_entry[4] = 2;
    large_entry[5] = 1;
    large_entry[32..40].copy_from_slice(&64_u64.to_le_bytes());
    large_entry[54..56].copy_from_slice(&1_025_u16.to_le_bytes());
    large_entry[56..58].copy_from_slice(&1_u16.to_le_bytes());
    let path = root.join("large-entry");
    std::fs::write(&path, &large_entry).expect("write large-entry fixture");
    assert_eq!(read_elf_tls_from_path(&path), None);

    // Entry count of zero: the guard must reject.
    let mut zero_count = vec![0u8; 64];
    zero_count[..4].copy_from_slice(b"\x7fELF");
    zero_count[4] = 2;
    zero_count[5] = 1;
    zero_count[32..40].copy_from_slice(&64_u64.to_le_bytes());
    zero_count[54..56].copy_from_slice(&56_u16.to_le_bytes());
    zero_count[56..58].copy_from_slice(&0_u16.to_le_bytes());
    let path = root.join("zero-count");
    std::fs::write(&path, &zero_count).expect("write zero-count fixture");
    assert_eq!(read_elf_tls_from_path(&path), None);

    // Entry count above the maximum: the guard must reject.
    let mut huge_count = vec![0u8; 64];
    huge_count[..4].copy_from_slice(b"\x7fELF");
    huge_count[4] = 2;
    huge_count[5] = 1;
    huge_count[32..40].copy_from_slice(&64_u64.to_le_bytes());
    huge_count[54..56].copy_from_slice(&56_u16.to_le_bytes());
    huge_count[56..58].copy_from_slice(&4_097_u16.to_le_bytes());
    let path = root.join("huge-count");
    std::fs::write(&path, &huge_count).expect("write huge-count fixture");
    assert_eq!(read_elf_tls_from_path(&path), None);

    // A truncated header shorter than 64 bytes: the `read_exact` guard rejects.
    let short = root.join("short-header");
    std::fs::write(&short, b"\x7fELF\x00").expect("write short fixture");
    assert_eq!(read_elf_tls_from_path(&short), None);

    // A non-existent path yields `None`, never a fabricated sizing.
    assert_eq!(read_elf_tls_from_path(&root.join("missing")), None);

    std::fs::remove_dir_all(&root).expect("remove tls bounds fixture");
}
