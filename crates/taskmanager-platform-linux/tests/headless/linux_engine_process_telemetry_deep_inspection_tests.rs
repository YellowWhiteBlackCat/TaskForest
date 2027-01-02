//! Fixture behavior tests for the Linux deep-inspection parsers and collector.

use super::*;
use std::path::PathBuf;
use taskforest_core::ProcessInspectionSectionKind;

fn stat_line(comm: &str, state: &str, starttime: u64) -> String {
    format!("42 ({comm}) {state} 1 2 3 4 5 6 7 8 9 10 100 50 0 0 20 0 1 0 {starttime}")
}

#[test]
fn parse_thread_wait_sample_classifies_d_state_and_kernel_lock() {
    let d_state = parse_thread_wait_sample(
        &stat_line("disk worker", "D", 77),
        Some("0\n"),
        Some("0 250 0\n"),
    )
    .expect("D-state stat parses");
    assert_eq!(d_state.comm, "disk worker");
    assert_eq!(d_state.state, ThreadState::UninterruptibleSleep);
    assert_eq!(d_state.wchan, None);
    assert_eq!(d_state.run_queue_wait_ns, Some(250));
    assert_eq!(d_state.wait_kind, Some(ThreadWaitKind::UninterruptibleIo));

    let futex = parse_thread_wait_sample(
        &stat_line("lock worker", "S", 77),
        Some("futex_wait_queue_me\n"),
        Some("100 0 0\n"),
    )
    .expect("sleep stat parses");
    assert_eq!(futex.state, ThreadState::Sleep);
    assert_eq!(futex.wchan.as_deref(), Some("futex_wait_queue_me"));
    assert_eq!(futex.wait_kind, Some(ThreadWaitKind::KernelLock));

    let queued = parse_thread_wait_sample(
        &stat_line("queued", "R", 77),
        Some("\n"),
        Some("100 4000000 0\n"),
    )
    .expect("runnable stat parses");
    assert_eq!(queued.wchan, None);
    assert_eq!(queued.run_queue_wait_ns, Some(4_000_000));
    assert_eq!(queued.wait_kind, Some(ThreadWaitKind::RunQueue));

    assert_eq!(parse_thread_wait_sample("malformed", None, None), None);
    assert_eq!(parse_thread_wchan("0\n"), None);
    assert_eq!(
        parse_thread_wchan("  futex_wait_queue_me \n"),
        Some("futex_wait_queue_me".to_owned())
    );
    assert_eq!(parse_schedstat_run_queue_ns("1 2 3"), Some(2));
    assert_eq!(parse_schedstat_run_queue_ns("1 notanumber"), None);
}

#[test]
fn parse_environment_entries_bounds_redacts_and_honors_explicit_reveal() {
    let bytes = b"PATH=/usr/bin\0API_TOKEN=fixture-secret\0HOME=/home/<user>\0";
    let (entries, truncated) = parse_environment_entries(bytes, false, 256);
    assert_eq!(truncated, 0);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[1].key, "API_TOKEN");
    assert_eq!(entries[1].value, "fixture-secret");

    let (bounded, omitted) = parse_environment_entries(bytes, false, 1);
    assert_eq!(bounded.len(), 1);
    assert_eq!(omitted, 2);

    let (_, partial) = parse_environment_entries(b"K=V\0SECRET=PARTIAL", true, 256);
    assert_eq!(partial, 1);
    let (_, boundary_clip) = parse_environment_entries(b"K=V\0", true, 256);
    assert!(boundary_clip > 0);

    let raw = ProcessEnvironment {
        state: state_for_status(DeviceStatus::Healthy, 10),
        working_directory: Some(PathBuf::from("/srv/fixture")),
        entries,
        truncated_count: 0,
    };
    let redacted = project_environment_inspection(&raw, EnvironmentExposure::Redacted);
    assert_eq!(redacted.redacted_count, 1);
    assert_eq!(
        redacted.entries[1].value,
        taskforest_core::EnvironmentVariableValue::Redacted
    );
    let redacted_json = serde_json::to_string(&redacted).expect("redacted environment serializes");
    assert!(!redacted_json.contains("fixture-secret"));
    let revealed = project_environment_inspection(&raw, EnvironmentExposure::Revealed);
    assert_eq!(revealed.redacted_count, 0);
    assert_eq!(revealed.entries[1].value.revealed(), Some("fixture-secret"));
}

