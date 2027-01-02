//! Extra behavior tests for OPS-0915 dangerous service/startup actions.

use super::*;

#[test]
fn default_not_executable_and_permission_gate() {
    let s = svc_snap();
    let a = restart(user_svc());
    assert_eq!(
        fail(&s, &a, PermissionState::NotGranted, None),
        DangerousActionError::ConfirmationRequired
    );
    assert!(!DangerousConfirmation::default().confirmed);
    let d = Some(DangerousConfirmation::default());
    assert_eq!(
        fail(&s, &a, PermissionState::NotGranted, d),
        DangerousActionError::ConfirmationRequired
    );
    let got = fail(&s, &a, PermissionState::Denied, Some(c1(&a)));
    assert_eq!(
        got,
        e_perm(
            DangerousPlatform::Linux,
            DangerousActionKind::ServiceRestart
        )
    );
    let w = restart(win_svc());
    let got = fail(&win_snap(), &w, PermissionState::NotGranted, Some(c1(&w)));
    assert_eq!(
        got,
        e_priv(
            DangerousPlatform::Windows,
            DangerousActionKind::ServiceRestart
        )
    );
    let p = okp(&s, &a, PermissionState::NotGranted, c1(&a));
    assert_eq!(p.confirmation_level, ConfirmationLevel::Single);
    let unpriv = PermissionGateOutcome::Allowed {
        requirement: PrivilegeRequirement::Unprivileged,
    };
    assert_eq!(p.permission, unpriv);
    assert_eq!(p.backup, BackupState::NotRequiredTransient);
    assert_eq!(p.rollback, RollbackAvailability::NotApplicable);
    assert!(p.rollback_plan().is_none());
    assert_eq!(p.steps.len(), 3);
    assert!(matches!(
        &p.steps[1].operation,
        DangerousOperation::ServiceRestart { .. }
    ));
    assert_eq!(
        p.expected_post_state,
        ObservedState::ServiceRunning { target: user_svc() }
    );
    let e = p.planned_audit_entry();
    assert_eq!(e.outcome, DangerousAuditOutcome::Planned);
    assert!(!e.rollback_available);
    assert_eq!(e.backup_reference, None);
}

#[test]
fn irreversible_delete_requires_two_step_typed_confirmation() {
    let s = startup_snap();
    let a = DangerousAction::StartupItemDelete { target: startup() };
    let got = fail(&s, &a, PermissionState::NotGranted, Some(c1(&a)));
    assert_eq!(got, DangerousActionError::SecondConfirmationRequired);
    let mut forged = c1(&a);
    forged.second_confirmed = true;
    let got = fail(&s, &a, PermissionState::NotGranted, Some(forged));
    assert_eq!(got, DangerousActionError::SecondConfirmationRequired);
    let mut wrong = c2(&a);
    wrong.second_token = Some(DangerousConfirmationToken::for_action(&a, REV));
    let got = fail(&s, &a, PermissionState::NotGranted, Some(wrong));
    assert_eq!(got, DangerousActionError::SecondConfirmationTokenMismatch);
    let p = okp(&s, &a, PermissionState::NotGranted, c2(&a));
    assert_eq!(p.confirmation_level, ConfirmationLevel::Double);
    assert!(matches!(&p.backup, BackupState::Captured { .. }));
    let rb = p.rollback_plan().expect("captured backup");
    assert!(rb.requires_confirmation);
    assert_eq!(
        p.expected_post_state,
        ObservedState::StartupItemAbsent { target: startup() }
    );
    let e = p.planned_audit_entry();
    assert_eq!(e.confirmation_level, ConfirmationLevel::Double);
    assert!(e.rollback_available);
    assert!(e.backup_reference.is_some());
    let w = win_snap();
    let d = DangerousAction::ServiceDelete { target: win_svc() };
    let got = fail(&w, &d, PermissionState::Granted, Some(c1(&d)));
    assert_eq!(got, DangerousActionError::SecondConfirmationRequired);
    let p = okp(&w, &d, PermissionState::Granted, c2(&d));
    assert!(matches!(
        &p.backup,
        BackupState::Captured {
            prior_state: PriorState::ServiceDescriptor { .. },
            ..
        }
    ));
}

