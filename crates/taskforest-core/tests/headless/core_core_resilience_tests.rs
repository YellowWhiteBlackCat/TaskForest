//! test-intent: behavior
//!
//! Crash, restart and upgrade resilience behavior tests (OPS-0905): ownership
//! locks, restart classification and recovery, config migration / downgrade
//! refusal / rollback verification, reconnect staleness and the bounded audit
//! log.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::*;
use crate::core::process::ProcessLiveKey;

fn instance(text: &str) -> InstanceId {
    InstanceId::new(text).expect("valid instance id")
}

fn snapshot(text: &str) -> SnapshotId {
    SnapshotId::new(text).expect("valid snapshot id")
}

fn process(pid: u32, start_token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, start_token).expect("valid process identity")
}

fn generation(value: u64) -> LockGeneration {
    LockGeneration::new(value).expect("valid lock generation")
}

fn round_trip<T>(value: &T) -> T
where
    T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
{
    let encoded = serde_json::to_string(value).expect("serializes");
    let decoded: T = serde_json::from_str(&encoded).expect("decodes");
    assert_eq!(&decoded, value);
    decoded
}

fn doc(version: u32, entries: &[(&str, ConfigValue)]) -> ConfigDocument {
    let values = entries
        .iter()
        .map(|(key, value)| ((*key).to_string(), value.clone()))
        .collect();
    ConfigDocument::new(version, values).expect("valid config document")
}

fn text(value: &str) -> ConfigValue {
    ConfigValue::Text(value.to_string())
}

fn int(value: i64) -> ConfigValue {
    ConfigValue::Integer(value)
}

fn rename(from: &str, to: &str) -> MigrationOp {
    MigrationOp::RenameKey {
        from: from.to_string(),
        to: to.to_string(),
    }
}

fn remove(key: &str) -> MigrationOp {
    MigrationOp::RemoveKey {
        key: key.to_string(),
    }
}

fn insert_default(key: &str, value: ConfigValue) -> MigrationOp {
    MigrationOp::InsertDefault {
        key: key.to_string(),
        value,
    }
}

fn step(from_version: u32, to_version: u32, op: MigrationOp) -> MigrationStep {
    MigrationStep::new(from_version, to_version, op).expect("valid migration step")
}

fn acquire(
    controller: &mut LockController,
    id: &str,
    owner: ProcessLiveKey,
    observation: OwnerObservation,
    at_ms: u64,
) -> LockAcquireOutcome {
    controller
        .acquire(instance(id), owner, observation, at_ms)
        .expect("acquire outcome")
}

fn steal(
    controller: &mut LockController,
    id: &str,
    owner: ProcessLiveKey,
    observation: OwnerObservation,
    at_ms: u64,
) -> LockStealOutcome {
    controller
        .steal_stale(instance(id), owner, observation, at_ms)
        .expect("steal outcome")
}

fn release(
    controller: &mut LockController,
    id: &str,
    owner: ProcessLiveKey,
    generation: LockGeneration,
) -> LockReleaseOutcome {
    controller.release(instance(id), owner, generation)
}

fn history() -> HistoryCheckpoint {
    HistoryCheckpoint {
        sample_count: 42,
        latest_sample_at_ms: Some(9_000),
        gap_count: 1,
    }
}

fn alerts() -> AlertsCheckpoint {
    AlertsCheckpoint {
        active_alert_count: 2,
        acknowledged_count: 1,
        last_alert_at_ms: Some(8_500),
    }
}

fn config() -> ConfigCheckpoint {
    ConfigCheckpoint {
        schema_version: 3,
        revision: 7,
    }
}

fn sealed(
    clean_shutdown_at_ms: Option<u64>,
    history: PersistedSection<HistoryCheckpoint>,
    alerts: PersistedSection<AlertsCheckpoint>,
    config: PersistedSection<ConfigCheckpoint>,
) -> PersistedRunState {
    PersistedRunState::seal(
        RECOVERY_SCHEMA_VERSION,
        clean_shutdown_at_ms,
        history,
        alerts,
        config,
    )
}

fn full(clean_shutdown_at_ms: Option<u64>) -> PersistedRunState {
    sealed(
        clean_shutdown_at_ms,
        PersistedSection::present(history()),
        PersistedSection::present(alerts()),
        PersistedSection::present(config()),
    )
}

fn restart(liveness: PriorOwnerLiveness) -> RestartObservation {
    RestartObservation {
        instance_id: instance("node-a"),
        snapshot_id: snapshot("snap-1"),
        at_ms: 10_000,
        prior_owner_liveness: liveness,
        observed_config_revision: None,
    }
}

