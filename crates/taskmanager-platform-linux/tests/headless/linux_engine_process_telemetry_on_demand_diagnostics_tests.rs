//! Fixture behavior tests for the Linux on-demand diagnostics seam (DIAG-0902).

use super::*;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use taskforest_core::core::on_demand_diagnostics::{
    DiagnosticPlatform, SamplingLimits, SamplingRequest, SamplingStatus,
    core_dump_platform_support, sampling_platform_support,
};
use taskforest_core::core::process::identity::ProcessLiveKey;

fn key(pid: u32, start_token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, start_token).expect("non-zero identity")
}

fn sampling_request(target: ProcessLiveKey, limits: SamplingLimits) -> SamplingRequest {
    SamplingRequest {
        target,
        limits,
        cancel_after_ms: None,
    }
}

fn stat_line(comm: &str, state: &str, starttime: u64) -> String {
    format!("42 ({comm}) {state} 1 2 3 4 5 6 7 8 9 10 100 50 0 0 20 0 1 0 {starttime}")
}

fn fixture_root(name: &str) -> PathBuf {
    let root = crate::test_support::repo_temp_dir().join(format!("on-demand-{name}"));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create fixture root");
    root
}

fn write_proc_fixture(root: &Path, pid: u32, start_token: u64, tids: &[(u32, &str, &str)]) {
    let proc_dir = root.join(pid.to_string());
    fs::create_dir_all(proc_dir.join("task")).expect("create task dir");
    fs::write(proc_dir.join("stat"), stat_line("proc", "S", start_token)).expect("write proc stat");
    for (tid, comm, state) in tids {
        let tid_dir = proc_dir.join("task").join(tid.to_string());
        fs::create_dir_all(&tid_dir).expect("create tid dir");
        fs::write(tid_dir.join("stat"), stat_line(comm, state, start_token))
            .expect("write tid stat");
        fs::write(tid_dir.join("wchan"), "futex_wait_queue_me\n").expect("write wchan");
        fs::write(
            tid_dir.join("stack"),
            "[<0>] futex_wait_queue_me+0x1c/0x30\n[<0>] do_futex+0x10/0x20\n",
        )
        .expect("write stack");
    }
}