#[test]
fn stale_revision_and_changed_target_fail_closed() {
    let s = svc_snap();
    let a = DangerousAction::ServiceSetStartupType {
        target: user_svc(),
        startup_type: ServiceStartupType::Disabled,
    };
    let old = DangerousConfirmation::confirmed_first_step(&a, REV - 1);
    let got = fail(&s, &a, PermissionState::NotGranted, Some(old));
    assert_eq!(got, stale(REV, REV - 1));
    let redis = svc(
        ServiceProvider::Systemd,
        ServiceScope::User,
        "sysd-u-redis",
        "redis.service",
    );
    let other = DangerousAction::ServiceSetStartupType {
        target: redis,
        startup_type: ServiceStartupType::Disabled,
    };
    let mut mt = c1(&a);
    mt.token = DangerousConfirmationToken::for_action(&other, REV);
    let got = fail(&s, &a, PermissionState::NotGranted, Some(mt));
    assert_eq!(got, DangerousActionError::ConfirmationTokenMismatch);
    let mut moved = s.clone();
    moved.revision = REV + 1;
    let got = fail(&moved, &a, PermissionState::NotGranted, Some(c1(&a)));
    assert_eq!(got, stale(REV + 1, REV));
    let ghost = svc(
        ServiceProvider::Systemd,
        ServiceScope::User,
        "sysd-u-ghost",
        "ghost.service",
    );
    let unknown = DangerousAction::ServiceSetStartupType {
        target: ghost,
        startup_type: ServiceStartupType::Disabled,
    };
    let got = fail(
        &s,
        &unknown,
        PermissionState::NotGranted,
        Some(c1(&unknown)),
    );
    assert_eq!(got, DangerousActionError::TargetNotFound);
    let renamed = restart(svc(
        ServiceProvider::Systemd,
        ServiceScope::User,
        "sysd-u-nginx",
        "nginx-alt.service",
    ));
    let got = fail(
        &s,
        &renamed,
        PermissionState::NotGranted,
        Some(c1(&renamed)),
    );
    assert_eq!(got, DangerousActionError::TargetNotFound);
    let moved_item = DangerousAction::StartupItemDelete {
        target: StartupItemTarget {
            path: StartupEntryLocator::new("/opt/fixture/other.desktop"),
            ..startup()
        },
    };
    let got = fail(
        &startup_snap(),
        &moved_item,
        PermissionState::NotGranted,
        Some(c2(&moved_item)),
    );
    assert_eq!(got, DangerousActionError::TargetNotFound);
    let base = DangerousConfirmationToken::for_action(&other, REV);
    assert_ne!(
        base,
        DangerousConfirmationToken::for_action(&other, REV + 1)
    );
    assert_ne!(
        base,
        DangerousConfirmationToken::for_second_step(&other, REV)
    );
    assert_ne!(base, DangerousConfirmationToken::for_rollback(&other, REV));
}

#[test]
fn display_name_never_authorizes_and_group_rows_are_refused() {
    let mut s = DangerousActionSnapshot::new(DangerousPlatform::Linux, REV);
    s.services.push(ServiceInventoryRow {
        identity: None,
        is_group: true,
        display_name: "Networking".into(),
        state: DiagnosticEvidenceState::Observed,
        startup_type: None,
        recovery_policy: None,
    });
    for (id, name) in [("svc:a", "a.service"), ("svc:b", "b.service")] {
        let mut row = svc_row(
            svc(ServiceProvider::Systemd, ServiceScope::System, id, name),
            "Sync Agent",
        );
        row.startup_type = Some(ServiceStartupType::Manual);
        row.recovery_policy = None;
        s.services.push(row);
    }
    let uniq = svc(
        ServiceProvider::Systemd,
        ServiceScope::System,
        "svc:unique",
        "unique.service",
    );
    s.services.push(svc_row(uniq, "Unique Web Server"));
    let gid = svc(
        ServiceProvider::Systemd,
        ServiceScope::System,
        "svc:group",
        "group.service",
    );
    let mut grow = svc_row(gid.clone(), "Group Row");
    grow.is_group = true;
    s.services.push(grow);
    let dup = svc(
        ServiceProvider::Systemd,
        ServiceScope::System,
        "svc:dup",
        "dup.service",
    );
    s.services.push(svc_row(dup.clone(), "Dup"));
    s.services.push(svc_row(dup.clone(), "Dup"));
    assert_eq!(
        pick(&s, "Sync Agent"),
        Err(DangerousActionError::AmbiguousDisplayName)
    );
    assert_eq!(
        pick(&s, "Networking"),
        Err(DangerousActionError::GroupRowNotActionable)
    );
    assert_eq!(
        pick(&s, "Unique Web Server"),
        Err(DangerousActionError::DisplayNameNotAuthority)
    );
    assert_eq!(
        pick(&s, "absent"),
        Err(DangerousActionError::TargetNotFound)
    );
    let ga = restart(gid);
    let got = fail(&s, &ga, PermissionState::Granted, Some(c1(&ga)));
    assert_eq!(got, DangerousActionError::GroupRowNotActionable);
    let da = restart(dup);
    let got = fail(&s, &da, PermissionState::Granted, Some(c1(&da)));
    assert_eq!(got, DangerousActionError::AmbiguousTarget);
    let sn = startup_snap();
    let got = sn.select_startup_item_by_display_name("Sync Notes");
    assert_eq!(got, Err(DangerousActionError::DisplayNameNotAuthority));
    let ts = task_snap();
    let got = ts.select_scheduled_task_by_display_name("Nightly Backup");
    assert_eq!(got, Err(DangerousActionError::DisplayNameNotAuthority));
}

