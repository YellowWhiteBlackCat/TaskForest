//! test-intent: behavior
//!
//! Linux application-budget seam behavior tests: existing cgroup-v2 plan
//! mapping, explicit authorization, typed capability/delegation/limit failures,
//! validation ordering and deterministic serialization (pure fixtures, no I/O).

use super::super::resources::CgroupLimitFile;
use super::*;
use taskforest_core::ProviderId;
use taskforest_core::core::process::ProcessLiveKey;
use taskforest_core::core::process_telemetry::ProcessIdentity;
use taskforest_core::core::resource_budget::{
    ApplicationBudgetId, ApplicationBudgetLimits, ApplicationBudgetSpec, ApplicationBudgetTarget,
    BudgetCpuQuota, BudgetLimitKind, BudgetValidationError, MAX_BUDGET_CPU_WEIGHT,
    MAX_BUDGET_MEMORY_MAX_BYTES, MIN_BUDGET_CPU_WEIGHT, MIN_BUDGET_MEMORY_MAX_BYTES,
    validate_budget_spec,
};

fn live_key(pid: u32, start_token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, start_token).expect("valid process identity")
}

fn budget_id() -> ApplicationBudgetId {
    ApplicationBudgetId::new("budget-linux-1").expect("valid budget id")
}

fn target() -> ApplicationBudgetTarget {
    ApplicationBudgetTarget::Process {
        process: live_key(42, 900),
    }
}

fn spec(limits: ApplicationBudgetLimits) -> ApplicationBudgetSpec {
    let spec = ApplicationBudgetSpec {
        id: budget_id(),
        target: target(),
        limits,
        expires_at_ms: None,
    };
    validate_budget_spec(&spec).expect("valid budget spec");
    spec
}

fn combined_limits() -> ApplicationBudgetLimits {
    ApplicationBudgetLimits {
        cpu_quota: Some(BudgetCpuQuota {
            quota_us: 50_000,
            period_us: 100_000,
        }),
        memory_max_bytes: Some(1_048_576),
        ..ApplicationBudgetLimits::default()
    }
}

fn unified_memberships() -> Vec<CgroupMembership> {
    vec![CgroupMembership {
        provider: ProviderId::borrowed("linux.cgroup"),
        native_hierarchy_id: Some(0),
        capabilities: Vec::new(),
        native_locator: "/user.slice/app.scope".into(),
    }]
}

fn facts() -> LinuxCgroupBudgetFacts {
    LinuxCgroupBudgetFacts {
        unified_v2: true,
        memory_controller: true,
        cpu_controller: true,
        delegation: LinuxCgroupDelegation::Delegated,
    }
}

#[test]
fn plan_maps_quota_and_memory_into_existing_cgroup_limit_operations() {
    let spec = spec(combined_limits());
    let plan = plan_linux_application_budget(&spec, &facts(), &unified_memberships())
        .expect("cgroup budget plan");

    assert_eq!(plan.budget_id, spec.id);
    assert_eq!(plan.target, spec.target);
    assert_eq!(
        plan.process_identity(),
        ProcessIdentity {
            pid: 42,
            start_token: 900,
        }
    );
    assert_eq!(
        plan.cgroup_plan.identity,
        ProcessIdentity {
            pid: 42,
            start_token: 900,
        }
    );
    assert_eq!(plan.cgroup_plan.group_path, "/user.slice/app.scope");
    assert_eq!(plan.cgroup_plan.operations.len(), 2);
    assert_eq!(
        plan.cgroup_plan.operations[0].target,
        CgroupLimitFile::Memory
    );
    assert_eq!(plan.cgroup_plan.operations[0].value, "1048576");
    assert_eq!(plan.cgroup_plan.operations[1].target, CgroupLimitFile::Cpu);
    assert_eq!(plan.cgroup_plan.operations[1].value, "50000 100000");
}

#[test]
fn plan_requires_explicit_confirmation_bound_to_exact_process_identity() {
    let plan =
        plan_linux_application_budget(&spec(combined_limits()), &facts(), &unified_memberships())
            .expect("plan");
    let identity = plan.process_identity();

    assert_eq!(
        plan.authorize(CgroupLimitConfirmation {
            identity,
            allow_write: false,
        }),
        Err(LinuxBudgetPlanError::CgroupPlan {
            error: CgroupLimitPlanError::NotConfirmed,
        })
    );
    assert_eq!(
        plan.authorize(CgroupLimitConfirmation {
            identity: ProcessIdentity {
                start_token: 901,
                ..identity
            },
            allow_write: true,
        }),
        Err(LinuxBudgetPlanError::CgroupPlan {
            error: CgroupLimitPlanError::ConfirmationIdentityMismatch,
        })
    );

    let authorized = plan
        .authorize(CgroupLimitConfirmation {
            identity,
            allow_write: true,
        })
        .expect("matching explicit confirmation authorizes plan");
    assert_eq!(authorized.plan(), &plan.cgroup_plan);
}

