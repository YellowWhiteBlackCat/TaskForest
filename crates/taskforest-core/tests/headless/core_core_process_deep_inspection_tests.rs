//! Pure behavior tests for the bounded process deep-inspection projection.

use super::*;
use crate::core::device_state::DeviceStatus;
use crate::core::process_telemetry::ProcessEnvironmentEntry;

fn thread(
    tid: u32,
    state: ThreadState,
    wchan: Option<&str>,
    wait_kind: Option<ThreadWaitKind>,
) -> ProcessThreadInfo {
    ProcessThreadInfo {
        tid,
        comm: format!("worker-{tid}"),
        state,
        cpu_time_secs: Some(1.5),
        cpu_percent: None,
        wchan: wchan.map(ToOwned::to_owned),
        run_queue_wait_ns: None,
        wait_kind,
        voluntary_context_switches: None,
        involuntary_context_switches: None,
        nice: None,
        cpu_affinity: None,
        futex_wait: None,
    }
}

fn environment_with(entries: &[(&str, &str)]) -> ProcessEnvironment {
    ProcessEnvironment {
        state: crate::core::device_state::DeviceState::healthy(10),
        working_directory: Some(PathBuf::from("/srv/app")),
        entries: entries
            .iter()
            .map(|(key, value)| ProcessEnvironmentEntry {
                key: (*key).to_owned(),
                value: (*value).to_owned(),
            })
            .collect(),
        truncated_count: 2,
    }
}

#[test]
fn limits_clamp_to_core_hard_ceilings() {
    let limits = ProcessInspectionLimits {
        max_threads: usize::MAX,
        max_handles: usize::MAX,
        max_modules: usize::MAX,
        max_memory_regions: usize::MAX,
        max_environment_entries: usize::MAX,
        max_environment_bytes: usize::MAX,
        max_memory_map_bytes: usize::MAX,
        timeout_ms: u64::MAX,
    }
    .clamped();
    assert_eq!(limits.max_threads, MAX_DEEP_INSPECTION_THREADS);
    assert_eq!(limits.max_handles, MAX_DEEP_INSPECTION_HANDLES);
    assert_eq!(limits.max_modules, MAX_DEEP_INSPECTION_MODULES);
    assert_eq!(
        limits.max_memory_regions,
        MAX_DEEP_INSPECTION_MEMORY_REGIONS
    );
    assert_eq!(limits.max_environment_entries, MAX_ENVIRONMENT_ENTRIES);
    assert_eq!(limits.max_environment_bytes, MAX_ENVIRONMENT_BYTES);
    assert_eq!(
        limits.max_memory_map_bytes,
        MAX_DEEP_INSPECTION_MEMORY_MAP_BYTES
    );
    assert_eq!(limits.timeout_ms, MAX_DEEP_INSPECTION_TIMEOUT_MS);
    let default = ProcessInspectionLimits::default();
    assert_eq!(default.clamped(), default);
}