#[test]
fn backups_required_and_unavailable_is_honest() {
    let set_type = DangerousAction::ServiceSetStartupType {
        target: user_svc(),
        startup_type: ServiceStartupType::Disabled,
    };
    let mut no_prior = svc_snap();
    no_prior.services[0].startup_type = None;
    let got = fail(
        &no_prior,
        &set_type,
        PermissionState::NotGranted,
        Some(c1(&set_type)),
    );
    assert_eq!(got, br(BackupUnavailableReason::MissingPriorStartupType));
    let rec = DangerousAction::ServiceSetRecoveryPolicy {
        target: user_svc(),
        policy: policy(ServiceRestartPolicy::Always),
    };
    let mut no_pol = svc_snap();
    no_pol.services[0].recovery_policy = None;
    let got = fail(&no_pol, &rec, PermissionState::NotGranted, Some(c1(&rec)));
    assert_eq!(got, br(BackupUnavailableReason::MissingPriorRecoveryPolicy));
    let mut no_item = startup_snap();
    no_item.startup_items[0].descriptor = None;
    let del = DangerousAction::StartupItemDelete { target: startup() };
    let got = fail(&no_item, &del, PermissionState::NotGranted, Some(c2(&del)));
    assert_eq!(got, br(BackupUnavailableReason::MissingStartupDescriptor));
    let ack = c2(&del).with_no_backup_acknowledgement();
    let p = okp(&no_item, &del, PermissionState::NotGranted, ack);
    let r = BackupUnavailableReason::MissingStartupDescriptor;
    assert_eq!(p.backup, BackupState::Unavailable { reason: r });
    assert_eq!(p.restore_advice, RestoreAdvice::Unavailable { reason: r });
    assert_eq!(p.rollback, RollbackAvailability::Unavailable { reason: r });
    assert!(p.rollback_plan().is_none());
    assert!(p.confirmation.acknowledged_no_backup);
    assert!(!p.planned_audit_entry().rollback_available);
    let mark = DangerousAction::StartupItemMarkInvalidated {
        target: startup(),
        marker: StartupInvalidationMarker::DisabledButPresent,
    };
    let marked = c1(&mark).with_no_backup_acknowledgement();
    let got = fail(&no_item, &mark, PermissionState::NotGranted, Some(marked));
    assert_eq!(got, br(BackupUnavailableReason::MissingStartupDescriptor));
    let mut incomplete = win_snap();
    incomplete.services[0].recovery_policy = None;
    let sdel = DangerousAction::ServiceDelete { target: win_svc() };
    let got = fail(
        &incomplete,
        &sdel,
        PermissionState::Granted,
        Some(c2(&sdel)),
    );
    assert_eq!(
        got,
        br(BackupUnavailableReason::IncompleteServiceDescriptor)
    );
    let ack = c2(&sdel).with_no_backup_acknowledgement();
    let p = okp(&incomplete, &sdel, PermissionState::Granted, ack);
    assert!(matches!(p.backup, BackupState::Unavailable { .. }));
    let mut miss_task = task_snap();
    miss_task.scheduled_tasks[0].descriptor = None;
    let dis = DangerousAction::ScheduledTaskDisable { target: task() };
    let got = fail(
        &miss_task,
        &dis,
        PermissionState::NotGranted,
        Some(c1(&dis)),
    );
    assert_eq!(
        got,
        br(BackupUnavailableReason::MissingScheduledTaskDescriptor)
    );
    let tdel = DangerousAction::ScheduledTaskDelete { target: task() };
    let tack = c2(&tdel).with_no_backup_acknowledgement();
    let p = okp(&miss_task, &tdel, PermissionState::NotGranted, tack);
    assert!(matches!(p.backup, BackupState::Unavailable { .. }));
    let mut unavailable = svc_snap();
    unavailable.services[0].state = DiagnosticEvidenceState::PermissionDenied;
    let a = restart(user_svc());
    let got = fail(&unavailable, &a, PermissionState::NotGranted, Some(c1(&a)));
    assert_eq!(got, src(DiagnosticEvidenceState::PermissionDenied));
    let mut unsup = task_snap();
    unsup.scheduled_tasks[0].state = DiagnosticEvidenceState::Unsupported;
    let got = fail(&unsup, &dis, PermissionState::NotGranted, Some(c1(&dis)));
    assert_eq!(got, src(DiagnosticEvidenceState::Unsupported));
}