#[test]
fn wchan_and_stack_parsers_bound_text_and_fold_errors() {
    assert_eq!(parse_wchan_symbol("0\n"), None);
    assert_eq!(parse_wchan_symbol(" \n"), None);
    assert_eq!(
        parse_wchan_symbol("  futex_wait_queue_me \n"),
        Some("futex_wait_queue_me".to_owned())
    );
    assert_eq!(parse_wchan_symbol("a\u{0}b\n"), Some("a b".to_owned()));
    let long_symbol = "x".repeat(MAX_WCHAN_SYMBOL_CHARS + 10);
    assert_eq!(
        parse_wchan_symbol(&long_symbol)
            .expect("long symbol")
            .chars()
            .count(),
        MAX_WCHAN_SYMBOL_CHARS
    );

    let stack_text = "[<0>] a+0x1/0x2\n\n[<0>] b+0x1/0x2\n[<0>] c+0x1/0x2\n";
    let bounded = parse_thread_stack_text(stack_text, 2, 1024);
    assert_eq!(bounded.state, DiagnosticEvidenceState::Observed);
    assert_eq!(bounded.frames.len(), 2);
    assert_eq!(bounded.frames[0], "[<0>] a+0x1/0x2");
    assert_eq!(bounded.truncated_frames, 1);
    assert!(bounded.truncated_bytes > 0);
    assert!(bounded.truncated_frames > 0);

    let byte_limited = parse_thread_stack_text(stack_text, 10, 20);
    assert_eq!(byte_limited.frames.len(), 1);
    assert!(byte_limited.truncated_frames >= 2);
    assert!(byte_limited.truncated_bytes > 0);

    let empty = parse_thread_stack_text("\n \n", 8, 64);
    assert_eq!(empty.state, DiagnosticEvidenceState::Observed);
    assert!(empty.frames.is_empty());
    assert_eq!(empty.truncated_frames, 0);
    assert_eq!(empty.truncated_bytes, 0);

    let long_frame = format!("[<0>] {}", "a".repeat(MAX_SAMPLING_STACK_FRAME_CHARS + 20));
    let capped = parse_thread_stack_text(&long_frame, 8, 4096);
    assert_eq!(capped.frames.len(), 1);
    assert_eq!(
        capped.frames[0].chars().count(),
        MAX_SAMPLING_STACK_FRAME_CHARS
    );
    assert!(capped.truncated_bytes > 0);

    let denied = parse_thread_stack_result(Err(io::ErrorKind::PermissionDenied), 8, 64);
    assert_eq!(denied.state, DiagnosticEvidenceState::PermissionDenied);
    assert!(denied.frames.is_empty());
    assert_eq!(
        parse_thread_stack_result(Err(io::ErrorKind::NotFound), 8, 64).state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(
        parse_thread_stack_result(Err(io::ErrorKind::Unsupported), 8, 64).state,
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        parse_thread_stack_result(Err(io::ErrorKind::TimedOut), 8, 64).state,
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert_eq!(
        on_demand_state_for_error_kind(io::ErrorKind::PermissionDenied),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        on_demand_state_for_error_kind(io::ErrorKind::NotFound),
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(
        on_demand_state_for_error_kind(io::ErrorKind::Unsupported),
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        on_demand_state_for_error_kind(io::ErrorKind::Other),
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert_eq!(
        on_demand_state_for_io_error(&io::Error::from(io::ErrorKind::PermissionDenied)),
        DiagnosticEvidenceState::PermissionDenied
    );
}

#[test]
fn thread_sample_parser_preserves_wait_and_stack_states() {
    let limits = SamplingLimits::default();
    let sample = parse_on_demand_thread_sample(
        43,
        &stat_line("disk worker", "D", 77),
        Ok("0\n"),
        Ok("[<0>] io_schedule+0x1/0x2\n"),
        limits,
    )
    .expect("thread parses");
    assert_eq!(sample.tid, 43);
    assert_eq!(sample.comm, "disk worker");
    assert_eq!(sample.state, ThreadState::UninterruptibleSleep);
    assert_eq!(sample.wchan, None);
    assert_eq!(sample.wchan_state, DiagnosticEvidenceState::Observed);
    assert_eq!(sample.wait_kind, Some(ThreadWaitKind::UninterruptibleIo));
    assert_eq!(sample.stack.state, DiagnosticEvidenceState::Observed);
    assert_eq!(sample.stack.frames.len(), 1);

    let denied_stack = parse_on_demand_thread_sample(
        44,
        &stat_line("lock worker", "S", 77),
        Ok("futex_wait_queue_me\n"),
        Err(io::ErrorKind::PermissionDenied),
        limits,
    )
    .expect("thread parses with denied stack");
    assert_eq!(denied_stack.wait_kind, Some(ThreadWaitKind::KernelLock));
    assert_eq!(
        denied_stack.stack.state,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert!(denied_stack.stack.frames.is_empty());

    let denied_wchan = parse_on_demand_thread_sample(
        45,
        &stat_line("worker", "S", 77),
        Err(io::ErrorKind::PermissionDenied),
        Ok(""),
        limits,
    )
    .expect("thread parses with denied wchan");
    assert_eq!(denied_wchan.wchan, None);
    assert_eq!(
        denied_wchan.wchan_state,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(denied_wchan.wait_kind, None);
    assert_eq!(denied_wchan.stack.state, DiagnosticEvidenceState::Observed);
    assert!(denied_wchan.stack.frames.is_empty());

    assert!(parse_on_demand_thread_sample(46, "malformed", Ok(""), Ok(""), limits).is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn collector_fixture_is_identity_pinned_bounded_and_redacted() {
    let root = fixture_root("collector");
    let pid = 4_242;
    write_proc_fixture(
        &root,
        pid,
        77,
        &[
            (10, "API_TOKEN=fixture-token-123", "S"),
            (11, "worker-b", "D"),
            (12, "worker-c", "R"),
        ],
    );
    let target = key(pid, 77);
    let request = sampling_request(
        target,
        SamplingLimits {
            max_threads: 2,
            max_stack_frames: 1,
            ..SamplingLimits::default()
        },
    );
    let mut collector = ProcessOnDemandDiagnosticsCollector;
    let report = collector
        .collect_from_root(
            &root,
            &request,
            DiagnosticSourceIdentity::new("on-demand-host", "linux.procfs"),
            5_000,
        )
        .expect("fixture collects");
    fs::remove_dir_all(&root).expect("remove fixture root");

    assert_eq!(
        report.schema.id,
        taskforest_core::core::on_demand_diagnostics::PROCESS_DIAGNOSTIC_SCHEMA_ID
    );
    assert_eq!(report.source.host, "on-demand-host");
    assert_eq!(report.identity, target);
    assert_eq!(report.collected_at_ms, 5_000);
    assert_eq!(report.status, SamplingStatus::Partial);
    assert_eq!(report.samples.len(), 1);
    let sample = &report.samples[0];
    assert_eq!(sample.captured_at_ms, 5_000);
    assert_eq!(sample.threads.len(), 2);
    assert_eq!(sample.truncated_threads, 1);
    assert_eq!(report.truncated_threads, 1);
    assert_eq!(sample.threads[0].tid, 10);
    assert_eq!(sample.threads[0].comm, "API_TOKEN=[redacted]");
    assert_eq!(sample.threads[0].stack.frames.len(), 1);
    assert!(sample.threads[0].stack.truncated_frames >= 1);
    assert_eq!(sample.threads[1].tid, 11);
    assert_eq!(sample.threads[1].state, ThreadState::UninterruptibleSleep);
    assert_eq!(
        report.redaction,
        taskforest_core::core::on_demand_diagnostics::DiagnosticRedactionPolicy::Redacted
    );
    let json = report.encode_json().expect("report encodes");
    assert!(!json.contains("fixture-token-123"));
}

#[cfg(target_os = "linux")]
#[test]
fn collector_refuses_stale_or_mismatched_identity() {
    let root = fixture_root("identity");
    let pid = 4_243;
    write_proc_fixture(&root, pid, 77, &[(10, "worker", "S")]);
    let mut collector = ProcessOnDemandDiagnosticsCollector;
    let source = DiagnosticSourceIdentity::new("on-demand-host", "linux.procfs");
    let stale = sampling_request(key(pid, 78), SamplingLimits::default());
    assert!(matches!(
        collector.collect_from_root(&root, &stale, source.clone(), 1_000),
        Err(ProviderFailure::IdentityChanged)
    ));
    let other_pid = sampling_request(key(pid + 1, 77), SamplingLimits::default());
    assert!(matches!(
        collector.collect_from_root(&root, &other_pid, source, 1_000),
        Err(ProviderFailure::IdentityChanged)
    ));
    fs::remove_dir_all(&root).expect("remove fixture root");
}

#[cfg(target_os = "linux")]
#[test]
fn collector_maps_io_errors_empty_fixtures_and_deadlines_to_typed_states() {
    let source = DiagnosticSourceIdentity::new("on-demand-host", "linux.procfs");
    let pid = 4_244;
    let target = key(pid, 77);
    let request = sampling_request(target, SamplingLimits::default());
    let mut collector = ProcessOnDemandDiagnosticsCollector;

    let missing_task_root = fixture_root("missing-task");
    let proc_dir = missing_task_root.join(pid.to_string());
    fs::create_dir_all(&proc_dir).expect("create proc dir");
    fs::write(proc_dir.join("stat"), stat_line("proc", "S", 77)).expect("write proc stat");
    let missing_task = collector
        .collect_from_root(&missing_task_root, &request, source.clone(), 1_000)
        .expect("identity pins and missing task maps to report");
    assert_eq!(missing_task.status, SamplingStatus::MissingObservation);
    assert!(missing_task.samples.is_empty());
    fs::remove_dir_all(&missing_task_root).expect("remove missing-task root");

    let file_task_root = fixture_root("file-task");
    let proc_dir = file_task_root.join(pid.to_string());
    fs::create_dir_all(&proc_dir).expect("create proc dir");
    fs::write(proc_dir.join("stat"), stat_line("proc", "S", 77)).expect("write proc stat");
    fs::write(proc_dir.join("task"), "not a directory").expect("write task file");
    let file_task = collector
        .collect_from_root(&file_task_root, &request, source.clone(), 1_000)
        .expect("identity pins and task IO error maps to report");
    assert_eq!(file_task.status, SamplingStatus::ExternalBlocked);
    assert!(file_task.samples.is_empty());
    fs::remove_dir_all(&file_task_root).expect("remove file-task root");

    let empty_task_root = fixture_root("empty-task");
    let proc_dir = empty_task_root.join(pid.to_string());
    fs::create_dir_all(proc_dir.join("task")).expect("create empty task dir");
    fs::write(proc_dir.join("stat"), stat_line("proc", "S", 77)).expect("write proc stat");
    let empty_task = collector
        .collect_from_root(&empty_task_root, &request, source.clone(), 1_000)
        .expect("identity pins and empty task maps to report");
    assert_eq!(empty_task.status, SamplingStatus::MissingObservation);
    assert!(empty_task.samples.is_empty());
    fs::remove_dir_all(&empty_task_root).expect("remove empty-task root");

    let timeout_request = sampling_request(
        target,
        SamplingLimits {
            timeout_ms: 0,
            ..SamplingLimits::default()
        },
    );
    let timed_out = collector
        .collect_from_root(&empty_task_root, &timeout_request, source.clone(), 1_000)
        .expect("expired budget returns report");
    assert_eq!(timed_out.status, SamplingStatus::TimedOut);
    assert!(timed_out.samples.is_empty());

    let mut cancel_request = request.clone();
    cancel_request.cancel_after_ms = Some(0);
    let cancelled = collector
        .collect_from_root(&empty_task_root, &cancel_request, source, 1_000)
        .expect("scheduled cancel returns report");
    assert_eq!(cancelled.status, SamplingStatus::Cancelled);
    assert!(cancelled.samples.is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn missing_stack_and_unreadable_threads_are_typed_not_fabricated() {
    let root = fixture_root("stack-missing");
    let pid = 4_245;
    let proc_dir = root.join(pid.to_string());
    let tid_dir = proc_dir.join("task/10");
    fs::create_dir_all(&tid_dir).expect("create tid dir");
    fs::write(proc_dir.join("stat"), stat_line("proc", "S", 77)).expect("write proc stat");
    fs::write(tid_dir.join("stat"), stat_line("worker", "S", 77)).expect("write tid stat");
    fs::write(tid_dir.join("wchan"), "0\n").expect("write wchan");
    let request = sampling_request(key(pid, 77), SamplingLimits::default());
    let mut collector = ProcessOnDemandDiagnosticsCollector;
    let report = collector
        .collect_from_root(
            &root,
            &request,
            DiagnosticSourceIdentity::new("on-demand-host", "linux.procfs"),
            2_000,
        )
        .expect("missing stack still collects typed thread");
    fs::remove_dir_all(&root).expect("remove fixture root");
    assert_eq!(report.status, SamplingStatus::Partial);
    assert_eq!(report.samples.len(), 1);
    let thread = &report.samples[0].threads[0];
    assert_eq!(
        thread.stack.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert!(thread.stack.frames.is_empty());
    assert_eq!(thread.wchan, None);
    assert_eq!(thread.wchan_state, DiagnosticEvidenceState::Observed);
    assert_eq!(report.status, SamplingStatus::Partial);
}

#[cfg(target_os = "linux")]
#[test]
fn unreadable_or_malformed_threads_are_counted_or_typed() {
    let root = fixture_root("unreadable-thread");
    let pid = 4_246;
    let proc_dir = root.join(pid.to_string());
    fs::create_dir_all(proc_dir.join("task/10")).expect("create tid 10");
    fs::create_dir_all(proc_dir.join("task/11")).expect("create tid 11");
    fs::create_dir_all(proc_dir.join("task/12")).expect("create tid 12");
    fs::write(proc_dir.join("stat"), stat_line("proc", "S", 77)).expect("write proc stat");
    fs::write(proc_dir.join("task/11/stat"), "malformed").expect("write malformed stat");
    fs::write(proc_dir.join("task/12/stat"), stat_line("worker", "S", 77))
        .expect("write tid 12 stat");
    fs::write(proc_dir.join("task/12/wchan"), "0\n").expect("write tid 12 wchan");
    fs::write(proc_dir.join("task/12/stack"), "[<0>] a+0x1/0x2\n").expect("write tid 12 stack");
    let request = sampling_request(key(pid, 77), SamplingLimits::default());
    let mut collector = ProcessOnDemandDiagnosticsCollector;
    let report = collector
        .collect_from_root(
            &root,
            &request,
            DiagnosticSourceIdentity::new("on-demand-host", "linux.procfs"),
            3_000,
        )
        .expect("one readable thread collects and unreadable rows are counted");
    fs::remove_dir_all(&root).expect("remove fixture root");
    assert_eq!(report.status, SamplingStatus::Partial);
    assert_eq!(report.samples.len(), 1);
    assert_eq!(report.samples[0].threads.len(), 1);
    assert_eq!(report.samples[0].threads[0].tid, 12);
    assert_eq!(report.unreadable_threads, 2);
    assert_eq!(report.samples[0].unreadable_threads, 2);
    assert_eq!(report.status, SamplingStatus::Partial);
}

#[test]
fn unsupported_platforms_report_typed_unsupported() {
    assert_eq!(
        sampling_platform_support(DiagnosticPlatform::Linux),
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(
        sampling_platform_support(DiagnosticPlatform::MacOs),
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        core_dump_platform_support(DiagnosticPlatform::MacOs),
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        core_dump_platform_support(DiagnosticPlatform::Linux),
        DiagnosticEvidenceState::Observed
    );
}