#[test]
fn device_status_folds_into_distinct_evidence_states() {
    assert_eq!(
        DiagnosticEvidenceState::from_device_status(DeviceStatus::Healthy),
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(
        DiagnosticEvidenceState::from_device_status(DeviceStatus::Stale),
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(
        DiagnosticEvidenceState::from_device_status(DeviceStatus::PermissionDenied),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        DiagnosticEvidenceState::from_device_status(DeviceStatus::Unsupported),
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        DiagnosticEvidenceState::from_device_status(DeviceStatus::MissingTool),
        DiagnosticEvidenceState::ExternalBlocked
    );
    let state = crate::core::device_state::DeviceState {
        status: DeviceStatus::PermissionDenied,
        last_success_ms: Some(5),
    };
    assert_eq!(
        DiagnosticEvidenceState::from_device_state(state),
        DiagnosticEvidenceState::PermissionDenied
    );
}

#[test]
fn environment_redaction_masks_sensitive_keys_by_default() {
    assert!(is_sensitive_environment_key("API_TOKEN"));
    assert!(is_sensitive_environment_key("db_password"));
    assert!(is_sensitive_environment_key("AWS_SECRET_ACCESS_KEY"));
    assert!(is_sensitive_environment_key("SIGNING_KEY"));
    assert!(is_sensitive_environment_key("KEY"));
    assert!(!is_sensitive_environment_key("PATH"));
    assert!(!is_sensitive_environment_key("HOME"));

    let raw = environment_with(&[
        ("PATH", "/usr/bin:/bin"),
        ("API_TOKEN", "token-value-123"),
        ("HOME", "/home/<user>"),
        ("DB_PASSWORD", "pw-value-456"),
    ]);
    let redacted = project_environment_inspection(&raw, EnvironmentExposure::Redacted);
    assert_eq!(redacted.exposure, EnvironmentExposure::Redacted);
    assert_eq!(redacted.redacted_count, 2);
    assert_eq!(
        redacted.working_directory.as_deref(),
        Some(Path::new("/srv/app"))
    );
    assert_eq!(redacted.entries.len(), 4);
    assert!(!redacted.entries[0].sensitive);
    assert_eq!(
        redacted.entries[0].value,
        EnvironmentVariableValue::Revealed("/usr/bin:/bin".to_owned())
    );
    assert!(redacted.entries[1].sensitive);
    assert_eq!(
        redacted.entries[1].value,
        EnvironmentVariableValue::Redacted
    );
    assert_eq!(redacted.entries[1].value.revealed(), None);
    assert_eq!(
        redacted.entries[2].value,
        EnvironmentVariableValue::Revealed("/home/<user>".to_owned())
    );
    assert_eq!(
        redacted.entries[3].value,
        EnvironmentVariableValue::Redacted
    );
    let redacted_json = serde_json::to_string(&redacted).expect("redacted view serializes");
    assert!(!redacted_json.contains("token-value-123"));
    assert!(!redacted_json.contains("pw-value-456"));
    assert!(redacted_json.contains("\"redacted\""));

    let revealed = project_environment_inspection(&raw, EnvironmentExposure::Revealed);
    assert_eq!(revealed.exposure, EnvironmentExposure::Revealed);
    assert_eq!(revealed.redacted_count, 0);
    assert_eq!(
        revealed.entries[1].value,
        EnvironmentVariableValue::Revealed("token-value-123".to_owned())
    );
    assert_eq!(
        revealed.entries[1].value.revealed(),
        Some("token-value-123")
    );
    let revealed_json = serde_json::to_string(&revealed).expect("revealed view serializes");
    assert!(revealed_json.contains("token-value-123"));
}

#[test]
fn wait_chain_projects_d_state_kernel_lock_and_run_queue() {
    let d_state = thread(7, ThreadState::UninterruptibleSleep, None, None);
    let mut futex = thread(
        3,
        ThreadState::Sleep,
        Some("futex_wait_queue_me"),
        Some(ThreadWaitKind::KernelLock),
    );
    futex.futex_wait = Some(FutexWaitParameters {
        uaddr: 0x1000,
        op: 0,
        value: 1,
    });
    let mut queued = thread(5, ThreadState::Sleep, None, Some(ThreadWaitKind::RunQueue));
    queued.run_queue_wait_ns = Some(25);
    let running = thread(9, ThreadState::Running, None, None);
    let threads = ProcessThreads {
        state: crate::core::device_state::DeviceState::healthy(10),
        threads: vec![d_state, futex, queued, running.clone()],
        tls: None,
        churn: None,
        wakeup_frequency: None,
    };

    let chain = ProcessWaitChain::from_threads(&threads);
    assert_eq!(chain.entries.len(), 3);
    assert_eq!(
        chain.entries.iter().map(|e| e.tid).collect::<Vec<_>>(),
        vec![3, 5, 7]
    );
    assert_eq!(chain.d_state_count(), 1);
    assert_eq!(chain.kernel_lock_count(), 1);
    assert_eq!(chain.run_queue_count(), 1);
    assert!(chain.entries[2].is_d_state());
    assert!(chain.entries[0].futex_wait.is_some());
    assert_eq!(chain.entries[1].run_queue_wait_ns, Some(25));

    let empty = ProcessWaitChain::from_threads(&ProcessThreads {
        threads: vec![running],
        ..ProcessThreads::default()
    });
    assert!(empty.entries.is_empty());
    assert_eq!(empty.d_state_count(), 0);
}

fn region(start: u64, end: u64, executable: bool, pathname: Option<&str>) -> MemoryRegion {
    MemoryRegion {
        start,
        end,
        readable: true,
        writable: false,
        executable,
        shared: false,
        file_offset: 0,
        inode: 0,
        pathname: pathname.map(ToOwned::to_owned),
    }
}

#[test]
fn loaded_modules_group_executable_file_backed_regions() {
    let regions = [
        region(0x1000, 0x2000, false, Some("/opt/app/bin")),
        region(0x2000, 0x4000, true, Some("/opt/app/bin")),
        region(0x5000, 0x6000, true, Some("/usr/lib/libc.so.6")),
        region(0x6000, 0x7000, false, Some("/usr/lib/libc.so.6")),
        region(0x8000, 0x9000, false, Some("/usr/lib/libc.so.6")),
        region(
            0xa000,
            0xb000,
            true,
            Some("/usr/lib/libdeleted.so (deleted)"),
        ),
        region(0xc000, 0xd000, true, None),
        region(0xe000, 0xf000, true, Some("[vdso]")),
        region(0x1_0000, 0x2_0000, false, Some("/usr/lib/libdata.so")),
        region(0x3_0000, 0x4_0000, true, Some("/dev/shm/segment")),
    ];
    let modules = loaded_modules_from_memory_regions(&regions);
    assert_eq!(modules.len(), 3);
    assert_eq!(modules[0].path, PathBuf::from("/opt/app/bin"));
    assert_eq!(modules[0].start, 0x1000);
    assert_eq!(modules[0].end, 0x4000);
    assert_eq!(modules[0].size_bytes, 0x3000);
    assert_eq!(modules[0].mapping_count, 2);
    assert!(!modules[0].deleted);
    assert_eq!(modules[0].signature, None);
    assert_eq!(modules[1].path, PathBuf::from("/usr/lib/libc.so.6"));
    assert_eq!(modules[1].size_bytes, 0x3000);
    assert_eq!(modules[1].mapping_count, 3);
    assert_eq!(
        modules[2].path,
        PathBuf::from("/usr/lib/libdeleted.so (deleted)")
    );
    assert!(modules[2].deleted);
    assert!(modules.iter().all(|m| m.signature.is_none()));
    assert!(
        !modules
            .iter()
            .any(|m| m.path.to_string_lossy().contains("libdata"))
    );
}

fn empty_open_files() -> ProcessOpenFiles {
    ProcessOpenFiles::default()
}

#[test]
fn deep_inspection_keeps_section_states_truncation_and_serialization() {
    let identity = ProcessIdentity {
        pid: 4242,
        start_token: 77,
    };
    let limits = ProcessInspectionLimits::default();
    let threads = ProcessInspectionSection::observed(
        ProcessThreads {
            state: crate::core::device_state::DeviceState::healthy(100),
            threads: vec![thread(2, ThreadState::UninterruptibleSleep, None, None)],
            tls: None,
            churn: None,
            wakeup_frequency: None,
        },
        3,
    );
    let handles = ProcessInspectionSection::new(
        DiagnosticEvidenceState::PermissionDenied,
        empty_open_files(),
        0,
    );
    let modules =
        ProcessInspectionSection::new(DiagnosticEvidenceState::Unsupported, Vec::new(), 0);
    let environment = ProcessInspectionSection::observed(
        project_environment_inspection(
            &environment_with(&[("API_TOKEN", "secret")]),
            EnvironmentExposure::Redacted,
        ),
        2,
    );
    let memory_maps = ProcessInspectionSection::new(
        DiagnosticEvidenceState::ExternalBlocked,
        ProcessMemoryMaps::default(),
        0,
    );
    let inspection = ProcessDeepInspection::new(
        identity,
        100,
        limits,
        ProcessDeepInspectionSections {
            threads,
            handles,
            modules,
            environment,
            memory_maps,
        },
    );
    assert_eq!(
        inspection.wait_chain.state,
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(inspection.wait_chain.truncated_count, 3);
    assert_eq!(inspection.wait_chain.value.d_state_count(), 1);
    assert!(inspection.is_partial());
    assert!(inspection.is_truncated());
    assert_eq!(
        inspection.section_state(ProcessInspectionSectionKind::Handles),
        DiagnosticEvidenceState::PermissionDenied
    );
    let issues = inspection.issues();
    assert!(issues.iter().any(|issue| {
        issue.section == ProcessInspectionSectionKind::Handles
            && issue.state == DiagnosticEvidenceState::PermissionDenied
    }));
    assert!(issues.iter().any(|issue| {
        issue.section == ProcessInspectionSectionKind::Modules
            && issue.state == DiagnosticEvidenceState::Unsupported
    }));
    assert!(issues.iter().any(|issue| {
        issue.section == ProcessInspectionSectionKind::MemoryMaps
            && issue.state == DiagnosticEvidenceState::ExternalBlocked
    }));
    assert!(issues.iter().any(|issue| {
        issue.section == ProcessInspectionSectionKind::Threads && issue.truncated_count == 3
    }));

    let encoded = serde_json::to_string(&inspection).expect("deep inspection serializes");
    assert!(encoded.contains("permission_denied"));
    assert!(encoded.contains("unsupported"));
    assert!(encoded.contains("external_blocked"));
    assert!(!encoded.contains("secret"));
    let decoded: ProcessDeepInspection =
        serde_json::from_str(&encoded).expect("deep inspection deserializes");
    assert_eq!(decoded, inspection);

    let unavailable_threads = ProcessInspectionSection::new(
        DiagnosticEvidenceState::MissingObservation,
        ProcessThreads::default(),
        0,
    );
    let missing = ProcessDeepInspection::new(
        identity,
        101,
        limits,
        ProcessDeepInspectionSections {
            threads: unavailable_threads,
            handles: ProcessInspectionSection::observed(empty_open_files(), 0),
            modules: ProcessInspectionSection::observed(Vec::new(), 0),
            environment: ProcessInspectionSection::observed(
                ProcessEnvironmentInspection::default(),
                0,
            ),
            memory_maps: ProcessInspectionSection::observed(ProcessMemoryMaps::default(), 0),
        },
    );
    assert_eq!(
        missing.wait_chain.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert!(missing.wait_chain.value.entries.is_empty());
    assert!(!missing.is_truncated());
    assert!(missing.is_partial());
    assert_eq!(
        DiagnosticEvidenceState::from_device_status(DeviceStatus::Unsupported),
        DiagnosticEvidenceState::Unsupported
    );
}