#[test]
fn parse_deep_memory_maps_bounds_rows_and_projects_modules() {
    let maps = "\
00400000-00401000 r-xp 00000000 00:00 0 /opt/app/bin
00401000-00402000 r--p 00001000 00:00 0 /opt/app/bin
7f000000-7f100000 r-xp 00000000 00:00 0 /usr/lib/libdemo.so
7f100000-7f200000 rw-p 00000000 00:00 0 [heap]
malformed line ignored
";
    let (regions, truncated) = parse_deep_memory_maps(maps, 16);
    assert_eq!(truncated, 0);
    assert_eq!(regions.len(), 4);
    assert_eq!(regions[0].start, 0x0040_0000);
    assert!(regions[0].executable);
    assert_eq!(regions[2].pathname.as_deref(), Some("/usr/lib/libdemo.so"));

    let modules = loaded_modules_from_memory_regions(&regions);
    assert_eq!(modules.len(), 2);
    assert_eq!(modules[0].path, PathBuf::from("/opt/app/bin"));
    assert_eq!(modules[0].size_bytes, 0x2000);
    assert_eq!(modules[0].mapping_count, 2);
    assert_eq!(modules[1].path, PathBuf::from("/usr/lib/libdemo.so"));

    let (bounded, omitted) = parse_deep_memory_maps(maps, 2);
    assert_eq!(bounded.len(), 2);
    assert_eq!(omitted, 2);
}

#[test]
fn open_file_rows_classify_targets_and_unreadable_handles() {
    let file = open_file_entry_from_target(0, Some("/var/log/app.log"));
    assert_eq!(file.fd, 0);
    assert_eq!(file.kind, OpenFileKind::File);
    assert_eq!(file.target.as_deref(), Some("/var/log/app.log"));
    assert!(!file.deleted);
    let socket = open_file_entry_from_target(5, Some("socket:[1234]"));
    assert_eq!(socket.kind, OpenFileKind::Socket);
    let device = open_file_entry_from_target(6, Some("/dev/null"));
    assert_eq!(device.kind, OpenFileKind::Device);
    let deleted = open_file_entry_from_target(7, Some("/tmp/old.log (deleted)"));
    assert!(deleted.deleted);
    let unreadable = open_file_entry_from_target(8, None);
    assert_eq!(unreadable.kind, OpenFileKind::Other);
    assert_eq!(unreadable.target, None);
}

