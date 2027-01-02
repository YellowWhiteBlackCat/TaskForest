//! Behavior tests for the pure on-demand diagnostics model (DIAG-0902).

use super::*;
use std::path::PathBuf;

use crate::core::diagnostic_source::DiagnosticSourceIdentity;
use crate::core::process::identity::ProcessLiveKey;
use crate::core::process_telemetry::ProcessIdentity;

fn key(pid: u32, start_token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, start_token).expect("non-zero identity")
}

fn source() -> DiagnosticSourceIdentity {
    DiagnosticSourceIdentity::new("unit-host", "taskforest-test")
}

fn sample_request(limits: SamplingLimits) -> SamplingRequest {
    SamplingRequest {
        target: key(42, 77),
        limits,
        cancel_after_ms: None,
    }
}

fn thread(tid: u32, comm: &str, frames: &[&str]) -> ThreadSample {
    ThreadSample {
        tid,
        comm: comm.to_owned(),
        state: ThreadState::Sleep,
        wchan: Some("futex_wait_queue_me".to_owned()),
        wchan_state: DiagnosticEvidenceState::Observed,
        wait_kind: Some(ThreadWaitKind::KernelLock),
        stack: stack(frames.iter().map(|frame| (*frame).to_owned()).collect()),
    }
}

fn sample(captured_at_ms: u64, threads: Vec<ThreadSample>) -> ProcessSample {
    ProcessSample {
        captured_at_ms,
        threads,
        truncated_threads: 0,
        unreadable_threads: 0,
    }
}

fn stack(frames: Vec<String>) -> ThreadStack {
    ThreadStack {
        state: DiagnosticEvidenceState::Observed,
        frames,
        truncated_frames: 0,
        truncated_bytes: 0,
    }
}

fn unavailable_stack(state: DiagnosticEvidenceState) -> ThreadStack {
    ThreadStack {
        state,
        frames: Vec::new(),
        truncated_frames: 0,
        truncated_bytes: 0,
    }
}

fn cancelled_request(
    mut request: SamplingRequest,
    cancel_after_ms: Option<u64>,
) -> SamplingRequest {
    request.cancel_after_ms = cancel_after_ms;
    request
}

fn enabled_policy() -> CoreDumpPolicy {
    CoreDumpPolicy { enabled: true }
}

fn new_core_dump_request(
    target: ProcessLiveKey,
    destination: CoreDumpDestination,
    audit: CoreDumpAudit,
) -> CoreDumpRequest {
    CoreDumpRequest {
        target,
        confirmation: CoreDumpConfirmation {
            acknowledged: false,
            target,
            token: CoreDumpConfirmationToken::expected_for(target),
        },
        destination,
        limits: CoreDumpLimits::default(),
        audit,
        permission: CoreDumpPermissionGate::NotGranted,
        rollback: CoreDumpRollbackPolicy {
            remove_partial_on_failure: true,
            remove_on_cancel: true,
        },
    }
}

fn validate_dest(destination: &CoreDumpDestination) -> Result<(), CoreDumpDestinationIssue> {
    validate_destination_path(&destination.path, destination.kind)
}

fn audit() -> CoreDumpAudit {
    CoreDumpAudit {
        request_id: "req-1".to_owned(),
        requested_by: "operator".to_owned(),
        requested_at_ms: 1_000,
        reason: None,
    }
}

fn dest(path: &str, kind: CoreDumpDestinationKind) -> CoreDumpDestination {
    CoreDumpDestination {
        path: PathBuf::from(path),
        kind,
    }
}

fn destination() -> CoreDumpDestination {
    dest(
        "/srv/taskforest-dumps/core.42",
        CoreDumpDestinationKind::UserSelected,
    )
}

fn identity(pid: u32, start_token: u64) -> ProcessIdentity {
    ProcessIdentity { pid, start_token }
}

fn confirmed(target: ProcessLiveKey) -> CoreDumpConfirmation {
    CoreDumpConfirmation {
        acknowledged: true,
        target,
        token: CoreDumpConfirmationToken::expected_for(target),
    }
}

