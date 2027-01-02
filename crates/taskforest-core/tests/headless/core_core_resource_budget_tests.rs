//! test-intent: behavior
//!
//! Per-application resource budget behavior tests: strict validation bounds,
//! default-off state, receipt-backed apply/release transitions, expiry, typed
//! platform support and deterministic serialization.

use super::*;

fn process(pid: u32, start_token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, start_token).expect("valid process identity")
}

fn target() -> ApplicationBudgetTarget {
    ApplicationBudgetTarget::Process {
        process: process(42, 900),
    }
}

fn valid_spec(spec: ApplicationBudgetSpec) -> ApplicationBudgetSpec {
    validate_budget_spec(&spec).expect("valid budget spec");
    spec
}

fn confirm_budget(budget: &ApplicationBudget) -> BudgetConfirmation {
    BudgetConfirmation {
        confirmed: true,
        budget_id: budget.spec.id.clone(),
        target: budget.spec.target.clone(),
    }
}

fn is_enabled(budget: &ApplicationBudget) -> bool {
    matches!(
        &budget.status,
        ApplicationBudgetStatus::Planned | ApplicationBudgetStatus::Applied { .. }
    )
}

fn observed_limits(budget: &ApplicationBudget) -> Option<&ApplicationBudgetLimits> {
    match &budget.status {
        ApplicationBudgetStatus::Applied { receipt } => Some(&receipt.observed),
        ApplicationBudgetStatus::Released { observed, .. }
        | ApplicationBudgetStatus::Failed { observed, .. } => observed.as_ref(),
        _ => None,
    }
}

fn spec_with(limits: ApplicationBudgetLimits) -> ApplicationBudgetSpec {
    valid_spec(ApplicationBudgetSpec {
        id: ApplicationBudgetId::new("budget-app").expect("valid budget id"),
        target: target(),
        limits,
        expires_at_ms: None,
    })
}

fn memory_limits() -> ApplicationBudgetLimits {
    ApplicationBudgetLimits {
        memory_max_bytes: Some(1_048_576),
        ..ApplicationBudgetLimits::default()
    }
}

fn combined_limits() -> ApplicationBudgetLimits {
    ApplicationBudgetLimits {
        cpu_quota: Some(BudgetCpuQuota {
            quota_us: 50_000,
            period_us: 100_000,
        }),
        memory_max_bytes: Some(1_000),
        ..ApplicationBudgetLimits::default()
    }
}

fn plan_budget(budget: &mut ApplicationBudget, at_ms: Option<u64>) {
    let confirmation = confirm_budget(budget);
    budget.plan(&confirmation, at_ms).expect("confirmed plan");
}

fn apply_receipt(
    budget: &ApplicationBudget,
    observed: ApplicationBudgetLimits,
    at_ms: Option<u64>,
) -> BudgetApplyReceipt {
    BudgetApplyReceipt {
        budget_id: budget.spec.id.clone(),
        target: budget.spec.target.clone(),
        observed,
        observed_at_ms: at_ms,
    }
}

fn planned_with(limits: ApplicationBudgetLimits) -> ApplicationBudget {
    let mut budget = ApplicationBudget::new(spec_with(limits)).expect("valid budget");
    plan_budget(&mut budget, Some(10));
    budget
}

fn applied_with(limits: ApplicationBudgetLimits) -> ApplicationBudget {
    let mut budget = planned_with(limits);
    let receipt = apply_receipt(&budget, limits, Some(20));
    budget.mark_applied(receipt).expect("receipt-backed apply");
    budget
}

fn release_receipt(
    budget: &ApplicationBudget,
    outcome: BudgetReleaseOutcome,
    observation: Option<BudgetReleaseObservation>,
    at_ms: Option<u64>,
) -> BudgetReleaseReceipt {
    BudgetReleaseReceipt {
        budget_id: budget.spec.id.clone(),
        target: budget.spec.target.clone(),
        outcome,
        observation,
        observed_at_ms: at_ms,
    }
}