#[test]
fn io_errors_keep_the_four_unavailable_states_distinct() {
    assert_eq!(
        diagnostic_state_for_io_error(&io::Error::from(io::ErrorKind::PermissionDenied)),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        diagnostic_state_for_io_error(&io::Error::from(io::ErrorKind::NotFound)),
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(
        diagnostic_state_for_io_error(&io::Error::from(io::ErrorKind::Unsupported)),
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        diagnostic_state_for_io_error(&io::Error::from(io::ErrorKind::TimedOut)),
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert_eq!(
        diagnostic_state_for_io_error(&io::Error::from(io::ErrorKind::WouldBlock)),
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert_eq!(
        diagnostic_state_for_io_error(&io::Error::from(io::ErrorKind::Other)),
        DiagnosticEvidenceState::ExternalBlocked
    );
}

#[test]
fn missing_proc_dir_is_missing_observation_and_zero_timeout_is_external_blocked() {
    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-deep-missing-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let identity = ProcessIdentity {
        pid: 4242,
        start_token: 9,
    };
    let missing = collect_deep_inspection_from_proc_dir(
        &root,
        identity,
        55,
        ProcessInspectionLimits::default(),
        EnvironmentExposure::Redacted,
    );
    for section in ProcessInspectionSectionKind::ALL {
        assert_eq!(
            missing.section_state(section),
            DiagnosticEvidenceState::MissingObservation,
            "section {} must be missing observation",
            section.as_str()
        );
    }
    assert!(!missing.is_truncated());
    assert!(missing.is_partial());

    let timed_out = collect_deep_inspection_from_proc_dir(
        &root,
        identity,
        56,
        ProcessInspectionLimits {
            timeout_ms: 0,
            ..ProcessInspectionLimits::default()
        },
        EnvironmentExposure::Redacted,
    );
    for section in ProcessInspectionSectionKind::ALL {
        assert_eq!(
            timed_out.section_state(section),
            DiagnosticEvidenceState::ExternalBlocked,
            "section {} must be external blocked after timeout",
            section.as_str()
        );
    }
    assert!(timed_out.is_partial());
}

#[cfg(unix)]
fn write_fixture(root: &Path, proc_dir: &Path) {
    use std::os::unix::fs::symlink;

    let _ = fs::remove_dir_all(root);
    fs::create_dir_all(proc_dir.join("task/42")).expect("create task 42 fixture");
    fs::create_dir_all(proc_dir.join("task/43")).expect("create task 43 fixture");
    fs::create_dir_all(proc_dir.join("fd")).expect("create fd fixture");
    fs::write(
        proc_dir.join("task/42/stat"),
        stat_line("disk worker", "D", 77),
    )
    .expect("write stat 42");
    fs::write(proc_dir.join("task/42/wchan"), "0\n").expect("write wchan 42");
    fs::write(proc_dir.join("task/42/schedstat"), "0 10 0\n").expect("write schedstat 42");
    fs::write(
        proc_dir.join("task/42/status"),
        "voluntary_ctxt_switches: 4\nnonvoluntary_ctxt_switches: 2\nCpus_allowed_list: 0-1\n",
    )
    .expect("write status 42");
    fs::write(
        proc_dir.join("task/43/stat"),
        stat_line("lock worker", "S", 77),
    )
    .expect("write stat 43");
    fs::write(proc_dir.join("task/43/wchan"), "futex_wait_queue_me\n").expect("write wchan 43");
    symlink("/dev/null", proc_dir.join("fd/0")).expect("symlink fd 0");
    symlink("/var/log/app.log", proc_dir.join("fd/1")).expect("symlink fd 1");
    symlink("socket:[1234]", proc_dir.join("fd/5")).expect("symlink fd 5");
    fs::write(
        proc_dir.join("maps"),
        "00400000-00401000 r-xp 00000000 00:00 0 /opt/app/bin\n\
         00401000-00402000 r--p 00001000 00:00 0 /opt/app/bin\n\
         7f000000-7f100000 r-xp 00000000 00:00 0 /usr/lib/libdemo.so\n\
         7f100000-7f200000 rw-p 00000000 00:00 0 [heap]\n",
    )
    .expect("write maps fixture");
    fs::write(
        proc_dir.join("environ"),
        b"PATH=/usr/bin\0API_TOKEN=fixture-secret-token\0HOME=/home/<user>\0",
    )
    .expect("write environ fixture");
    symlink("/srv/fixture", proc_dir.join("cwd")).expect("symlink cwd");
}

#[cfg(unix)]
#[test]
fn collect_fixture_deep_inspection_bounds_redacts_and_reports_partial() {
    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-deep-fixture-{}", std::process::id()));
    let proc_dir = root.join("42");
    write_fixture(&root, &proc_dir);
    let identity = ProcessIdentity {
        pid: 42,
        start_token: 77,
    };
    let limits = ProcessInspectionLimits {
        max_threads: 1,
        max_handles: 2,
        max_modules: 1,
        max_memory_regions: 3,
        ..ProcessInspectionLimits::default()
    };
    let inspection = collect_deep_inspection_from_proc_dir(
        &proc_dir,
        identity,
        1_000,
        limits,
        EnvironmentExposure::Redacted,
    );
    let revealed = collect_deep_inspection_from_proc_dir(
        &proc_dir,
        identity,
        1_001,
        limits,
        EnvironmentExposure::Revealed,
    );
    fs::remove_dir_all(&root).expect("remove deep-inspection fixture");

    assert_eq!(inspection.identity, identity);
    assert_eq!(inspection.collected_at_ms, 1_000);
    assert_eq!(inspection.limits.max_threads, 1);
    assert_eq!(inspection.threads.state, DiagnosticEvidenceState::Observed);
    assert_eq!(inspection.threads.value.threads.len(), 1);
    assert_eq!(inspection.threads.truncated_count, 1);
    let thread = &inspection.threads.value.threads[0];
    assert_eq!(thread.tid, 42);
    assert_eq!(thread.state, ThreadState::UninterruptibleSleep);
    assert_eq!(thread.wait_kind, Some(ThreadWaitKind::UninterruptibleIo));
    assert_eq!(thread.voluntary_context_switches, Some(4));
    assert_eq!(thread.involuntary_context_switches, Some(2));
    assert!(thread.cpu_affinity.is_some());

    assert_eq!(inspection.handles.state, DiagnosticEvidenceState::Observed);
    assert_eq!(inspection.handles.value.entries.len(), 2);
    assert_eq!(inspection.handles.truncated_count, 1);
    assert_eq!(
        inspection.handles.value.entries[0].kind,
        OpenFileKind::Device
    );
    assert_eq!(
        inspection.handles.value.entries[1].target.as_deref(),
        Some("/var/log/app.log")
    );

    assert_eq!(
        inspection.memory_maps.state,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(inspection.memory_maps.value.regions.len(), 3);
    assert_eq!(inspection.memory_maps.truncated_count, 1);
    assert_eq!(inspection.modules.state, DiagnosticEvidenceState::Observed);
    assert_eq!(inspection.modules.value.len(), 1);
    assert_eq!(
        inspection.modules.value[0].path,
        PathBuf::from("/opt/app/bin")
    );
    assert_eq!(inspection.modules.truncated_count, 2);

    assert_eq!(
        inspection.environment.state,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(
        inspection.environment.value.working_directory.as_deref(),
        Some(Path::new("/srv/fixture"))
    );
    assert_eq!(inspection.environment.value.entries.len(), 3);
    assert_eq!(inspection.environment.value.redacted_count, 1);
    assert_eq!(inspection.environment.truncated_count, 0);
    let encoded = serde_json::to_string(&inspection).expect("deep inspection serializes");
    assert!(!encoded.contains("fixture-secret-token"));
    assert_eq!(
        revealed.environment.value.redacted_count, 0,
        "explicit reveal exposes the sensitive value"
    );
    assert_eq!(
        revealed.environment.value.entries[1].value.revealed(),
        Some("fixture-secret-token")
    );

    assert_eq!(
        inspection.wait_chain.state,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(inspection.wait_chain.value.entries.len(), 1);
    assert_eq!(inspection.wait_chain.value.entries[0].tid, 42);
    assert!(inspection.wait_chain.value.entries[0].is_d_state());
    assert_eq!(inspection.wait_chain.truncated_count, 1);
    assert!(inspection.is_partial());
    assert!(inspection.is_truncated());
    assert!(inspection.issues().iter().any(|issue| {
        issue.section == ProcessInspectionSectionKind::Modules && issue.truncated_count == 2
    }));
}

#[cfg(target_os = "linux")]
#[test]
fn collector_pins_identity_and_rejects_missing_target() {
    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-deep-identity-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let proc_root = root.join("proc");
    let pid_dir = proc_root.join("42");
    fs::create_dir_all(&pid_dir).expect("create identity fixture");
    fs::write(pid_dir.join("stat"), stat_line("app", "S", 777)).expect("write stat fixture");

    let mut collector = ProcessDeepInspectionCollector;
    let snapshot = collector
        .collect_from_root(
            &proc_root,
            42,
            10,
            ProcessInspectionLimits::default(),
            EnvironmentExposure::Redacted,
        )
        .expect("identity-pinned collection succeeds");
    assert_eq!(snapshot.identity.pid, 42);
    assert_eq!(snapshot.identity.start_token, 777);
    assert_eq!(snapshot.value.identity, snapshot.identity);
    assert_eq!(
        snapshot.value.memory_maps.state,
        DiagnosticEvidenceState::MissingObservation
    );
    let missing = collector.collect_from_root(
        &proc_root,
        99,
        10,
        ProcessInspectionLimits::default(),
        EnvironmentExposure::Redacted,
    );
    fs::remove_dir_all(&root).expect("remove identity fixture");
    assert!(matches!(missing, Err(ProviderFailure::IdentityChanged)));
}