#[test]
fn startup_type_and_recovery_changes_capture_prior_state_and_rollback() {
    let s = svc_snap();
    let t = DangerousAction::ServiceSetStartupType {
        target: user_svc(),
        startup_type: ServiceStartupType::Disabled,
    };
    let p = okp(&s, &t, PermissionState::NotGranted, c1(&t));
    assert_eq!(
        p.expected_post_state,
        ObservedState::ServiceStartupType {
            target: user_svc(),
            startup_type: ServiceStartupType::Disabled
        }
    );
    assert!(p.rollback_plan().is_some());
    assert!(matches!(
        &p.backup,
        BackupState::Captured {
            prior_state: PriorState::ServiceStartupType { .. },
            ..
        }
    ));
    let r = DangerousAction::ServiceSetRecoveryPolicy {
        target: user_svc(),
        policy: policy(ServiceRestartPolicy::Always),
    };
    let p = okp(&s, &r, PermissionState::NotGranted, c1(&r));
    assert!(matches!(
        &p.backup,
        BackupState::Captured {
            prior_state: PriorState::ServiceRecoveryPolicy { .. },
            ..
        }
    ));
    assert!(matches!(
        &p.steps[1].operation,
        DangerousOperation::ServiceSetRecoveryPolicy { .. }
    ));
}

#[test]
fn execution_requires_observed_post_state_and_types_partial_failure() {
    let s = startup_snap();
    let t = startup();
    let mark = DangerousAction::StartupItemMarkInvalidated {
        target: t.clone(),
        marker: StartupInvalidationMarker::DisabledButPresent,
    };
    let p = okp(&s, &mark, PermissionState::NotGranted, c1(&mark));
    let exp = item_present(
        t.clone(),
        Some(StartupInvalidationMarker::DisabledButPresent),
    );
    let r = evaluate_execution(&p, &receipts(Some(exp.clone())), 2_000);
    assert_eq!(r.outcome, DangerousExecutionOutcome::Succeeded);
    assert_eq!(r.audit.outcome, DangerousAuditOutcome::Succeeded);
    assert_eq!(r.audit.at_ms, 2_000);
    assert!(r.steps.iter().all(|st| st.outcome.is_some()));
    if let BackupState::Captured { reference, .. } = &p.backup {
        assert_eq!(
            r.audit.backup_reference.as_deref(),
            Some(reference.as_str())
        );
    }
    let wrong = item_present(t.clone(), None);
    let r = evaluate_execution(&p, &receipts(Some(wrong)), 2_100);
    assert_eq!(r.outcome, partial(DangerousStepFailure::PostStateMismatch));
    assert!(matches!(
        r.audit.outcome,
        DangerousAuditOutcome::PartiallyApplied { .. }
    ));
    let r = evaluate_execution(&p, &receipts(None), 2_200);
    assert_eq!(
        r.outcome,
        partial(DangerousStepFailure::PostStateUnobserved)
    );
    let r = evaluate_execution(&p, &receipts(None)[..2], 2_300);
    assert_eq!(r.outcome, partial(DangerousStepFailure::MissingReceipt));
    assert_eq!(r.steps[2].outcome, None);
    let mut failed = receipts(None);
    failed[1].outcome = DangerousStepOutcome::Failed {
        failure: DangerousStepFailure::IdentityChanged,
    };
    failed.truncate(2);
    let r = evaluate_execution(&p, &failed, 2_400);
    let want = DangerousExecutionOutcome::Failed {
        failed_step: 1,
        failure: DangerousStepFailure::IdentityChanged,
    };
    assert_eq!(r.outcome, want);
    assert_eq!(r.steps[2].outcome, None);
    let mut cancelled = receipts(Some(exp));
    cancelled[1].outcome = DangerousStepOutcome::Cancelled;
    let r = evaluate_execution(&p, &cancelled, 2_500);
    let want = DangerousExecutionOutcome::Cancelled {
        at_step: 1,
        completed_steps: 1,
    };
    assert_eq!(r.outcome, want);
    assert_eq!(r.steps[2].outcome, None);
    let ra = restart(user_svc());
    let rp = okp(&svc_snap(), &ra, PermissionState::NotGranted, c1(&ra));
    let running = ObservedState::ServiceRunning { target: user_svc() };
    let r = evaluate_execution(&rp, &receipts(Some(running)), 2_600);
    assert_eq!(r.outcome, DangerousExecutionOutcome::Succeeded);
}