#[test]
fn new_budget_is_disabled_and_not_applied_by_default() {
    let budget = ApplicationBudget::new(spec_with(memory_limits())).expect("valid budget");

    assert_eq!(&budget.status, &ApplicationBudgetStatus::Disabled);
    assert_eq!(budget.status.kind(), BudgetLifecycleState::Disabled);
    assert!(!is_enabled(&budget));
    assert!(!matches!(
        &budget.status,
        ApplicationBudgetStatus::Applied { .. }
    ));
    assert_eq!(observed_limits(&budget), None);
    assert!(budget.audit.is_empty());
    assert!(!budget.needs_release_at(u64::MAX));
    assert_eq!(&budget.spec.target, &target());
    assert_eq!(&budget.spec.limits, &memory_limits());
}

#[test]
fn limit_validation_rejects_empty_zero_and_out_of_range_values() {
    assert_eq!(
        ApplicationBudgetLimits::default().validate(),
        Err(BudgetValidationError::EmptyLimits)
    );

    let bad_quota = ApplicationBudgetLimits {
        cpu_quota: Some(BudgetCpuQuota {
            quota_us: 0,
            period_us: 100_000,
        }),
        ..Default::default()
    };
    assert_eq!(
        bad_quota.validate(),
        Err(BudgetValidationError::LimitOutOfRange {
            limit: BudgetLimitKind::CpuQuota,
            value: 0,
            minimum: MIN_BUDGET_CPU_QUOTA_US,
            maximum: MAX_BUDGET_CPU_QUOTA_US,
        })
    );

    let bad_period = ApplicationBudgetLimits {
        cpu_quota: Some(BudgetCpuQuota {
            quota_us: 50_000,
            period_us: 0,
        }),
        ..Default::default()
    };
    assert_eq!(
        bad_period.validate(),
        Err(BudgetValidationError::LimitOutOfRange {
            limit: BudgetLimitKind::CpuQuota,
            value: 0,
            minimum: MIN_BUDGET_CPU_PERIOD_US,
            maximum: MAX_BUDGET_CPU_PERIOD_US,
        })
    );

    for cpu_weight in [0, MAX_BUDGET_CPU_WEIGHT + 1] {
        let limits = ApplicationBudgetLimits {
            cpu_weight: Some(cpu_weight),
            ..Default::default()
        };
        assert_eq!(
            limits.validate(),
            Err(BudgetValidationError::LimitOutOfRange {
                limit: BudgetLimitKind::CpuWeight,
                value: u64::from(cpu_weight),
                minimum: u64::from(MIN_BUDGET_CPU_WEIGHT),
                maximum: u64::from(MAX_BUDGET_CPU_WEIGHT),
            })
        );
    }

    for memory_max_bytes in [0, MAX_BUDGET_MEMORY_MAX_BYTES + 1] {
        let limits = ApplicationBudgetLimits {
            memory_max_bytes: Some(memory_max_bytes),
            ..Default::default()
        };
        assert_eq!(
            limits.validate(),
            Err(BudgetValidationError::LimitOutOfRange {
                limit: BudgetLimitKind::MemoryMax,
                value: memory_max_bytes,
                minimum: MIN_BUDGET_MEMORY_MAX_BYTES,
                maximum: MAX_BUDGET_MEMORY_MAX_BYTES,
            })
        );
    }

    for io_weight in [0, MAX_BUDGET_IO_WEIGHT + 1] {
        let limits = ApplicationBudgetLimits {
            io_weight: Some(io_weight),
            ..Default::default()
        };
        assert_eq!(
            limits.validate(),
            Err(BudgetValidationError::LimitOutOfRange {
                limit: BudgetLimitKind::IoWeight,
                value: u64::from(io_weight),
                minimum: u64::from(MIN_BUDGET_IO_WEIGHT),
                maximum: u64::from(MAX_BUDGET_IO_WEIGHT),
            })
        );
    }
}