fn observation(
    at_ms: u64,
    connection: ConnectionState,
    revision: Option<u64>,
) -> ReconnectObservation {
    ReconnectObservation {
        at_ms,
        connection,
        observed_revision: revision,
    }
}

#[test]
fn identifiers_and_generations_validate_and_round_trip() {
    assert_eq!(InstanceId::new(""), Err(ResilienceError::EmptyIdentifier));
    assert_eq!(
        InstanceId::new(" padded"),
        Err(ResilienceError::IdentifierNotTrimmed)
    );
    assert_eq!(
        InstanceId::new("x".repeat(MAX_INSTANCE_ID_CHARS + 1)),
        Err(ResilienceError::InstanceIdTooLong {
            max_chars: MAX_INSTANCE_ID_CHARS
        })
    );
    assert_eq!(instance("node-1").as_str(), "node-1");
    assert_eq!(SnapshotId::new(""), Err(ResilienceError::EmptyIdentifier));
    assert_eq!(
        SnapshotId::new(" snap"),
        Err(ResilienceError::IdentifierNotTrimmed)
    );
    assert_eq!(
        SnapshotId::new("s".repeat(MAX_SNAPSHOT_ID_CHARS + 1)),
        Err(ResilienceError::SnapshotIdTooLong {
            max_chars: MAX_SNAPSHOT_ID_CHARS
        })
    );
    assert_eq!(snapshot("snap-1").as_str(), "snap-1");
    let encoded = serde_json::to_string(&instance("node-1")).expect("instance serializes");
    assert_eq!(encoded, "\"node-1\"");
    assert_eq!(round_trip(&instance("node-1")), instance("node-1"));
    assert!(serde_json::from_str::<InstanceId>("\"\"").is_err());
    assert!(serde_json::from_str::<InstanceId>("\" padded\"").is_err());
    assert!(serde_json::from_str::<SnapshotId>("\"\"").is_err());
    assert_eq!(
        LockGeneration::new(0),
        Err(ResilienceError::LockGenerationZero)
    );
    assert_eq!(generation(7).value(), 7);
    assert!(serde_json::from_str::<LockGeneration>("0").is_err());
    assert_eq!(round_trip(&generation(5)), generation(5));
    assert!(!ResilienceError::LockGenerationZero.to_string().is_empty());
}

#[test]
fn recovery_audit_log_is_bounded_deterministic_and_round_trips() {
    assert_eq!(
        RecoveryAuditLog::new(0),
        Err(ResilienceError::AuditCapacityZero)
    );
    let mut log = RecoveryAuditLog::new(2).expect("valid capacity");
    assert!(log.is_empty());
    log.record(10, RecoveryAuditKind::RecoveryStarted, "one")
        .expect("record");
    log.record(20, RecoveryAuditKind::SectionRecovered, "two")
        .expect("record");
    log.record(30, RecoveryAuditKind::RecoveryCompleted, "three")
        .expect("record");
    assert_eq!(log.len(), 2);
    assert_eq!(
        log.entries()
            .iter()
            .map(|entry| entry.sequence)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert_eq!(log.entries()[0].detail, "two");
    assert_eq!(log.entries()[1].detail, "three");
    assert_eq!(log.validate(), Ok(()));
    let decoded: RecoveryAuditLog = round_trip(&log);
    assert_eq!(decoded.validate(), Ok(()));

    let decreasing = r#"{"capacity": 2, "next_sequence": 3, "entries": [
        {"sequence": 2, "at_ms": 10, "kind": "RecoveryStarted", "detail": "a"},
        {"sequence": 1, "at_ms": 11, "kind": "RecoveryCompleted", "detail": "b"}]}"#;
    let decreasing: RecoveryAuditLog = serde_json::from_str(decreasing).expect("shape decodes");
    assert_eq!(
        decreasing.validate(),
        Err(ResilienceError::AuditSequenceNotIncreasing {
            previous: 2,
            attempted: 1
        })
    );

    let oversized = r#"{"capacity": 1, "next_sequence": 3, "entries": [
        {"sequence": 1, "at_ms": 10, "kind": "RecoveryStarted", "detail": "a"},
        {"sequence": 2, "at_ms": 11, "kind": "RecoveryCompleted", "detail": "b"}]}"#;
    let oversized: RecoveryAuditLog = serde_json::from_str(oversized).expect("shape decodes");
    assert_eq!(
        oversized.validate(),
        Err(ResilienceError::AuditCapacityExceeded {
            capacity: 1,
            entries: 2
        })
    );
}