#[test]
fn rollback_requires_confirmation_and_observed_restored_state() {
    let s = startup_snap();
    let del = DangerousAction::StartupItemDelete { target: startup() };
    let p = okp(&s, &del, PermissionState::NotGranted, c2(&del));
    let prior = PriorState::StartupItemDescriptor {
        descriptor: startup_desc(),
    };
    let receipt = rb_receipt(Some(prior.clone()), None);
    let unconf = evaluate_rollback(&p, &RollbackConfirmation::default(), &receipt, 3_000);
    let want = RollbackOutcome::Failed {
        failure: RollbackFailure::ConfirmationRequired,
    };
    assert_eq!(unconf.outcome, want);
    assert!(matches!(
        unconf.audit.outcome,
        DangerousAuditOutcome::RollbackFailed { .. }
    ));
    let mut wrong = RollbackConfirmation::default();
    wrong.confirmed = true;
    wrong.token = DangerousConfirmationToken::for_action(&p.action, REV);
    let r = evaluate_rollback(&p, &wrong, &receipt, 3_100);
    let want = RollbackOutcome::Failed {
        failure: RollbackFailure::ConfirmationTokenMismatch,
    };
    assert_eq!(r.outcome, want);
    let cf = RollbackConfirmation::confirmed_for(&p.action, REV);
    let step_failed = rb_receipt(None, Some(DangerousStepFailure::PermissionDenied));
    let r = evaluate_rollback(&p, &cf, &step_failed, 3_200);
    let want = RollbackFailure::StepFailed {
        failure: DangerousStepFailure::PermissionDenied,
    };
    assert_eq!(r.outcome, RollbackOutcome::Failed { failure: want });
    let unobserved = rb_receipt(None, None);
    let r = evaluate_rollback(&p, &cf, &unobserved, 3_300);
    let want = RollbackOutcome::Failed {
        failure: RollbackFailure::RestoredStateNotObserved,
    };
    assert_eq!(r.outcome, want);
    let mut changed = startup_desc();
    changed.enabled = false;
    let wrong_state = PriorState::StartupItemDescriptor {
        descriptor: changed,
    };
    let mismatch = rb_receipt(Some(wrong_state.clone()), None);
    let r = evaluate_rollback(&p, &cf, &mismatch, 3_400);
    let want = RollbackFailure::RestoredStateMismatch {
        expected: prior.clone(),
        actual: wrong_state,
    };
    assert_eq!(r.outcome, RollbackOutcome::Failed { failure: want });
    let restored = evaluate_rollback(&p, &cf, &receipt, 3_500);
    assert_eq!(
        restored.outcome,
        RollbackOutcome::Restored { observed: prior }
    );
    assert_eq!(
        restored.audit.outcome,
        DangerousAuditOutcome::RollbackRestored
    );
    assert_eq!(restored.audit.at_ms, 3_500);
    let mut no_desc = startup_snap();
    no_desc.startup_items[0].descriptor = None;
    let ack = c2(&p.action).with_no_backup_acknowledgement();
    let unbacked = okp(&no_desc, &p.action, PermissionState::NotGranted, ack);
    let cf2 = RollbackConfirmation::confirmed_for(&unbacked.action, REV);
    let r = evaluate_rollback(&unbacked, &cf2, &receipt, 3_600);
    let want = RollbackOutcome::Failed {
        failure: RollbackFailure::RollbackUnavailable,
    };
    assert_eq!(r.outcome, want);
    let ra = restart(user_svc());
    let rp = okp(&svc_snap(), &ra, PermissionState::NotGranted, c1(&ra));
    let cf3 = RollbackConfirmation::confirmed_for(&rp.action, REV);
    let r = evaluate_rollback(&rp, &cf3, &unobserved, 3_700);
    let want = RollbackOutcome::Failed {
        failure: RollbackFailure::RollbackUnavailable,
    };
    assert_eq!(r.outcome, want);
}

#[test]
fn invalidation_marker_is_distinct_from_deletion_and_tasks_are_typed() {
    let s = startup_snap();
    let t = startup();
    for marker in [
        StartupInvalidationMarker::DisabledButPresent,
        StartupInvalidationMarker::Ghost,
    ] {
        let a = DangerousAction::StartupItemMarkInvalidated {
            target: t.clone(),
            marker,
        };
        let p = okp(&s, &a, PermissionState::NotGranted, c1(&a));
        assert_eq!(p.confirmation_level, ConfirmationLevel::Single);
        assert_eq!(p.expected_post_state, item_present(t.clone(), Some(marker)));
        assert!(matches!(
            &p.steps[1].operation,
            DangerousOperation::StartupItemMarkInvalidated { marker: m, .. } if *m == marker
        ));
        assert!(matches!(p.backup, BackupState::Captured { .. }));
    }
    let del = DangerousAction::StartupItemDelete { target: t.clone() };
    let p = okp(&s, &del, PermissionState::NotGranted, c2(&del));
    assert_eq!(
        p.expected_post_state,
        ObservedState::StartupItemAbsent { target: t }
    );
    let ts = task_snap();
    let tt = task();
    let dis = DangerousAction::ScheduledTaskDisable { target: tt.clone() };
    let p = okp(&ts, &dis, PermissionState::NotGranted, c1(&dis));
    assert_eq!(p.confirmation_level, ConfirmationLevel::Single);
    assert_eq!(
        p.expected_post_state,
        ObservedState::ScheduledTaskPresent {
            target: tt.clone(),
            enabled: false
        }
    );
    assert!(matches!(p.backup, BackupState::Captured { .. }));
    let tdel = DangerousAction::ScheduledTaskDelete { target: tt.clone() };
    let got = fail(&ts, &tdel, PermissionState::NotGranted, Some(c1(&tdel)));
    assert_eq!(got, DangerousActionError::SecondConfirmationRequired);
    let p = okp(&ts, &tdel, PermissionState::NotGranted, c2(&tdel));
    assert_eq!(p.confirmation_level, ConfirmationLevel::Double);
    assert_eq!(
        p.expected_post_state,
        ObservedState::ScheduledTaskAbsent { target: tt }
    );
    let wrong = DangerousAction::ScheduledTaskDisable {
        target: ScheduledTaskTarget {
            path: "\\TaskForest\\Other".into(),
            ..task()
        },
    };
    let got = fail(&ts, &wrong, PermissionState::NotGranted, Some(c1(&wrong)));
    assert_eq!(got, DangerousActionError::TargetNotFound);
}