#[test]
fn limit_bounds_are_inclusive_and_cpu_ratio_is_finite() {
    let minimum = ApplicationBudgetLimits {
        cpu_quota: Some(BudgetCpuQuota {
            quota_us: MIN_BUDGET_CPU_QUOTA_US,
            period_us: MIN_BUDGET_CPU_PERIOD_US,
        }),
        cpu_weight: Some(MIN_BUDGET_CPU_WEIGHT),
        memory_max_bytes: Some(MIN_BUDGET_MEMORY_MAX_BYTES),
        io_weight: Some(MIN_BUDGET_IO_WEIGHT),
    };
    assert_eq!(minimum.validate(), Ok(()));

    let maximum = ApplicationBudgetLimits {
        cpu_quota: Some(BudgetCpuQuota {
            quota_us: MAX_BUDGET_CPU_QUOTA_US,
            period_us: MAX_BUDGET_CPU_PERIOD_US,
        }),
        cpu_weight: Some(MAX_BUDGET_CPU_WEIGHT),
        memory_max_bytes: Some(MAX_BUDGET_MEMORY_MAX_BYTES),
        io_weight: Some(MAX_BUDGET_IO_WEIGHT),
    };
    assert_eq!(maximum.validate(), Ok(()));
}

#[test]
fn budget_id_and_application_key_validation_and_target_identity_are_typed() {
    assert_eq!(
        ApplicationBudgetId::new("   "),
        Err(BudgetValidationError::EmptyBudgetId)
    );
    assert_eq!(
        ApplicationBudgetId::new("x".repeat(MAX_APPLICATION_BUDGET_ID_CHARS + 1)),
        Err(BudgetValidationError::BudgetIdTooLong)
    );
    let id = ApplicationBudgetId::new("  budget-1  ").expect("trimmed id");
    assert_eq!(id, ApplicationBudgetId::new("budget-1").expect("id"));

    assert_eq!(
        BudgetApplicationKey::new(""),
        Err(BudgetValidationError::EmptyApplicationKey)
    );
    assert_eq!(
        BudgetApplicationKey::new("x".repeat(MAX_BUDGET_APPLICATION_KEY_CHARS + 1)),
        Err(BudgetValidationError::ApplicationKeyTooLong)
    );
    let application = BudgetApplicationKey::new("org.example.App.desktop").expect("app key");
    let application_target = ApplicationBudgetTarget::Application {
        application: application.clone(),
        process: process(7, 77),
    };
    assert_eq!(
        application_target.process_identity(),
        ProcessIdentity {
            pid: 7,
            start_token: 77,
        }
    );
    assert_ne!(
        ApplicationBudgetTarget::Process {
            process: process(7, 77)
        },
        ApplicationBudgetTarget::Process {
            process: process(7, 78)
        }
    );
    assert!(BudgetApplicationKey::new("org.example.Mail").is_ok());
}

#[test]
fn planning_requires_explicit_confirmation_bound_to_budget_and_target() {
    let mut budget = ApplicationBudget::new(spec_with(memory_limits())).expect("valid budget");
    let mut confirmation = confirm_budget(&budget);
    assert!(confirmation.confirmed);

    confirmation.confirmed = false;
    assert_eq!(
        budget.plan(&confirmation, Some(10)),
        Err(BudgetTransitionError::ConfirmationRequired)
    );
    assert_eq!(budget.status.kind(), BudgetLifecycleState::Disabled);
    assert!(budget.audit.is_empty());

    let mut wrong_budget = confirm_budget(&budget);
    wrong_budget.budget_id = ApplicationBudgetId::new("other-budget").expect("id");
    assert_eq!(
        budget.plan(&wrong_budget, Some(10)),
        Err(BudgetTransitionError::ConfirmationMismatch)
    );

    let mut wrong_target = confirm_budget(&budget);
    wrong_target.target = ApplicationBudgetTarget::Process {
        process: process(42, 901),
    };
    assert_eq!(
        budget.plan(&wrong_target, Some(10)),
        Err(BudgetTransitionError::ConfirmationMismatch)
    );
    assert_eq!(budget.status.kind(), BudgetLifecycleState::Disabled);

    let confirmation = confirm_budget(&budget);
    budget
        .plan(&confirmation, Some(10))
        .expect("confirmed plan");
    assert_eq!(&budget.status, &ApplicationBudgetStatus::Planned);
    assert!(is_enabled(&budget));
    assert_eq!(budget.audit.len(), 1);
    assert_eq!(budget.audit[0].state, BudgetLifecycleState::Planned);
    assert_eq!(budget.audit[0].at_ms, Some(10));
}