#[test]
fn lock_acquire_release_tracks_generation_and_rejects_non_owner() {
    let mut controller = LockController::new();
    assert_eq!(controller.current(), None);
    assert_eq!(controller.detect_stale(OwnerObservation::NotAlive), None);

    let owner = process(100, 5_000);
    let LockAcquireOutcome::Acquired { descriptor } = acquire(
        &mut controller,
        "alpha",
        owner,
        OwnerObservation::Unknown,
        1_000,
    ) else {
        panic!("free lock must be acquired");
    };
    assert_eq!(descriptor.instance_id, instance("alpha"));
    assert_eq!(descriptor.owner, owner);
    assert_eq!(descriptor.generation, generation(1));
    assert_eq!(descriptor.acquired_at_ms, 1_000);
    assert_eq!(controller.current(), Some(&descriptor));

    let other_owner = process(200, 6_000);
    assert_eq!(
        acquire(
            &mut controller,
            "beta",
            other_owner,
            OwnerObservation::Alive(owner),
            2_000
        ),
        LockAcquireOutcome::Conflict {
            current: descriptor.clone(),
            reason: LockConflictReason::OwnerLive
        }
    );

    for (id, candidate, generation_try) in [
        ("alpha", owner, generation(2)),
        ("beta", owner, generation(1)),
        ("alpha", other_owner, generation(1)),
    ] {
        assert_eq!(
            release(&mut controller, id, candidate, generation_try),
            LockReleaseOutcome::NotOwner {
                current: descriptor.clone()
            }
        );
    }
    assert_eq!(
        release(&mut controller, "alpha", owner, generation(1)),
        LockReleaseOutcome::Released {
            descriptor: descriptor.clone()
        }
    );
    assert_eq!(controller.current(), None);
    assert_eq!(
        release(&mut controller, "alpha", owner, generation(1)),
        LockReleaseOutcome::NotHeld
    );

    let LockAcquireOutcome::Acquired { descriptor: next } = acquire(
        &mut controller,
        "beta",
        other_owner,
        OwnerObservation::NotAlive,
        3_000,
    ) else {
        panic!("free lock must be acquired");
    };
    assert_eq!(next.generation, generation(2));
    assert_eq!(next.instance_id, instance("beta"));
    assert_eq!(next.owner, other_owner);
}

#[test]
fn lock_never_silently_takes_over_live_or_unknown_owner() {
    let mut controller = LockController::new();
    let owner = process(100, 5_000);
    let LockAcquireOutcome::Acquired { descriptor } = acquire(
        &mut controller,
        "alpha",
        owner,
        OwnerObservation::Unknown,
        1_000,
    ) else {
        panic!("free lock must be acquired");
    };
    let challenger = process(200, 6_000);

    assert_eq!(
        acquire(
            &mut controller,
            "beta",
            challenger,
            OwnerObservation::Alive(owner),
            2_000
        ),
        LockAcquireOutcome::Conflict {
            current: descriptor.clone(),
            reason: LockConflictReason::OwnerLive
        }
    );
    assert_eq!(
        steal(
            &mut controller,
            "beta",
            challenger,
            OwnerObservation::Alive(owner),
            2_000
        ),
        LockStealOutcome::Conflict {
            current: descriptor.clone(),
            reason: LockConflictReason::OwnerLive
        }
    );
    assert_eq!(
        steal(
            &mut controller,
            "beta",
            challenger,
            OwnerObservation::Unknown,
            2_000
        ),
        LockStealOutcome::Conflict {
            current: descriptor.clone(),
            reason: LockConflictReason::OwnerLivenessUnknown
        }
    );
    assert_eq!(controller.current(), Some(&descriptor));

    let reused_pid_owner = process(100, 9_999);
    assert_eq!(
        controller.detect_stale(OwnerObservation::Alive(reused_pid_owner)),
        Some(LockStaleReason::OwnerIdentityChanged {
            observed: reused_pid_owner
        })
    );
    assert_eq!(
        controller.detect_stale(OwnerObservation::Alive(owner)),
        None
    );
    assert_eq!(
        controller.detect_stale(OwnerObservation::NotAlive),
        Some(LockStaleReason::OwnerExited)
    );
    assert_eq!(
        acquire(
            &mut controller,
            "beta",
            challenger,
            OwnerObservation::NotAlive,
            3_000
        ),
        LockAcquireOutcome::Conflict {
            current: descriptor.clone(),
            reason: LockConflictReason::Stale(LockStaleReason::OwnerExited)
        }
    );
    assert_eq!(controller.current(), Some(&descriptor));
}