#[test]
fn platform_support_and_permission_matrix_is_typed() {
    let all = [
        DangerousActionKind::ServiceRestart,
        DangerousActionKind::ServiceSetStartupType,
        DangerousActionKind::ServiceSetRecoveryPolicy,
        DangerousActionKind::ServiceDelete,
        DangerousActionKind::StartupItemDelete,
        DangerousActionKind::StartupItemMarkInvalidated,
        DangerousActionKind::ScheduledTaskDisable,
        DangerousActionKind::ScheduledTaskDelete,
    ];
    for k in all {
        let got = dangerous_action_platform_support(DangerousPlatform::Windows, k);
        assert_eq!(got, ActionPlatformSupport::Supported);
        let want = if k == DangerousActionKind::ServiceDelete {
            ActionPlatformSupport::Unsupported
        } else {
            ActionPlatformSupport::Supported
        };
        let got = dangerous_action_platform_support(DangerousPlatform::Linux, k);
        assert_eq!(got, want);
    }
    for k in [
        DangerousActionKind::ServiceSetStartupType,
        DangerousActionKind::ServiceSetRecoveryPolicy,
        DangerousActionKind::ServiceDelete,
    ] {
        let got = dangerous_action_platform_support(DangerousPlatform::MacOs, k);
        assert_eq!(got, ActionPlatformSupport::Unsupported);
    }
    for k in [
        DangerousActionKind::ServiceRestart,
        DangerousActionKind::StartupItemDelete,
        DangerousActionKind::StartupItemMarkInvalidated,
        DangerousActionKind::ScheduledTaskDisable,
        DangerousActionKind::ScheduledTaskDelete,
    ] {
        let got = dangerous_action_platform_support(DangerousPlatform::MacOs, k);
        assert_eq!(got, ActionPlatformSupport::Supported);
    }
    let sys = restart(win_svc());
    assert_eq!(
        dangerous_action_privilege_requirement(&sys),
        PrivilegeRequirement::Elevated
    );
    let reqd = PermissionGateOutcome::PrivilegeRequired {
        platform: DangerousPlatform::Windows,
        kind: DangerousActionKind::ServiceRestart,
    };
    assert_eq!(
        evaluate_permission_gate(
            DangerousPlatform::Windows,
            &sys,
            PermissionState::NotGranted
        ),
        reqd
    );
    let denied = PermissionGateOutcome::PermissionDenied {
        platform: DangerousPlatform::Windows,
        kind: DangerousActionKind::ServiceRestart,
    };
    assert_eq!(
        evaluate_permission_gate(DangerousPlatform::Windows, &sys, PermissionState::Denied),
        denied
    );
    let allowed = PermissionGateOutcome::Allowed {
        requirement: PrivilegeRequirement::Elevated,
    };
    assert_eq!(
        evaluate_permission_gate(DangerousPlatform::Windows, &sys, PermissionState::Granted),
        allowed
    );
    let user = restart(user_svc());
    let unpriv = PermissionGateOutcome::Allowed {
        requirement: PrivilegeRequirement::Unprivileged,
    };
    assert_eq!(
        evaluate_permission_gate(DangerousPlatform::Linux, &user, PermissionState::NotGranted),
        unpriv
    );
    for (scope, want) in [
        (StartupScope::System, PrivilegeRequirement::Elevated),
        (StartupScope::Session, PrivilegeRequirement::Unprivileged),
        (StartupScope::Unknown, PrivilegeRequirement::Elevated),
    ] {
        let target = StartupItemTarget { scope, ..startup() };
        let a = DangerousAction::StartupItemMarkInvalidated {
            target,
            marker: StartupInvalidationMarker::Ghost,
        };
        assert_eq!(dangerous_action_privilege_requirement(&a), want);
    }
    let sys_target = ScheduledTaskTarget {
        scope: ScheduledTaskScope::System,
        ..task()
    };
    let sys_task = DangerousAction::ScheduledTaskDelete { target: sys_target };
    assert_eq!(
        dangerous_action_privilege_requirement(&sys_task),
        PrivilegeRequirement::Elevated
    );
    let linux_del = DangerousAction::ServiceDelete { target: user_svc() };
    let got = fail(
        &svc_snap(),
        &linux_del,
        PermissionState::Granted,
        Some(c2(&linux_del)),
    );
    assert_eq!(
        got,
        e_unsup(DangerousPlatform::Linux, DangerousActionKind::ServiceDelete)
    );
    let lid = "launchd:system:/Library/LaunchDaemons/agent.plist";
    let launchd = svc(ServiceProvider::Launchd, ServiceScope::System, lid, "agent");
    let mut mac = DangerousActionSnapshot::new(DangerousPlatform::MacOs, REV);
    mac.services.push(svc_row(launchd.clone(), "Example Agent"));
    let mac_del = DangerousAction::ServiceDelete {
        target: launchd.clone(),
    };
    let got = fail(&mac, &mac_del, PermissionState::Granted, Some(c2(&mac_del)));
    assert_eq!(
        got,
        e_unsup(DangerousPlatform::MacOs, DangerousActionKind::ServiceDelete)
    );
    let mac_restart = restart(launchd);
    let p = okp(
        &mac,
        &mac_restart,
        PermissionState::Granted,
        c1(&mac_restart),
    );
    assert_eq!(p.permission, allowed);
    let got = fail(&task_snap(), &user, PermissionState::Granted, None);
    let want = DangerousActionError::ProviderPlatformMismatch {
        provider: ServiceProvider::Systemd,
        platform: DangerousPlatform::Windows,
    };
    assert_eq!(got, want);
}