#[test]
fn applied_state_requires_matching_receipt_with_observed_limits() {
    let requested = combined_limits();
    let mut budget = planned_with(requested);
    let base = apply_receipt(&budget, requested, Some(20));

    let mut wrong_target = base.clone();
    wrong_target.target = ApplicationBudgetTarget::Process {
        process: process(42, 901),
    };
    assert_eq!(
        budget.mark_applied(wrong_target),
        Err(BudgetTransitionError::ReceiptTargetMismatch)
    );

    let mut wrong_id = base.clone();
    wrong_id.budget_id = ApplicationBudgetId::new("other-budget").expect("id");
    assert_eq!(
        budget.mark_applied(wrong_id),
        Err(BudgetTransitionError::ReceiptBudgetIdMismatch)
    );

    let mut unobserved = base.clone();
    unobserved.observed = ApplicationBudgetLimits::default();
    assert_eq!(
        budget.mark_applied(unobserved),
        Err(BudgetTransitionError::UnobservedLimit {
            limit: BudgetLimitKind::CpuQuota,
        })
    );

    let mut loose_cpu = base.clone();
    loose_cpu.observed.cpu_quota = Some(BudgetCpuQuota {
        quota_us: 60_000,
        period_us: 100_000,
    });
    assert_eq!(
        budget.mark_applied(loose_cpu),
        Err(BudgetTransitionError::ObservedLimitNotRestrictive {
            limit: BudgetLimitKind::CpuQuota,
        })
    );

    let mut loose_memory = base.clone();
    loose_memory.observed.memory_max_bytes = Some(1_001);
    assert_eq!(
        budget.mark_applied(loose_memory),
        Err(BudgetTransitionError::ObservedLimitNotRestrictive {
            limit: BudgetLimitKind::MemoryMax,
        })
    );

    let mut invalid_observed = base.clone();
    invalid_observed.observed.memory_max_bytes = Some(0);
    assert_eq!(
        budget.mark_applied(invalid_observed),
        Err(BudgetTransitionError::InvalidObservedLimits {
            issue: BudgetValidationError::LimitOutOfRange {
                limit: BudgetLimitKind::MemoryMax,
                value: 0,
                minimum: MIN_BUDGET_MEMORY_MAX_BYTES,
                maximum: MAX_BUDGET_MEMORY_MAX_BYTES,
            },
        })
    );
    assert_eq!(budget.status.kind(), BudgetLifecycleState::Planned);

    let mut valid = base.clone();
    // Equal CPU ratio via a different period and a stricter memory ceiling are
    // both honest observed limits.
    valid.observed.cpu_quota = Some(BudgetCpuQuota {
        quota_us: 100_000,
        period_us: 200_000,
    });
    valid.observed.memory_max_bytes = Some(800);
    budget
        .mark_applied(valid)
        .expect("observed receipt applies");
    assert!(matches!(
        &budget.status,
        ApplicationBudgetStatus::Applied { .. }
    ));
    assert!(is_enabled(&budget));
    assert_eq!(
        observed_limits(&budget),
        Some(&ApplicationBudgetLimits {
            cpu_quota: Some(BudgetCpuQuota {
                quota_us: 100_000,
                period_us: 200_000,
            }),
            cpu_weight: None,
            memory_max_bytes: Some(800),
            io_weight: None,
        })
    );
    assert_eq!(&budget.spec.limits, &requested);
    assert_eq!(budget.audit.len(), 2);
    assert_eq!(budget.audit[1].at_ms, Some(20));
}