#[test]
fn lock_steal_requires_stale_proof_and_advances_generation() {
    let mut controller = LockController::new();
    let original_owner = process(100, 5_000);
    let LockAcquireOutcome::Acquired { descriptor: first } = acquire(
        &mut controller,
        "alpha",
        original_owner,
        OwnerObservation::Unknown,
        1_000,
    ) else {
        panic!("free lock must be acquired");
    };

    let new_owner = process(200, 6_000);
    let LockStealOutcome::Stolen {
        previous,
        descriptor: second,
        stale_reason,
    } = steal(
        &mut controller,
        "beta",
        new_owner,
        OwnerObservation::NotAlive,
        2_000,
    )
    else {
        panic!("proven stale lock must be stolen");
    };
    assert_eq!(previous, first);
    assert_eq!(stale_reason, LockStaleReason::OwnerExited);
    assert_eq!(second.instance_id, instance("beta"));
    assert_eq!(second.owner, new_owner);
    assert_eq!(second.generation, generation(2));
    assert_eq!(controller.current(), Some(&second));

    let reused = process(200, 7_000);
    let third_owner = process(300, 8_000);
    let LockStealOutcome::Stolen {
        previous: previous_again,
        descriptor: third,
        stale_reason: reason_again,
    } = steal(
        &mut controller,
        "gamma",
        third_owner,
        OwnerObservation::Alive(reused),
        3_000,
    )
    else {
        panic!("reused pid must prove stale");
    };
    assert_eq!(previous_again, second);
    assert_eq!(
        reason_again,
        LockStaleReason::OwnerIdentityChanged { observed: reused }
    );
    assert_eq!(third.generation, generation(3));
    assert_eq!(third.instance_id, instance("gamma"));
    assert_eq!(third.owner, third_owner);
    let _: LockDescriptor = round_trip(&third);

    assert!(matches!(
        release(&mut controller, "gamma", third_owner, generation(3)),
        LockReleaseOutcome::Released { .. }
    ));
    assert_eq!(
        steal(
            &mut controller,
            "delta",
            process(400, 9_000),
            OwnerObservation::NotAlive,
            4_000
        ),
        LockStealOutcome::NoLock
    );
}

#[test]
fn recovery_classifies_clean_exit_and_recovers_all_sections() {
    let persisted = full(Some(9_000));
    let decoded: PersistedRunState = round_trip(&persisted);
    assert!(decoded.verify_integrity());

    let result = recover_prior_run(&persisted, &restart(PriorOwnerLiveness::NotLive));
    assert_eq!(result.outcome, RecoveryOutcome::CleanExit);
    assert_eq!(result.corrupt_reason, None);
    assert_eq!(result.state.history, SectionRecovery::Recovered(history()));
    assert_eq!(result.state.alerts, SectionRecovery::Recovered(alerts()));
    assert_eq!(result.state.config, SectionRecovery::Recovered(config()));
    assert!(result.state.gaps.is_empty());
    assert!(result.state.stale_markers.is_empty());
    assert_eq!(result.receipt.instance_id, instance("node-a"));
    assert_eq!(result.receipt.outcome, RecoveryOutcome::CleanExit);
    assert_eq!(result.receipt.recovered_sections, 3);
    assert_eq!(result.receipt.gap_count, 0);
    assert_eq!(result.receipt.stale_marker_count, 0);
    assert_eq!(result.receipt.audit_snapshot_id, snapshot("snap-1"));
    assert_eq!(result.receipt.at_ms, 10_000);
    assert_eq!(result.audit.len(), 5);
    assert!(
        result
            .audit
            .entries()
            .windows(2)
            .all(|pair| pair[0].sequence < pair[1].sequence)
    );
    assert!(result.audit.len() <= MAX_RECOVERY_AUDIT_ENTRIES);
    assert_eq!(result.audit.validate(), Ok(()));
    let _: RecoveryResult = round_trip(&result);
}

#[test]
fn recovery_classifies_crash_and_unknown_from_evidence() {
    let persisted = full(None);

    let crashed = recover_prior_run(&persisted, &restart(PriorOwnerLiveness::NotLive));
    assert_eq!(crashed.outcome, RecoveryOutcome::Crashed);
    assert!(crashed.state.stale_markers.is_empty());

    let live = recover_prior_run(&persisted, &restart(PriorOwnerLiveness::Live));
    assert_eq!(live.outcome, RecoveryOutcome::Unknown);
    assert_eq!(live.receipt.stale_marker_count, 1);
    assert_eq!(live.state.stale_markers[0].reason, StaleReason::OwnerStale);
    assert_eq!(
        live.state.stale_markers[0].last_known_revision,
        config().revision
    );

    let unknown = recover_prior_run(&persisted, &restart(PriorOwnerLiveness::Unknown));
    assert_eq!(unknown.outcome, RecoveryOutcome::Unknown);
    assert!(unknown.state.stale_markers.is_empty());

    let mut advanced_observation = restart(PriorOwnerLiveness::NotLive);
    advanced_observation.observed_config_revision = Some(config().revision + 1);
    let advanced = recover_prior_run(&persisted, &advanced_observation);
    assert_eq!(advanced.outcome, RecoveryOutcome::Crashed);
    assert_eq!(advanced.state.stale_markers.len(), 1);
    assert_eq!(
        advanced.state.stale_markers[0].reason,
        StaleReason::RevisionAdvanced
    );
    assert_eq!(
        advanced.state.stale_markers[0].last_known_revision,
        config().revision
    );
}