#[test]
fn audit_log_is_bounded_and_fields_validated() {
    let s = svc_snap();
    let a = restart(user_svc());
    let p = okp(&s, &a, PermissionState::NotGranted, c1(&a));
    let mut log = DangerousActionAuditLog::new();
    assert!(log.is_empty());
    let tpl = p.planned_audit_entry();
    for tick in 0..(MAX_DANGEROUS_ACTION_AUDIT_ENTRIES + 5) {
        let mut e = tpl.clone();
        e.at_ms = tick as u64;
        log.record(e);
    }
    assert_eq!(log.len(), MAX_DANGEROUS_ACTION_AUDIT_ENTRIES);
    assert_eq!(log.entries()[0].at_ms, 5);
    let last = MAX_DANGEROUS_ACTION_AUDIT_ENTRIES + 4;
    let last_entry = &log.entries()[MAX_DANGEROUS_ACTION_AUDIT_ENTRIES - 1];
    assert_eq!(last_entry.at_ms, last as u64);
    assert_eq!(rt(&log), log);
    let mut bad = req(&a, PermissionState::NotGranted, Some(c1(&a)));
    bad.audit.request_id = "   ".into();
    let got = s.plan_action(&bad);
    assert_eq!(got, Err(bad_audit(AuditField::RequestId)));
    bad.audit.request_id = "req-ok".into();
    bad.audit.requested_by = " operator".into();
    let got = s.plan_action(&bad);
    assert_eq!(got, Err(bad_audit(AuditField::RequestedBy)));
    bad.audit.requested_by = "operator".into();
    bad.audit.reason = Some("line\nbreak".into());
    let got = s.plan_action(&bad);
    assert_eq!(got, Err(bad_audit(AuditField::Reason)));
    bad.audit.reason = Some("x".repeat(MAX_DANGEROUS_ACTION_AUDIT_TEXT_CHARS + 1));
    let got = s.plan_action(&bad);
    assert_eq!(got, Err(bad_audit(AuditField::Reason)));
}