#[test]
fn declined_unsupported_permission_denied_and_failed_are_typed() {
    let mut declined = ApplicationBudget::new(spec_with(memory_limits())).expect("budget");
    declined
        .decline(BudgetReason::UserDeclined, Some(5))
        .expect("decline");
    assert_eq!(
        &declined.status,
        &ApplicationBudgetStatus::Declined {
            reason: BudgetReason::UserDeclined,
        }
    );
    assert!(!is_enabled(&declined));

    let mut permission = ApplicationBudget::new(spec_with(memory_limits())).expect("budget");
    permission
        .record_permission_denied(BudgetReason::LinuxDelegationRequired)
        .expect("permission denied");
    assert_eq!(
        &permission.status,
        &ApplicationBudgetStatus::PermissionDenied {
            reason: BudgetReason::LinuxDelegationRequired,
        }
    );

    let mut unsupported = ApplicationBudget::new(spec_with(memory_limits())).expect("budget");
    unsupported
        .record_unsupported(BudgetReason::WindowsJobObjectNotImplemented)
        .expect("unsupported");
    assert_eq!(
        &unsupported.status,
        &ApplicationBudgetStatus::Unsupported {
            reason: BudgetReason::WindowsJobObjectNotImplemented,
        }
    );

    let mut failed = planned_with(memory_limits());
    failed
        .fail(BudgetReason::ApplyFailed, None, Some(15))
        .expect("failure");
    assert_eq!(
        &failed.status,
        &ApplicationBudgetStatus::Failed {
            reason: BudgetReason::ApplyFailed,
            observed: None,
        }
    );
    assert_eq!(
        failed.audit.last().expect("audit").state,
        BudgetLifecycleState::Failed
    );

    let mut disabled = ApplicationBudget::new(spec_with(memory_limits())).expect("budget");
    assert_eq!(
        disabled.fail(BudgetReason::ApplyFailed, None, Some(1)),
        Err(BudgetTransitionError::InvalidTransition {
            from: BudgetLifecycleState::Disabled,
            to: BudgetLifecycleState::Failed,
        })
    );

    let mut applied = applied_with(memory_limits());
    assert_eq!(
        {
            let confirmation = confirm_budget(&applied);
            applied.plan(&confirmation, Some(1))
        },
        Err(BudgetTransitionError::InvalidTransition {
            from: BudgetLifecycleState::Applied,
            to: BudgetLifecycleState::Planned,
        })
    );
    assert_eq!(
        applied.decline(BudgetReason::ConsentWithdrawn, Some(1)),
        Err(BudgetTransitionError::InvalidTransition {
            from: BudgetLifecycleState::Applied,
            to: BudgetLifecycleState::Declined,
        })
    );
    assert_eq!(
        applied.record_unsupported(BudgetReason::LinuxCgroupV2Unavailable),
        Err(BudgetTransitionError::InvalidTransition {
            from: BudgetLifecycleState::Applied,
            to: BudgetLifecycleState::Unsupported,
        })
    );
    assert_eq!(
        applied.record_permission_denied(BudgetReason::LinuxCgroupWriteDenied),
        Err(BudgetTransitionError::InvalidTransition {
            from: BudgetLifecycleState::Applied,
            to: BudgetLifecycleState::PermissionDenied,
        })
    );
}