#[test]
fn recovery_preserves_readable_sections_and_records_typed_gaps() {
    let persisted = sealed(
        None,
        PersistedSection::present(history()),
        PersistedSection::Missing,
        PersistedSection::Truncated,
    );
    let result = recover_prior_run(&persisted, &restart(PriorOwnerLiveness::NotLive));
    assert_eq!(result.outcome, RecoveryOutcome::Crashed);
    assert_eq!(result.state.history, SectionRecovery::Recovered(history()));
    assert_eq!(
        result.state.alerts,
        SectionRecovery::Gap(RecoveryGapReason::Missing)
    );
    assert_eq!(
        result.state.config,
        SectionRecovery::Gap(RecoveryGapReason::Truncated)
    );
    assert_eq!(result.state.gaps.len(), 2);
    assert_eq!(result.state.gaps[0].section, RecoverySection::Alerts);
    assert_eq!(result.state.gaps[0].reason, RecoveryGapReason::Missing);
    assert_eq!(result.state.gaps[1].section, RecoverySection::Config);
    assert_eq!(result.state.gaps[1].reason, RecoveryGapReason::Truncated);
    assert_eq!(result.receipt.recovered_sections, 1);
    assert_eq!(result.receipt.gap_count, 2);

    let tampered_alerts = PersistedSection::Present {
        payload: alerts(),
        integrity_marker: "not-the-marker".to_string(),
    };
    let persisted = sealed(
        Some(9_000),
        PersistedSection::present(history()),
        tampered_alerts,
        PersistedSection::Unreadable,
    );
    let result = recover_prior_run(&persisted, &restart(PriorOwnerLiveness::NotLive));
    assert_eq!(result.outcome, RecoveryOutcome::CleanExit);
    assert_eq!(result.state.history, SectionRecovery::Recovered(history()));
    assert_eq!(
        result.state.alerts,
        SectionRecovery::Gap(RecoveryGapReason::IntegrityMismatch)
    );
    assert_eq!(
        result.state.config,
        SectionRecovery::Gap(RecoveryGapReason::Unreadable)
    );
    assert_eq!(result.receipt.recovered_sections, 1);
    assert_eq!(result.receipt.gap_count, 2);
    assert!(result.state.stale_markers.is_empty());
}

#[test]
fn recovery_marks_corrupt_envelope_and_schema_without_resetting_readable_sections() {
    let mut tampered = full(Some(9_000));
    tampered.clean_shutdown_at_ms = None;
    let result = recover_prior_run(&tampered, &restart(PriorOwnerLiveness::NotLive));
    assert_eq!(result.outcome, RecoveryOutcome::Corrupt);
    assert_eq!(
        result.corrupt_reason,
        Some(CorruptReason::IntegrityMismatch)
    );
    assert_eq!(result.receipt.outcome, RecoveryOutcome::Corrupt);
    assert_eq!(result.state.history, SectionRecovery::Recovered(history()));
    assert_eq!(result.state.alerts, SectionRecovery::Recovered(alerts()));
    assert_eq!(result.state.config, SectionRecovery::Recovered(config()));
    assert_eq!(result.receipt.recovered_sections, 3);
    assert!(result.state.gaps.is_empty());
    assert_eq!(result.state.stale_markers.len(), 1);
    assert_eq!(
        result.state.stale_markers[0].reason,
        StaleReason::IntegrityRetry
    );
    assert!(
        result
            .audit
            .entries()
            .iter()
            .any(|entry| entry.kind == RecoveryAuditKind::IntegrityCheckFailed)
    );

    let persisted = PersistedRunState::seal(
        RECOVERY_SCHEMA_VERSION + 1,
        Some(9_000),
        PersistedSection::present(history()),
        PersistedSection::present(alerts()),
        PersistedSection::present(config()),
    );
    let result = recover_prior_run(&persisted, &restart(PriorOwnerLiveness::NotLive));
    assert_eq!(result.outcome, RecoveryOutcome::Corrupt);
    assert_eq!(
        result.corrupt_reason,
        Some(CorruptReason::UnsupportedSchemaVersion {
            found: RECOVERY_SCHEMA_VERSION + 1,
            expected: RECOVERY_SCHEMA_VERSION
        })
    );
    assert_eq!(result.state.history, SectionRecovery::Recovered(history()));
    assert_eq!(result.receipt.recovered_sections, 3);
    assert!(result.state.stale_markers.is_empty());
}