#[test]
fn invalid_limits_are_rejected_before_capability_or_cgroup_planning() {
    let empty = ApplicationBudgetSpec {
        id: budget_id(),
        target: target(),
        limits: ApplicationBudgetLimits::default(),
        expires_at_ms: None,
    };
    let mut denied_facts = facts();
    denied_facts.delegation = LinuxCgroupDelegation::NotDelegated;
    assert_eq!(
        plan_linux_application_budget(&empty, &denied_facts, &[]),
        Err(LinuxBudgetPlanError::InvalidRequest {
            issue: BudgetValidationError::EmptyLimits,
        })
    );

    let zero_memory = ApplicationBudgetSpec {
        id: budget_id(),
        target: target(),
        limits: ApplicationBudgetLimits {
            memory_max_bytes: Some(0),
            ..ApplicationBudgetLimits::default()
        },
        expires_at_ms: None,
    };
    assert_eq!(
        plan_linux_application_budget(&zero_memory, &facts(), &unified_memberships()),
        Err(LinuxBudgetPlanError::InvalidRequest {
            issue: BudgetValidationError::LimitOutOfRange {
                limit: BudgetLimitKind::MemoryMax,
                value: 0,
                minimum: MIN_BUDGET_MEMORY_MAX_BYTES,
                maximum: MAX_BUDGET_MEMORY_MAX_BYTES,
            },
        })
    );

    let bad_weight = ApplicationBudgetSpec {
        id: budget_id(),
        target: target(),
        limits: ApplicationBudgetLimits {
            cpu_weight: Some(0),
            ..ApplicationBudgetLimits::default()
        },
        expires_at_ms: None,
    };
    assert_eq!(
        plan_linux_application_budget(&bad_weight, &facts(), &unified_memberships()),
        Err(LinuxBudgetPlanError::InvalidRequest {
            issue: BudgetValidationError::LimitOutOfRange {
                limit: BudgetLimitKind::CpuWeight,
                value: 0,
                minimum: u64::from(MIN_BUDGET_CPU_WEIGHT),
                maximum: u64::from(MAX_BUDGET_CPU_WEIGHT),
            },
        })
    );
}

#[test]
fn unsupported_capability_controller_and_host_path_are_typed() {
    let mut no_unified = facts();
    no_unified.unified_v2 = false;
    assert_eq!(
        probe_linux_cgroup_budget_capability(&no_unified),
        LinuxCgroupBudgetCapability::Unsupported {
            reason: LinuxBudgetUnsupportedReason::UnifiedCgroupV2Unavailable,
        }
    );
    assert_eq!(
        plan_linux_application_budget(
            &spec(combined_limits()),
            &no_unified,
            &unified_memberships()
        ),
        Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::UnifiedCgroupV2Unavailable,
        })
    );

    let mut no_memory_controller = facts();
    no_memory_controller.memory_controller = false;
    assert_eq!(
        plan_linux_application_budget(
            &spec(combined_limits()),
            &no_memory_controller,
            &unified_memberships(),
        ),
        Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::MemoryControllerUnavailable,
        })
    );
    let cpu_only = ApplicationBudgetLimits {
        cpu_quota: Some(BudgetCpuQuota {
            quota_us: 50_000,
            period_us: 100_000,
        }),
        ..ApplicationBudgetLimits::default()
    };
    assert!(
        plan_linux_application_budget(
            &spec(cpu_only),
            &no_memory_controller,
            &unified_memberships()
        )
        .is_ok()
    );

    let mut no_cpu_controller = facts();
    no_cpu_controller.cpu_controller = false;
    assert_eq!(
        plan_linux_application_budget(
            &spec(combined_limits()),
            &no_cpu_controller,
            &unified_memberships(),
        ),
        Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::CpuControllerUnavailable,
        })
    );

    let mut v1_only = unified_memberships();
    v1_only[0].native_hierarchy_id = Some(1);
    assert_eq!(
        plan_linux_application_budget(&spec(combined_limits()), &facts(), &v1_only),
        Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::MissingUnifiedCgroup,
        })
    );

    let mut escaped = unified_memberships();
    escaped[0].native_locator = "/../escape".into();
    assert_eq!(
        plan_linux_application_budget(&spec(combined_limits()), &facts(), &escaped),
        Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::MissingUnifiedCgroup,
        })
    );
}