#[test]
fn release_never_claims_restored_on_stale_failed_or_unobserved_outcome() {
    let limits = combined_limits();
    let applied = applied_with(limits);
    let audit_before = applied.audit.len();

    let mut stale = applied.clone();
    let mut stale_target =
        release_receipt(&applied, BudgetReleaseOutcome::Released, None, Some(30));
    stale_target.target = ApplicationBudgetTarget::Process {
        process: process(42, 901),
    };
    assert_eq!(
        stale.release(stale_target),
        Err(BudgetTransitionError::ReceiptTargetMismatch)
    );
    assert_eq!(stale.status.kind(), BudgetLifecycleState::Applied);
    assert_eq!(stale.audit.len(), audit_before);

    let mut stale_id = applied.clone();
    let mut wrong_id = release_receipt(&applied, BudgetReleaseOutcome::Released, None, Some(30));
    wrong_id.budget_id = ApplicationBudgetId::new("other-budget").expect("id");
    assert_eq!(
        stale_id.release(wrong_id),
        Err(BudgetTransitionError::ReceiptBudgetIdMismatch)
    );
    assert_eq!(stale_id.status.kind(), BudgetLifecycleState::Applied);
    assert_eq!(stale_id.audit.len(), audit_before);

    let mut unobserved = applied.clone();
    unobserved
        .release(release_receipt(
            &applied,
            BudgetReleaseOutcome::Released,
            None,
            Some(30),
        ))
        .expect("release attempt records failed state");
    assert_eq!(
        &unobserved.status,
        &ApplicationBudgetStatus::Failed {
            reason: BudgetReason::ReleaseUnverified,
            observed: None,
        }
    );

    let mut failed_backend = applied.clone();
    failed_backend
        .release(release_receipt(
            &applied,
            BudgetReleaseOutcome::Failed,
            Some(BudgetReleaseObservation::RemainingLimits { limits }),
            Some(30),
        ))
        .expect("failed release records failed state");
    assert_eq!(
        &failed_backend.status,
        &ApplicationBudgetStatus::Failed {
            reason: BudgetReason::ReleaseFailed,
            observed: Some(limits),
        }
    );

    let mut still_enforced = applied.clone();
    still_enforced
        .release(release_receipt(
            &applied,
            BudgetReleaseOutcome::Released,
            Some(BudgetReleaseObservation::RemainingLimits { limits }),
            Some(30),
        ))
        .expect("observed still-enforced release records failed state");
    assert_eq!(
        &still_enforced.status,
        &ApplicationBudgetStatus::Failed {
            reason: BudgetReason::ReleaseStillEnforced {
                limit: BudgetLimitKind::CpuQuota,
            },
            observed: Some(limits),
        }
    );

    let mut inconsistent = applied.clone();
    inconsistent
        .release(release_receipt(
            &applied,
            BudgetReleaseOutcome::Released,
            Some(BudgetReleaseObservation::TargetGone),
            Some(30),
        ))
        .expect("inconsistent observation records failed state");
    assert_eq!(
        &inconsistent.status,
        &ApplicationBudgetStatus::Failed {
            reason: BudgetReason::ReleaseObservationInconsistent,
            observed: None,
        }
    );

    let mut invalid_observation = applied.clone();
    invalid_observation
        .release(release_receipt(
            &applied,
            BudgetReleaseOutcome::Released,
            Some(BudgetReleaseObservation::RemainingLimits {
                limits: ApplicationBudgetLimits {
                    memory_max_bytes: Some(0),
                    ..Default::default()
                },
            }),
            Some(30),
        ))
        .expect("invalid observation records failed state");
    assert_eq!(
        &invalid_observation.status,
        &ApplicationBudgetStatus::Failed {
            reason: BudgetReason::ReleaseObservationInvalid,
            observed: None,
        }
    );

    let mut restored = applied.clone();
    restored
        .release(release_receipt(
            &applied,
            BudgetReleaseOutcome::Released,
            Some(BudgetReleaseObservation::RemainingLimits {
                limits: ApplicationBudgetLimits::default(),
            }),
            Some(30),
        ))
        .expect("verified empty observation restores");
    assert_eq!(
        &restored.status,
        &ApplicationBudgetStatus::Released {
            reason: BudgetReason::Restored,
            observed: Some(ApplicationBudgetLimits::default()),
        }
    );
    assert_eq!(
        restored.audit.last().expect("audit").state,
        BudgetLifecycleState::Released
    );

    let mut exited = applied.clone();
    exited
        .release(release_receipt(
            &applied,
            BudgetReleaseOutcome::TargetExited,
            Some(BudgetReleaseObservation::TargetGone),
            Some(31),
        ))
        .expect("observed target exit releases");
    assert_eq!(
        &exited.status,
        &ApplicationBudgetStatus::Released {
            reason: BudgetReason::ProcessExited,
            observed: None,
        }
    );

    let mut exit_unobserved = applied.clone();
    exit_unobserved
        .release(release_receipt(
            &applied,
            BudgetReleaseOutcome::TargetExited,
            None,
            Some(31),
        ))
        .expect("unobserved exit records failed state");
    assert_eq!(
        &exit_unobserved.status,
        &ApplicationBudgetStatus::Failed {
            reason: BudgetReason::ReleaseUnverified,
            observed: None,
        }
    );

    let mut planned = planned_with(memory_limits());
    planned
        .release(release_receipt(
            &planned,
            BudgetReleaseOutcome::Released,
            None,
            Some(32),
        ))
        .expect("planned budget discarded");
    assert_eq!(
        &planned.status,
        &ApplicationBudgetStatus::Released {
            reason: BudgetReason::PlannedDiscarded,
            observed: None,
        }
    );

    let mut released = restored;
    let repeated = release_receipt(&released, BudgetReleaseOutcome::Released, None, Some(33));
    assert_eq!(
        released.release(repeated),
        Err(BudgetTransitionError::InvalidTransition {
            from: BudgetLifecycleState::Released,
            to: BudgetLifecycleState::Released,
        })
    );
}