#[test]
fn config_migration_is_stepwise_and_preserves_original_on_failure() {
    let original = doc(
        1,
        &[("theme", text("dark")), ("legacy", ConfigValue::Bool(true))],
    );
    let steps = vec![
        step(1, 2, rename("legacy", "renamed")),
        step(2, 3, insert_default("interval", int(5))),
        step(3, 4, remove("theme")),
    ];

    let result = migrate_config(original.clone(), &steps, 4).expect("migration succeeds");
    assert_eq!(result.document.schema_version, 4);
    assert_eq!(result.applied_steps.len(), 3);
    assert_eq!(
        result.document.values.get("renamed"),
        Some(&ConfigValue::Bool(true))
    );
    assert_eq!(result.document.values.get("interval"), Some(&int(5)));
    assert!(!result.document.values.contains_key("theme"));
    assert!(!result.document.values.contains_key("legacy"));

    let unchanged = migrate_config(original.clone(), &steps, 1).expect("same version is a no-op");
    assert_eq!(unchanged.document, original);
    assert!(unchanged.applied_steps.is_empty());

    let missing_step =
        migrate_config(original.clone(), &steps[..1], 3).expect_err("missing step must fail");
    assert_eq!(missing_step.original, original);
    assert_eq!(missing_step.failed_step, None);
    assert_eq!(
        missing_step.reason,
        MigrationStepFailureReason::MissingStep {
            from_version: 2,
            to_version: 3
        }
    );

    let missing_source_step = step(1, 2, rename("missing", "x"));
    let missing_source = migrate_config(original.clone(), &[missing_source_step.clone()], 2)
        .expect_err("missing source must fail");
    assert_eq!(missing_source.original, original);
    assert_eq!(
        missing_source.failed_step.as_deref(),
        Some(&missing_source_step)
    );
    assert_eq!(
        missing_source.reason,
        MigrationStepFailureReason::MissingSourceKey {
            key: "missing".to_string()
        }
    );

    let conflict = doc(1, &[("a", int(1)), ("b", int(2))]);
    let conflict_step = step(1, 2, rename("a", "b"));
    let target_exists = migrate_config(conflict.clone(), &[conflict_step], 2)
        .expect_err("target key must not be overwritten");
    assert_eq!(target_exists.original, conflict);
    assert_eq!(
        target_exists.reason,
        MigrationStepFailureReason::TargetKeyExists {
            key: "b".to_string()
        }
    );

    assert_eq!(
        MigrationStep::new(1, 3, remove("x")),
        Err(ResilienceError::NonSequentialMigrationStep {
            from_version: 1,
            to_version: 3
        })
    );
    assert_eq!(
        MigrationStep::new(0, 1, remove("x")),
        Err(ResilienceError::InvalidSchemaVersion { version: 0 })
    );
    assert_eq!(
        ConfigDocument::new(0, BTreeMap::new()),
        Err(ResilienceError::InvalidSchemaVersion { version: 0 })
    );

    let manual_step = MigrationStep {
        from_version: 1,
        to_version: 3,
        op: remove("x"),
    };
    let non_sequential = migrate_config(original.clone(), &[manual_step.clone()], 3)
        .expect_err("non-sequential step must fail");
    assert_eq!(non_sequential.original, original);
    assert_eq!(non_sequential.failed_step.as_deref(), Some(&manual_step));
    assert_eq!(
        non_sequential.reason,
        MigrationStepFailureReason::NonSequentialStep {
            from_version: 1,
            to_version: 3
        }
    );

    let upgraded_v2 = migrate_config(original.clone(), &steps[..1], 2)
        .expect("v2 migration")
        .document;
    let backwards =
        migrate_config(upgraded_v2.clone(), &steps, 1).expect_err("migration cannot go backwards");
    assert_eq!(backwards.original, upgraded_v2);
    assert_eq!(
        backwards.reason,
        MigrationStepFailureReason::InvalidTargetVersion {
            current: 2,
            target: 1
        }
    );

    let overridden = doc(1, &[("interval", int(99))]);
    let default_step = step(1, 2, insert_default("interval", int(5)));
    let preserved = migrate_config(overridden, &[default_step], 2).expect("migration succeeds");
    assert_eq!(preserved.document.values.get("interval"), Some(&int(99)));
}