#[test]
fn permission_and_delegation_failures_are_typed() {
    let mut not_delegated = facts();
    not_delegated.delegation = LinuxCgroupDelegation::NotDelegated;
    assert_eq!(
        probe_linux_cgroup_budget_capability(&not_delegated),
        LinuxCgroupBudgetCapability::PermissionDenied {
            reason: LinuxBudgetPermissionReason::DelegationRequired,
        }
    );
    assert_eq!(
        plan_linux_application_budget(
            &spec(combined_limits()),
            &not_delegated,
            &unified_memberships(),
        ),
        Err(LinuxBudgetPlanError::PermissionDenied {
            reason: LinuxBudgetPermissionReason::DelegationRequired,
        })
    );

    let mut denied = facts();
    denied.delegation = LinuxCgroupDelegation::PermissionDenied;
    assert_eq!(
        probe_linux_cgroup_budget_capability(&denied),
        LinuxCgroupBudgetCapability::PermissionDenied {
            reason: LinuxBudgetPermissionReason::CgroupPermissionDenied,
        }
    );
    assert_eq!(
        plan_linux_application_budget(&spec(combined_limits()), &denied, &unified_memberships()),
        Err(LinuxBudgetPlanError::PermissionDenied {
            reason: LinuxBudgetPermissionReason::CgroupPermissionDenied,
        })
    );
}

#[test]
fn impossible_linux_limits_and_unsupported_weights_are_typed() {
    for period_us in [500, 1_000_001] {
        let limits = ApplicationBudgetLimits {
            cpu_quota: Some(BudgetCpuQuota {
                quota_us: 50_000,
                period_us,
            }),
            ..ApplicationBudgetLimits::default()
        };
        assert_eq!(
            plan_linux_application_budget(&spec(limits), &facts(), &unified_memberships()),
            Err(LinuxBudgetPlanError::InvalidLimit {
                limit: BudgetLimitKind::CpuQuota,
                issue: LinuxBudgetLimitIssue::CpuPeriodOutOfRange,
            })
        );
    }

    let low_quota = ApplicationBudgetLimits {
        cpu_quota: Some(BudgetCpuQuota {
            quota_us: 500,
            period_us: 100_000,
        }),
        ..ApplicationBudgetLimits::default()
    };
    assert_eq!(
        plan_linux_application_budget(&spec(low_quota), &facts(), &unified_memberships()),
        Err(LinuxBudgetPlanError::InvalidLimit {
            limit: BudgetLimitKind::CpuQuota,
            issue: LinuxBudgetLimitIssue::CpuQuotaOutOfRange,
        })
    );

    let cpu_weight = ApplicationBudgetLimits {
        cpu_weight: Some(100),
        memory_max_bytes: Some(1_048_576),
        ..ApplicationBudgetLimits::default()
    };
    assert_eq!(
        plan_linux_application_budget(&spec(cpu_weight), &facts(), &unified_memberships()),
        Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::CpuWeightUnsupported,
        })
    );

    let io_weight = ApplicationBudgetLimits {
        io_weight: Some(100),
        ..ApplicationBudgetLimits::default()
    };
    assert_eq!(
        plan_linux_application_budget(&spec(io_weight), &facts(), &unified_memberships()),
        Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::IoWeightUnsupported,
        })
    );
}

#[test]
fn plan_serialization_is_deterministic_and_round_trips() {
    let plan =
        plan_linux_application_budget(&spec(combined_limits()), &facts(), &unified_memberships())
            .expect("plan");
    let encoded = serde_json::to_string(&plan).expect("serialize plan");
    assert_eq!(
        encoded,
        serde_json::to_string(&plan).expect("deterministic serialize")
    );
    let decoded: LinuxBudgetPlan = serde_json::from_str(&encoded).expect("deserialize plan");
    assert_eq!(decoded, plan);
    let value: serde_json::Value = serde_json::from_str(&encoded).expect("json value");
    assert_eq!(value["target"]["kind"], "process");
    assert_eq!(value["cgroup_plan"]["group_path"], "/user.slice/app.scope");
    assert_eq!(
        value["cgroup_plan"]["operations"][0]["target"],
        "memory_max"
    );
    assert_eq!(
        value["cgroup_plan"]["operations"][1]["value"],
        "50000 100000"
    );
}