#[test]
fn malformed_identities_and_recovery_policies_are_rejected() {
    let s = svc_snap();
    let long = "n".repeat(MAX_DANGEROUS_IDENTITY_CHARS + 1);
    let cases = [
        (
            svc(
                ServiceProvider::Systemd,
                ServiceScope::User,
                "",
                "nginx.service",
            ),
            IdentityField::ProviderId,
            IdentityIssue::Empty,
        ),
        (
            svc(
                ServiceProvider::Systemd,
                ServiceScope::User,
                "id:nginx",
                " nginx.service ",
            ),
            IdentityField::Name,
            IdentityIssue::WhitespacePadding,
        ),
        (
            svc(
                ServiceProvider::Systemd,
                ServiceScope::User,
                "id:nginx",
                "nginx\n.service",
            ),
            IdentityField::Name,
            IdentityIssue::ControlCharacter,
        ),
        (
            svc(
                ServiceProvider::Systemd,
                ServiceScope::User,
                "id:nginx",
                "nginx.*",
            ),
            IdentityField::Name,
            IdentityIssue::Wildcard,
        ),
        (
            svc(
                ServiceProvider::Systemd,
                ServiceScope::User,
                "id:nginx",
                &long,
            ),
            IdentityField::Name,
            IdentityIssue::TooLong,
        ),
    ];
    for (target, field, issue) in cases {
        let a = restart(target);
        let got = fail(&s, &a, PermissionState::NotGranted, None);
        assert_eq!(got, bad_svc(field, issue));
    }
    let scases = [
        (
            StartupItemTarget {
                path: StartupEntryLocator::new(""),
                ..startup()
            },
            IdentityField::Locator,
            IdentityIssue::Empty,
        ),
        (
            StartupItemTarget {
                user: String::new(),
                ..startup()
            },
            IdentityField::User,
            IdentityIssue::Empty,
        ),
        (
            StartupItemTarget {
                scope: StartupScope::Unknown,
                ..startup()
            },
            IdentityField::Scope,
            IdentityIssue::Unknown,
        ),
    ];
    for (target, field, issue) in scases {
        let a = DangerousAction::StartupItemDelete { target };
        let got = fail(&s, &a, PermissionState::NotGranted, None);
        assert_eq!(got, bad_item(field, issue));
    }
    let tcases = [
        (
            ScheduledTaskTarget {
                task_id: String::new(),
                ..task()
            },
            IdentityField::TaskId,
            IdentityIssue::Empty,
        ),
        (
            ScheduledTaskTarget {
                path: "\\TaskForest\\*".into(),
                ..task()
            },
            IdentityField::Path,
            IdentityIssue::Wildcard,
        ),
    ];
    for (target, field, issue) in tcases {
        let a = DangerousAction::ScheduledTaskDisable { target };
        let got = fail(&s, &a, PermissionState::NotGranted, None);
        assert_eq!(got, bad_task(field, issue));
    }
    let many = ServiceRecoveryPolicy::new(
        ServiceRestartPolicy::OnFailure,
        vec![ServiceRecoveryAction::RestartService; MAX_RECOVERY_LADDER_STEPS + 1],
        60,
    );
    let too_many = RecoveryPolicyIssue::TooManySteps {
        count: MAX_RECOVERY_LADDER_STEPS + 1,
    };
    assert_eq!(validate_recovery_policy(&many), Err(bad_policy(too_many)));
    let zero = ServiceRecoveryPolicy::new(ServiceRestartPolicy::No, vec![], 0);
    let zero_issue = RecoveryPolicyIssue::InvalidResetWindow { secs: 0 };
    assert_eq!(validate_recovery_policy(&zero), Err(bad_policy(zero_issue)));
    let long_secs = MAX_RECOVERY_RESET_WINDOW_SECS + 1;
    let long_win = ServiceRecoveryPolicy::new(
        ServiceRestartPolicy::Always,
        vec![ServiceRecoveryAction::RebootSystem],
        long_secs,
    );
    let long_issue = RecoveryPolicyIssue::InvalidResetWindow { secs: long_secs };
    assert_eq!(
        validate_recovery_policy(&long_win),
        Err(bad_policy(long_issue))
    );
    let a = DangerousAction::ServiceSetRecoveryPolicy {
        target: user_svc(),
        policy: many,
    };
    let got = fail(&s, &a, PermissionState::NotGranted, None);
    assert_eq!(got, bad_policy(too_many));
}

#[test]
fn serde_round_trip_preserves_contracts_and_defaults_fail_closed() {
    let s = startup_snap();
    let a = DangerousAction::StartupItemDelete { target: startup() };
    let r = req(&a, PermissionState::NotGranted, Some(c2(&a)));
    let p = s.plan_action(&r).expect("planned delete");
    assert_eq!(rt(&r), r);
    assert_eq!(rt(&p), p);
    assert_eq!(rt(&s), s);
    let err = br(BackupUnavailableReason::MissingStartupDescriptor);
    assert_eq!(rt(&err), err);
    let rec = evaluate_execution(&p, &receipts(Some(p.expected_post_state.clone())), 4_000);
    assert_eq!(rt(&rec), rec);
    let prior = PriorState::StartupItemDescriptor {
        descriptor: startup_desc(),
    };
    let rb_in = rb_receipt(Some(prior), None);
    let rb_cf = RollbackConfirmation::confirmed_for(&p.action, REV);
    let rb = evaluate_rollback(&p, &rb_cf, &rb_in, 4_100);
    assert_eq!(rt(&rb), rb);
    let minimal: DangerousActionRequest = serde_json::from_value(serde_json::json!({
        "action": r.action.clone(),
        "audit": {"request_id": "req-min", "requested_by": "operator", "requested_at_ms": 1}
    }))
    .expect("minimal request");
    assert_eq!(minimal.permission, PermissionState::NotGranted);
    assert!(minimal.confirmation.is_none());
    assert_eq!(
        s.plan_action(&minimal),
        Err(DangerousActionError::ConfirmationRequired)
    );
    let empty: DangerousConfirmation =
        serde_json::from_value(serde_json::json!({})).expect("default confirmation");
    assert!(!empty.confirmed && !empty.second_confirmed && empty.second_token.is_none());
}