#[test]
fn downgrade_is_refused_unless_an_explicit_supported_path_exists() {
    let pre = doc(1, &[("legacy", ConfigValue::Bool(true))]);
    let upgrade_step = step(1, 2, rename("legacy", "renamed"));
    let upgraded = migrate_config(pre.clone(), &[upgrade_step], 2)
        .expect("upgrade")
        .document;

    let refused = apply_downgrade(upgraded.clone(), 1, &DowngradePolicy::default())
        .expect_err("default policy must refuse downgrade");
    assert_eq!(refused.original, upgraded);
    assert_eq!(refused.failed_step, None);
    assert_eq!(
        refused.reason,
        MigrationStepFailureReason::DowngradeRefused {
            from_version: 2,
            to_version: 1
        }
    );

    let supported = DowngradePolicy::AllowSupported(vec![SupportedDowngrade {
        from_version: 2,
        to_version: 1,
        op: rename("renamed", "legacy"),
    }]);
    let downgraded =
        apply_downgrade(upgraded, 1, &supported).expect("explicit supported path must run");
    assert_eq!(downgraded.document, pre);
    assert_eq!(downgraded.applied_steps.len(), 1);

    let partial = DowngradePolicy::AllowSupported(vec![SupportedDowngrade {
        from_version: 3,
        to_version: 2,
        op: remove("extra"),
    }]);
    let doc3 = doc(3, &[("a", int(1))]);
    let partial_refusal =
        apply_downgrade(doc3.clone(), 1, &partial).expect_err("incomplete path must be refused");
    assert_eq!(partial_refusal.original, doc3);
    assert_eq!(
        partial_refusal.reason,
        MigrationStepFailureReason::DowngradeRefused {
            from_version: 2,
            to_version: 1
        }
    );

    let non_sequential = DowngradePolicy::AllowSupported(vec![SupportedDowngrade {
        from_version: 3,
        to_version: 1,
        op: remove("a"),
    }]);
    let refused_non_sequential = apply_downgrade(doc3.clone(), 1, &non_sequential)
        .expect_err("non-stepwise downgrade must be refused");
    assert_eq!(refused_non_sequential.original, doc3);
    assert_eq!(
        refused_non_sequential.reason,
        MigrationStepFailureReason::DowngradeRefused {
            from_version: 3,
            to_version: 1
        }
    );
}

#[test]
fn rollback_plan_references_pre_upgrade_snapshot_and_verifies() {
    let pre = doc(1, &[("interval", int(10))]);
    let same = doc(1, &[("interval", int(10))]);
    let different = doc(1, &[("interval", int(11))]);
    assert_eq!(pre.digest(), same.digest());
    assert_eq!(pre.digest().len(), 64);
    assert_ne!(pre.digest(), different.digest());

    let reference = SnapshotReference::capture(snapshot("pre-upgrade"), &pre);
    assert_eq!(reference.snapshot_id, snapshot("pre-upgrade"));
    assert_eq!(reference.schema_version, 1);
    assert_eq!(reference.document_digest, pre.digest());

    let result = migrate_config(
        pre.clone(),
        &[step(1, 2, insert_default("theme", text("dark")))],
        2,
    )
    .expect("upgrade");
    let plan = UpgradeRollbackPlan::from_migration(reference.clone(), &result);
    assert_eq!(plan.from_version, 1);
    assert_eq!(plan.to_version, 2);
    assert_eq!(plan.pre_upgrade_snapshot, reference);
    assert_eq!(plan.applied_steps, result.applied_steps);

    assert_eq!(
        verify_rollback(&plan, &ObservedState::new(pre.clone())),
        RollbackVerification::Verified
    );

    let upgraded_state = ObservedState::new(result.document.clone());
    let RollbackVerification::Mismatch { mismatches } = verify_rollback(&plan, &upgraded_state)
    else {
        panic!("upgraded state must not verify as rolled back");
    };
    assert!(mismatches.contains(&RollbackMismatch::SchemaVersion {
        expected: 1,
        observed: 2
    }));
    assert!(mismatches.iter().any(|mismatch| matches!(
        mismatch,
        RollbackMismatch::DocumentDigest { expected, .. } if *expected == reference.document_digest
    )));

    let RollbackVerification::Mismatch { mismatches } =
        verify_rollback(&plan, &ObservedState::new(different))
    else {
        panic!("different values must not verify as rolled back");
    };
    assert_eq!(mismatches.len(), 1);
    assert!(matches!(
        mismatches[0],
        RollbackMismatch::DocumentDigest { .. }
    ));
}

#[test]
fn reconnect_starts_stale_and_never_fabricates_freshness() {
    let mut state = ReconnectState::new();
    let initial = state.projection();
    assert_eq!(initial.connection, ConnectionState::Unknown);
    assert_eq!(initial.last_known_revision, 0);
    assert!(!initial.freshness.is_fresh());
    assert_eq!(
        initial.gap.as_ref().map(|gap| gap.reason),
        Some(ReconnectGapReason::UnknownConnection)
    );

    let outcome = state.observe(&observation(100, ConnectionState::Connected, Some(1)));
    assert_eq!(outcome, ReconnectOutcome::Fresh { revision: 1 });
    let fresh = state.projection();
    assert_eq!(fresh.freshness, Freshness::Fresh { revision: 1 });
    assert!(fresh.freshness.is_fresh());
    assert_eq!(fresh.gap, None);
    assert_eq!(fresh.last_known_revision, 1);
    assert_eq!(fresh.last_observation_at_ms, 100);

    let outcome = state.observe(&observation(200, ConnectionState::Connected, Some(2)));
    assert_eq!(outcome, ReconnectOutcome::Fresh { revision: 2 });
    assert_eq!(state.last_known_revision(), 2);
}