fn valid_core_dump_request() -> CoreDumpRequest {
    let target = key(42, 77);
    let mut request = new_core_dump_request(target, destination(), audit());
    request.confirmation = confirmed(target);
    request.permission = CoreDumpPermissionGate::Granted;
    request
}

#[test]
fn limits_clamp_and_schedule_bounded_sample_count() {
    let huge = SamplingLimits {
        duration_ms: u64::MAX,
        interval_ms: u64::MAX,
        max_samples: usize::MAX,
        max_threads: usize::MAX,
        max_stack_frames: usize::MAX,
        max_stack_bytes: usize::MAX,
        max_total_bytes: usize::MAX,
        timeout_ms: u64::MAX,
    }
    .clamped();
    assert_eq!(huge.duration_ms, MAX_SAMPLING_DURATION_MS);
    assert_eq!(huge.interval_ms, MAX_SAMPLING_INTERVAL_MS);
    assert_eq!(huge.max_samples, MAX_SAMPLING_SAMPLES);
    assert_eq!(huge.max_threads, MAX_SAMPLING_THREADS);
    assert_eq!(huge.max_stack_frames, MAX_SAMPLING_STACK_FRAMES);
    assert_eq!(huge.max_stack_bytes, MAX_SAMPLING_STACK_BYTES);
    assert_eq!(huge.max_total_bytes, MAX_SAMPLING_TOTAL_BYTES);
    assert_eq!(huge.timeout_ms, MAX_SAMPLING_TIMEOUT_MS);

    let tiny = SamplingLimits {
        interval_ms: 0,
        ..SamplingLimits::default()
    }
    .clamped();
    assert_eq!(tiny.interval_ms, MIN_SAMPLING_INTERVAL_MS);

    let defaults = SamplingLimits::default();
    assert_eq!(defaults.clamped(), defaults);
    assert_eq!(defaults.scheduled_sample_count(), 31);
    let zero_duration = SamplingLimits {
        duration_ms: 0,
        ..SamplingLimits::default()
    };
    assert_eq!(zero_duration.scheduled_sample_count(), 0);
    let limited = SamplingLimits {
        max_samples: 2,
        ..SamplingLimits::default()
    };
    assert_eq!(limited.scheduled_sample_count(), 2);
}

#[test]
fn deadline_handles_window_timeout_cancel_and_expired_budget() {
    let defaults = sample_request(SamplingLimits::default());
    assert_eq!(defaults.check_deadline(0), None);
    assert_eq!(defaults.check_deadline(2_999), None);
    assert_eq!(
        defaults.check_deadline(3_000),
        Some(SamplingStatus::Completed)
    );

    let short_timeout = sample_request(SamplingLimits {
        timeout_ms: 1_000,
        ..SamplingLimits::default()
    });
    assert_eq!(short_timeout.check_deadline(999), None);
    assert_eq!(
        short_timeout.check_deadline(1_000),
        Some(SamplingStatus::TimedOut)
    );

    let cancelled = cancelled_request(defaults.clone(), Some(500));
    assert_eq!(cancelled.check_deadline(499), None);
    assert_eq!(
        cancelled.check_deadline(500),
        Some(SamplingStatus::Cancelled)
    );
    let immediate_cancel = cancelled_request(defaults.clone(), Some(0));
    assert_eq!(
        immediate_cancel.check_deadline(0),
        Some(SamplingStatus::Cancelled)
    );

    let zero_duration = sample_request(SamplingLimits {
        duration_ms: 0,
        ..SamplingLimits::default()
    });
    assert_eq!(
        zero_duration.check_deadline(0),
        Some(SamplingStatus::TimedOut)
    );
    let zero_timeout = sample_request(SamplingLimits {
        timeout_ms: 0,
        ..SamplingLimits::default()
    });
    assert_eq!(
        zero_timeout.check_deadline(0),
        Some(SamplingStatus::TimedOut)
    );

    let late_cancel = cancelled_request(defaults.clone(), Some(u64::MAX));
    assert_eq!(late_cancel.cancel_after_ms, Some(u64::MAX));
    assert_eq!(
        late_cancel.check_deadline(MAX_SAMPLING_CANCEL_AFTER_MS),
        Some(SamplingStatus::Completed)
    );
}