#[test]
fn expiry_is_only_a_due_signal_and_release_still_requires_observation() {
    let spec = valid_spec(ApplicationBudgetSpec {
        id: ApplicationBudgetId::new("budget-expiring").expect("id"),
        target: target(),
        limits: memory_limits(),
        expires_at_ms: Some(1_000),
    });
    let mut budget = ApplicationBudget::new(spec).expect("budget");
    assert!(!budget.needs_release_at(999));
    assert!(!budget.needs_release_at(1_000));

    plan_budget(&mut budget, Some(10));
    let receipt = apply_receipt(&budget, memory_limits(), Some(20));
    budget.mark_applied(receipt).expect("apply");
    assert!(budget.needs_release_at(1_000));

    let unobserved = release_receipt(&budget, BudgetReleaseOutcome::Released, None, Some(1_000));
    assert_eq!(
        budget.expire(999, unobserved.clone()),
        Err(BudgetTransitionError::NotExpired)
    );
    assert!(matches!(
        &budget.status,
        ApplicationBudgetStatus::Applied { .. }
    ));
    budget.expire(1_000, unobserved).expect("expiry attempt");
    assert_eq!(
        &budget.status,
        &ApplicationBudgetStatus::Failed {
            reason: BudgetReason::ReleaseUnverified,
            observed: None,
        }
    );

    let spec = valid_spec(ApplicationBudgetSpec {
        id: ApplicationBudgetId::new("budget-expiring-verified").expect("id"),
        target: target(),
        limits: memory_limits(),
        expires_at_ms: Some(1_000),
    });
    let mut verified = ApplicationBudget::new(spec).expect("budget");
    plan_budget(&mut verified, Some(10));
    let receipt = apply_receipt(&verified, memory_limits(), Some(20));
    verified.mark_applied(receipt).expect("apply");
    verified
        .expire(
            2_000,
            release_receipt(
                &verified,
                BudgetReleaseOutcome::Released,
                Some(BudgetReleaseObservation::RemainingLimits {
                    limits: ApplicationBudgetLimits::default(),
                }),
                Some(2_000),
            ),
        )
        .expect("verified expiry release");
    assert_eq!(verified.status.kind(), BudgetLifecycleState::Released);
}

#[test]
fn platform_support_helper_returns_typed_matrix() {
    assert_eq!(
        application_budget_platform_support(BudgetPlatform::Linux),
        Ok(())
    );
    assert_eq!(
        application_budget_platform_support(BudgetPlatform::Windows),
        Err(BudgetReason::WindowsJobObjectNotImplemented)
    );
    assert_eq!(
        application_budget_platform_support(BudgetPlatform::MacOs),
        Err(BudgetReason::MacOsNoEnforcementMechanism)
    );
}

#[test]
fn audit_stays_bounded_and_serialization_is_deterministic() {
    let mut budget = applied_with(combined_limits());
    budget
        .release(release_receipt(
            &budget,
            BudgetReleaseOutcome::Released,
            Some(BudgetReleaseObservation::RemainingLimits {
                limits: ApplicationBudgetLimits::default(),
            }),
            Some(30),
        ))
        .expect("verified release");
    let encoded = serde_json::to_string(&budget).expect("serialize");
    assert_eq!(
        encoded,
        serde_json::to_string(&budget).expect("deterministic serialize")
    );
    let decoded: ApplicationBudget = serde_json::from_str(&encoded).expect("deserialize");
    assert_eq!(decoded, budget);
    let value: serde_json::Value = serde_json::from_str(&encoded).expect("json value");
    assert_eq!(value["status"]["state"], "released");
    assert_eq!(value["status"]["reason"], "restored");
    assert_eq!(value["spec"]["limits"]["memory_max_bytes"], 1_000);
    assert_eq!(value["audit"][0]["state"], "planned");
    assert_eq!(value["audit"][2]["state"], "released");

    let mut many = ApplicationBudget::new(spec_with(memory_limits())).expect("budget");
    for at_ms in 0..(MAX_BUDGET_AUDIT_ENTRIES as u64 + 10) {
        many.decline(BudgetReason::UserDeclined, Some(at_ms))
            .expect("decline");
    }
    assert_eq!(many.audit.len(), MAX_BUDGET_AUDIT_ENTRIES);
    assert_eq!(
        many.audit.last().expect("last audit").at_ms,
        Some(MAX_BUDGET_AUDIT_ENTRIES as u64 + 9)
    );
}