#[test]
fn reconnect_preserves_last_known_revision_and_stays_stale_until_newer_revision() {
    let mut state = ReconnectState::new();
    let _ = state.observe(&observation(100, ConnectionState::Connected, Some(4)));
    assert!(state.projection().freshness.is_fresh());

    let ReconnectOutcome::Stale { gap } =
        state.observe(&observation(200, ConnectionState::Disconnected, Some(5)))
    else {
        panic!("disconnect must be stale");
    };
    assert_eq!(gap.reason, ReconnectGapReason::Disconnected);
    assert_eq!(gap.last_known_revision, 4);
    assert_eq!(state.last_known_revision(), 4);
    let projection = state.projection();
    assert!(!projection.freshness.is_fresh());
    assert_eq!(
        projection.gap.as_ref().map(|gap| gap.reason),
        Some(ReconnectGapReason::Disconnected)
    );
    match &projection.freshness {
        Freshness::Stale {
            last_known_revision,
            marker,
        } => {
            assert_eq!(*last_known_revision, 4);
            assert_eq!(marker.reason, StaleReason::ConnectionLost);
            assert_eq!(marker.last_known_revision, 4);
        }
        Freshness::Fresh { .. } => panic!("disconnected projection must not be fresh"),
    }

    let ReconnectOutcome::RecoveryPending { gap } =
        state.observe(&observation(300, ConnectionState::Reconnecting, None))
    else {
        panic!("reconnecting must stay pending");
    };
    assert_eq!(gap.reason, ReconnectGapReason::ReconnectPending);
    assert_eq!(gap.last_known_revision, 4);
    assert!(!state.projection().freshness.is_fresh());

    let ReconnectOutcome::RecoveryPending { gap } =
        state.observe(&observation(400, ConnectionState::Connected, Some(4)))
    else {
        panic!("same revision must not clear stale");
    };
    assert_eq!(gap.reason, ReconnectGapReason::ReconnectPending);
    assert_eq!(state.last_known_revision(), 4);
    match state.projection().freshness {
        Freshness::Stale { marker, .. } => {
            assert_eq!(marker.reason, StaleReason::RevisionNotAdvanced);
        }
        Freshness::Fresh { .. } => panic!("same revision must not fabricate freshness"),
    }

    let ReconnectOutcome::Stale { gap } =
        state.observe(&observation(500, ConnectionState::Connected, Some(3)))
    else {
        panic!("regressed revision must stay stale");
    };
    assert_eq!(gap.reason, ReconnectGapReason::RevisionRegressed);
    assert_eq!(state.last_known_revision(), 4);

    let ReconnectOutcome::Stale { gap } =
        state.observe(&observation(600, ConnectionState::Connected, None))
    else {
        panic!("unavailable revision must stay stale");
    };
    assert_eq!(gap.reason, ReconnectGapReason::RevisionUnavailable);
    assert_eq!(state.last_known_revision(), 4);

    let ReconnectOutcome::Stale { gap } =
        state.observe(&observation(700, ConnectionState::Unknown, Some(9)))
    else {
        panic!("unknown connection must stay stale");
    };
    assert_eq!(gap.reason, ReconnectGapReason::UnknownConnection);
    assert_eq!(state.last_known_revision(), 4);

    let _ = state.observe(&observation(800, ConnectionState::Disconnected, None));
    let outcome = state.observe(&observation(900, ConnectionState::Connected, Some(5)));
    assert_eq!(
        outcome,
        ReconnectOutcome::Recovered {
            revision: 5,
            cleared_stale_reason: Some(StaleReason::ConnectionLost)
        }
    );
    let projection = state.projection();
    assert_eq!(projection.freshness, Freshness::Fresh { revision: 5 });
    assert_eq!(projection.gap, None);
    assert_eq!(projection.last_known_revision, 5);

    let outcome = state.observe(&observation(1_000, ConnectionState::Connected, Some(5)));
    assert_eq!(outcome, ReconnectOutcome::Fresh { revision: 5 });
    assert!(state.projection().freshness.is_fresh());

    let decoded: ReconnectState = round_trip(&state);
    assert_eq!(decoded.projection(), state.projection());
}