#[test]
fn sampling_status_and_evidence_states_stay_distinct() {
    assert_eq!(
        SamplingStatus::Completed.evidence_state(),
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(
        SamplingStatus::Partial.evidence_state(),
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(
        SamplingStatus::TimedOut.evidence_state(),
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert_eq!(
        SamplingStatus::ExternalBlocked.evidence_state(),
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert_eq!(
        SamplingStatus::PermissionDenied.evidence_state(),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        SamplingStatus::Unsupported.evidence_state(),
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        SamplingStatus::Cancelled.evidence_state(),
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(
        SamplingStatus::IdentityMismatch.evidence_state(),
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(
        SamplingStatus::MissingObservation.evidence_state(),
        DiagnosticEvidenceState::MissingObservation
    );

    assert_eq!(
        SamplingStatus::from_evidence_state(DiagnosticEvidenceState::Observed, false),
        SamplingStatus::Completed
    );
    assert_eq!(
        SamplingStatus::from_evidence_state(DiagnosticEvidenceState::Observed, true),
        SamplingStatus::Partial
    );
    assert_eq!(
        SamplingStatus::from_evidence_state(DiagnosticEvidenceState::PermissionDenied, false),
        SamplingStatus::PermissionDenied
    );
    assert_eq!(
        SamplingStatus::from_evidence_state(DiagnosticEvidenceState::Unsupported, false),
        SamplingStatus::Unsupported
    );
    assert_eq!(
        SamplingStatus::from_evidence_state(DiagnosticEvidenceState::ExternalBlocked, false),
        SamplingStatus::ExternalBlocked
    );
    assert_eq!(
        SamplingStatus::from_evidence_state(DiagnosticEvidenceState::MissingObservation, false),
        SamplingStatus::MissingObservation
    );
}

#[test]
fn report_assembly_bounds_samples_threads_stacks_and_total_bytes() {
    let limits = SamplingLimits {
        max_samples: 1,
        max_threads: 2,
        max_stack_frames: 2,
        max_stack_bytes: 32,
        max_total_bytes: 128,
        ..SamplingLimits::default()
    };
    let request = sample_request(limits);
    let raw_samples = vec![
        sample(
            1_000,
            vec![
                thread(1, "worker-a", &["frame-a", "frame-b", "frame-c"]),
                thread(2, "worker-b", &["frame-d", "frame-e", "frame-f"]),
                thread(3, "worker-c", &["frame-g"]),
            ],
        ),
        sample(1_100, vec![thread(4, "worker-d", &["frame-h"])]),
    ];
    let report = ProcessDiagnosticReport::from_sampling(
        source(),
        &request,
        1_200,
        SamplingStatus::Completed,
        raw_samples,
    );
    assert_eq!(report.status, SamplingStatus::Partial);
    assert_eq!(report.status, SamplingStatus::Partial);
    assert_eq!(report.samples.len(), 1);
    assert_eq!(report.samples[0].threads.len(), 2);
    assert_eq!(report.truncated_samples, 1);
    assert!(report.truncated_threads >= 1);
    assert!(report.truncated_stack_frames >= 1);
    assert!(report.total_bytes <= 128);
    assert!(report.samples[0].threads[0].stack.frames.len() <= 2);
    assert!(
        report.samples[0]
            .threads
            .iter()
            .all(|thread| { thread.stack.frames.iter().map(String::len).sum::<usize>() <= 32 })
    );

    let unbounded = ProcessDiagnosticReport::from_sampling(
        source(),
        &sample_request(SamplingLimits::default()),
        1_300,
        SamplingStatus::Completed,
        vec![sample(1_300, vec![thread(9, "worker", &["frame-a"])])],
    );
    assert_eq!(unbounded.status, SamplingStatus::Completed);
    assert_eq!(unbounded.status, SamplingStatus::Completed);
}

#[test]
fn report_assembly_never_fabricates_empty_or_unobserved_samples() {
    let request = sample_request(SamplingLimits::default());
    let empty = ProcessDiagnosticReport::from_sampling(
        source(),
        &request,
        10,
        SamplingStatus::Completed,
        Vec::new(),
    );
    assert_eq!(empty.status, SamplingStatus::MissingObservation);
    assert!(empty.samples.is_empty());
    assert_eq!(empty.total_bytes, 0);

    let denied = ProcessDiagnosticReport::from_sampling(
        source(),
        &request,
        11,
        SamplingStatus::PermissionDenied,
        vec![sample(11, vec![thread(1, "worker", &["frame"])])],
    );
    assert_eq!(denied.status, SamplingStatus::PermissionDenied);
    assert!(denied.samples.is_empty());

    let empty_threads = ProcessDiagnosticReport::from_sampling(
        source(),
        &request,
        12,
        SamplingStatus::Completed,
        vec![sample(12, Vec::new())],
    );
    assert_eq!(empty_threads.status, SamplingStatus::MissingObservation);
    assert!(empty_threads.samples.is_empty());

    let unavailable_stack = ThreadSample {
        stack: unavailable_stack(DiagnosticEvidenceState::PermissionDenied),
        ..thread(2, "worker", &["never-shown"])
    };
    let partial = ProcessDiagnosticReport::from_sampling(
        source(),
        &request,
        13,
        SamplingStatus::Completed,
        vec![sample(13, vec![unavailable_stack])],
    );
    assert_eq!(partial.status, SamplingStatus::Partial);
    assert!(partial.samples[0].threads[0].stack.frames.is_empty());
    assert_eq!(
        partial.samples[0].threads[0].stack.state,
        DiagnosticEvidenceState::PermissionDenied
    );
}

#[test]
fn report_redacts_sensitive_values_by_default_and_serializes() {
    assert_eq!(
        DiagnosticRedactionPolicy::default(),
        DiagnosticRedactionPolicy::Redacted
    );
    assert_eq!(
        redact_diagnostic_text("API_TOKEN=zz-secret-token\nnext", 64),
        "API_TOKEN=[redacted] next"
    );
    assert_eq!(redact_diagnostic_text("abcdef", 4), "abc…");
    assert_eq!(redact_diagnostic_text("anything", 0), "");

    let raw_comm = "API_TOKEN=fixture-token-123";
    let raw_frame = "env DB_PASSWORD=fixture-password-456";
    let mut thread = thread(7, raw_comm, &[raw_frame]);
    thread.wchan = Some("futex_wait_queue_me".to_owned());
    let report = ProcessDiagnosticReport::from_sampling(
        source(),
        &sample_request(SamplingLimits::default()),
        2_000,
        SamplingStatus::Completed,
        vec![sample(2_000, vec![thread])],
    );
    assert_eq!(report.redaction, DiagnosticRedactionPolicy::Redacted);
    let json = report.encode_json().expect("report encodes as JSON");
    assert!(!json.contains(raw_comm));
    assert!(!json.contains(raw_frame));
    assert!(json.contains("[redacted]"));
    let value: serde_json::Value = serde_json::from_str(&json).expect("report JSON parses");
    assert_eq!(value["schema"]["id"], PROCESS_DIAGNOSTIC_SCHEMA_ID);
    assert_eq!(
        value["schema"]["version"],
        PROCESS_DIAGNOSTIC_SCHEMA_VERSION
    );
    assert_eq!(value["source"]["host"], "unit-host");
    assert_eq!(value["source"]["collector"], "taskforest-test");
    assert_eq!(value["status"], "completed");
    assert_eq!(value["redaction"], "redacted");
    assert_eq!(
        value["samples"][0]["threads"][0]["comm"],
        "API_TOKEN=[redacted]"
    );

    let request = cancelled_request(sample_request(SamplingLimits::default()), Some(500));
    let encoded = serde_json::to_string(&request).expect("request serializes");
    let decoded: SamplingRequest = serde_json::from_str(&encoded).expect("request deserializes");
    assert_eq!(decoded, request);
}

#[test]
fn core_dump_is_default_off_and_requires_confirmation_permission_and_identity() {
    assert!(!CoreDumpPolicy::default().enabled);
    assert!(enabled_policy().enabled);
    let target = key(42, 77);
    let request = valid_core_dump_request();
    let policy = enabled_policy();
    let current = Some(identity(42, 77));

    assert!(matches!(
        plan_core_dump(
            &request,
            &CoreDumpPolicy::default(),
            DiagnosticPlatform::Linux,
            current
        ),
        Err(CoreDumpValidationError::FeatureDisabled)
    ));
    assert!(matches!(
        plan_core_dump(&request, &policy, DiagnosticPlatform::MacOs, current),
        Err(CoreDumpValidationError::PlatformUnsupported {
            platform: DiagnosticPlatform::MacOs
        })
    ));

    let mut no_permission = request.clone();
    no_permission.permission = CoreDumpPermissionGate::NotGranted;
    assert!(matches!(
        plan_core_dump(&no_permission, &policy, DiagnosticPlatform::Linux, current),
        Err(CoreDumpValidationError::PermissionNotGranted)
    ));
    no_permission.permission = CoreDumpPermissionGate::Denied;
    assert!(matches!(
        plan_core_dump(&no_permission, &policy, DiagnosticPlatform::Linux, current),
        Err(CoreDumpValidationError::PermissionNotGranted)
    ));

    let mut unconfirmed = request.clone();
    unconfirmed.confirmation = CoreDumpConfirmation {
        acknowledged: false,
        target,
        token: CoreDumpConfirmationToken::expected_for(target),
    };
    assert!(matches!(
        plan_core_dump(&unconfirmed, &policy, DiagnosticPlatform::Linux, current),
        Err(CoreDumpValidationError::ConfirmationRequired)
    ));

    let mut wrong_target = request.clone();
    wrong_target.confirmation = confirmed(key(99, 77));
    assert!(matches!(
        plan_core_dump(&wrong_target, &policy, DiagnosticPlatform::Linux, current),
        Err(CoreDumpValidationError::ConfirmationTargetMismatch)
    ));

    let mut wrong_token = request.clone();
    wrong_token.confirmation.token = CoreDumpConfirmationToken::expected_for(key(99, 77));
    assert!(matches!(
        plan_core_dump(&wrong_token, &policy, DiagnosticPlatform::Linux, current),
        Err(CoreDumpValidationError::ConfirmationTokenMismatch)
    ));

    assert!(matches!(
        plan_core_dump(&request, &policy, DiagnosticPlatform::Linux, None),
        Err(CoreDumpValidationError::IdentityUnverified)
    ));
    assert!(matches!(
        plan_core_dump(
            &request,
            &policy,
            DiagnosticPlatform::Linux,
            Some(identity(42, 78))
        ),
        Err(CoreDumpValidationError::IdentityMismatch)
    ));

    let plan = plan_core_dump(&request, &policy, DiagnosticPlatform::Linux, current)
        .expect("valid confirmed request plans");
    assert_eq!(plan.target, target);
    assert_eq!(plan.destination, destination().path);
    assert_eq!(plan.platform, DiagnosticPlatform::Linux);
    assert_eq!(plan.permission, CoreDumpPermissionGate::Granted);
    assert!(plan.rollback.remove_partial_on_failure);
    assert!(plan.rollback.remove_on_cancel);
    assert_eq!(plan.audit, audit());
    assert_eq!(
        plan_core_dump(
            &request,
            &policy,
            DiagnosticPlatform::Windows,
            Some(identity(42, 77))
        )
        .expect("windows plans in the pure model")
        .platform,
        DiagnosticPlatform::Windows
    );

    let encoded = serde_json::to_string(&request).expect("core dump request serializes");
    let decoded: CoreDumpRequest =
        serde_json::from_str(&encoded).expect("core dump request deserializes");
    assert_eq!(decoded, request);
}

#[test]
fn core_dump_validates_destination_limits_and_audit_fields() {
    let target = key(42, 77);
    let policy = enabled_policy();
    let current = Some(identity(42, 77));

    let controlled = dest(
        "/srv/taskforest-dumps/taskforest-coredump-42.core",
        CoreDumpDestinationKind::ControlledTemp,
    );
    assert_eq!(validate_dest(&controlled), Ok(()));
    assert_eq!(
        validate_dest(&dest("", CoreDumpDestinationKind::UserSelected)),
        Err(CoreDumpDestinationIssue::Empty)
    );
    assert_eq!(
        validate_dest(&dest(
            "relative/core.42",
            CoreDumpDestinationKind::UserSelected
        )),
        Err(CoreDumpDestinationIssue::NotAbsolute)
    );
    assert_eq!(
        validate_dest(&dest("/", CoreDumpDestinationKind::UserSelected)),
        Err(CoreDumpDestinationIssue::MissingFileName)
    );
    assert_eq!(
        validate_dest(&dest(
            "/srv/taskforest-dumps/../core.42",
            CoreDumpDestinationKind::UserSelected
        )),
        Err(CoreDumpDestinationIssue::ParentTraversal)
    );
    assert_eq!(
        validate_dest(&dest(
            "/srv/taskforest-dumps/core\n42",
            CoreDumpDestinationKind::UserSelected
        )),
        Err(CoreDumpDestinationIssue::ControlCharacter)
    );
    assert_eq!(
        validate_dest(&dest(
            "/srv/taskforest-dumps/core.42",
            CoreDumpDestinationKind::ControlledTemp
        )),
        Err(CoreDumpDestinationIssue::ControlledTempPrefix)
    );

    let mut request = valid_core_dump_request();
    request.limits.max_size_bytes = 0;
    assert!(matches!(
        plan_core_dump(&request, &policy, DiagnosticPlatform::Linux, current),
        Err(CoreDumpValidationError::InvalidLimits {
            field: CoreDumpLimitField::MaxSizeBytes
        })
    ));
    request.limits = CoreDumpLimits {
        max_size_bytes: u64::MAX,
        timeout_ms: 0,
    };
    assert!(matches!(
        plan_core_dump(&request, &policy, DiagnosticPlatform::Linux, current),
        Err(CoreDumpValidationError::InvalidLimits {
            field: CoreDumpLimitField::TimeoutMs
        })
    ));
    request.limits = CoreDumpLimits {
        max_size_bytes: u64::MAX,
        timeout_ms: u64::MAX,
    };
    let clamped = plan_core_dump(&request, &policy, DiagnosticPlatform::Linux, current)
        .expect("huge limits clamp");
    assert_eq!(clamped.limits.max_size_bytes, MAX_CORE_DUMP_MAX_BYTES);
    assert_eq!(clamped.limits.timeout_ms, MAX_CORE_DUMP_TIMEOUT_MS);

    let mut bad_audit = valid_core_dump_request();
    bad_audit.audit = CoreDumpAudit {
        request_id: String::new(),
        requested_by: "operator".to_owned(),
        requested_at_ms: 0,
        reason: None,
    };
    assert!(matches!(
        plan_core_dump(&bad_audit, &policy, DiagnosticPlatform::Linux, current),
        Err(CoreDumpValidationError::InvalidAuditField {
            field: CoreDumpAuditField::RequestId
        })
    ));
    let mut long_reason = valid_core_dump_request();
    long_reason.audit.reason = Some("x".repeat(MAX_CORE_DUMP_AUDIT_TEXT_CHARS + 1));
    assert!(matches!(
        plan_core_dump(&long_reason, &policy, DiagnosticPlatform::Linux, current),
        Err(CoreDumpValidationError::InvalidAuditField {
            field: CoreDumpAuditField::Reason
        })
    ));
    let default_request = new_core_dump_request(target, destination(), audit());
    assert_eq!(
        default_request.permission,
        CoreDumpPermissionGate::NotGranted
    );
    assert!(!default_request.confirmation.acknowledged);
}

#[test]
fn platform_support_helpers_mark_unsupported_platforms_typed() {
    assert_eq!(
        sampling_platform_support(DiagnosticPlatform::Linux),
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(
        sampling_platform_support(DiagnosticPlatform::Windows),
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        sampling_platform_support(DiagnosticPlatform::MacOs),
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        core_dump_platform_support(DiagnosticPlatform::Linux),
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(
        core_dump_platform_support(DiagnosticPlatform::Windows),
        DiagnosticEvidenceState::Observed
    );
    assert_eq!(
        core_dump_platform_support(DiagnosticPlatform::MacOs),
        DiagnosticEvidenceState::Unsupported
    );
}
