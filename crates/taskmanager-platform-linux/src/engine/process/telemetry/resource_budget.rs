//! Linux per-application resource budget execution plan seam over the existing
//! cgroup-v2 authorization pipeline (DIAG-0907).
//!
//! This module is pure planning and mapping only: it validates a core budget
//! spec, checks fixture host capability/delegation facts, maps CPU quota and
//! memory ceiling onto [`CgroupLimitRequest`], builds the existing
//! [`CgroupLimitPlan`] for a unified cgroup path and requires explicit
//! confirmation through [`authorize_cgroup_limit_plan`]. It performs no
//! procfs/cgroupfs reads, no file writes and no cgroup mutation.

// This vertical slice is mounted and exercised through tests; wiring it into
// runtime composition is a separate task, so non-test dead-code is scoped here.
#![cfg_attr(not(test), allow(dead_code))]

use serde::{Deserialize, Serialize};

use taskforest_core::core::process_telemetry::{LimitValue, ProcessIdentity};
use taskforest_core::core::resource_budget::{
    ApplicationBudgetId, ApplicationBudgetSpec, ApplicationBudgetTarget, BudgetLimitKind,
    BudgetValidationError, validate_budget_spec,
};

use super::resources::{
    AuthorizedCgroupLimitPlan, CgroupCpuLimit, CgroupLimitConfirmation, CgroupLimitPlan,
    CgroupLimitPlanError, CgroupLimitRequest, CgroupMembership, authorize_cgroup_limit_plan,
    plan_cgroup_limits,
};

/// Kernel cgroup-v2 `cpu.max` period bounds in microseconds (1ms..1s).
pub const MIN_LINUX_CGROUP_CPU_PERIOD_US: u64 = 1_000;
pub const MAX_LINUX_CGROUP_CPU_PERIOD_US: u64 = 1_000_000;
/// Kernel cgroup-v2 minimum finite CPU quota in microseconds.
pub const MIN_LINUX_CGROUP_CPU_QUOTA_US: u64 = 1_000;

/// Pure fixture fact for Linux cgroup-v2 user delegation state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinuxCgroupDelegation {
    /// The target cgroup subtree is delegated to the requesting user.
    Delegated,
    /// cgroup v2 is mounted but the target subtree is not delegated.
    NotDelegated,
    /// Access to the cgroup filesystem was denied.
    PermissionDenied,
}

/// Pure host capability facts supplied by the platform probe (or a fixture).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LinuxCgroupBudgetFacts {
    pub unified_v2: bool,
    pub memory_controller: bool,
    pub cpu_controller: bool,
    pub delegation: LinuxCgroupDelegation,
}

/// Typed result of probing host capability and delegation without I/O.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LinuxCgroupBudgetCapability {
    Supported,
    Unsupported {
        reason: LinuxBudgetUnsupportedReason,
    },
    PermissionDenied {
        reason: LinuxBudgetPermissionReason,
    },
}

/// Typed reason Linux cgroup-v2 cannot enforce a budget in this slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinuxBudgetUnsupportedReason {
    UnifiedCgroupV2Unavailable,
    MissingUnifiedCgroup,
    MemoryControllerUnavailable,
    CpuControllerUnavailable,
    CpuWeightUnsupported,
    IoWeightUnsupported,
}

/// Typed permission/delegation failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinuxBudgetPermissionReason {
    DelegationRequired,
    CgroupPermissionDenied,
}

/// Typed Linux cgroup-specific limit validation issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinuxBudgetLimitIssue {
    CpuPeriodOutOfRange,
    CpuQuotaOutOfRange,
}

/// Typed rejection from the pure Linux budget planning seam.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LinuxBudgetPlanError {
    InvalidRequest {
        issue: BudgetValidationError,
    },
    Unsupported {
        reason: LinuxBudgetUnsupportedReason,
    },
    PermissionDenied {
        reason: LinuxBudgetPermissionReason,
    },
    InvalidLimit {
        limit: BudgetLimitKind,
        issue: LinuxBudgetLimitIssue,
    },
    CgroupPlan {
        error: CgroupLimitPlanError,
    },
}

/// Pure capability probe over supplied host facts; performs no I/O.
#[must_use]
pub const fn probe_linux_cgroup_budget_capability(
    facts: &LinuxCgroupBudgetFacts,
) -> LinuxCgroupBudgetCapability {
    if !facts.unified_v2 {
        return LinuxCgroupBudgetCapability::Unsupported {
            reason: LinuxBudgetUnsupportedReason::UnifiedCgroupV2Unavailable,
        };
    }
    match facts.delegation {
        LinuxCgroupDelegation::Delegated => LinuxCgroupBudgetCapability::Supported,
        LinuxCgroupDelegation::NotDelegated => LinuxCgroupBudgetCapability::PermissionDenied {
            reason: LinuxBudgetPermissionReason::DelegationRequired,
        },
        LinuxCgroupDelegation::PermissionDenied => LinuxCgroupBudgetCapability::PermissionDenied {
            reason: LinuxBudgetPermissionReason::CgroupPermissionDenied,
        },
    }
}

/// Unauthorized cgroup-v2 limit plan bound to the original budget/target.
/// Authorization must still pass through [`CgroupLimitConfirmation`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinuxBudgetPlan {
    pub budget_id: ApplicationBudgetId,
    pub target: ApplicationBudgetTarget,
    pub cgroup_plan: CgroupLimitPlan,
}

impl LinuxBudgetPlan {
    #[must_use]
    pub const fn process_identity(&self) -> ProcessIdentity {
        self.target.process_identity()
    }

    /// Authorize the plan through the existing pipeline; the confirmation must
    /// allow writes and match the plan's exact process identity.
    pub fn authorize(
        &self,
        confirmation: CgroupLimitConfirmation,
    ) -> Result<AuthorizedCgroupLimitPlan, LinuxBudgetPlanError> {
        authorize_cgroup_limit_plan(self.cgroup_plan.clone(), confirmation)
            .map_err(|error| LinuxBudgetPlanError::CgroupPlan { error })
    }
}

/// Validate a core budget spec and plan its Linux cgroup-v2 limit operations
/// for the supplied memberships and pure capability facts.
///
/// Validation happens before capability/planning so an invalid limit is typed
/// as [`LinuxBudgetPlanError::InvalidRequest`] regardless of host state. The
/// existing cgroup pipeline expresses only memory ceiling and CPU quota; CPU
/// weight and I/O weight are typed unsupported rather than silently dropped.
pub fn plan_linux_application_budget(
    spec: &ApplicationBudgetSpec,
    facts: &LinuxCgroupBudgetFacts,
    memberships: &[CgroupMembership],
) -> Result<LinuxBudgetPlan, LinuxBudgetPlanError> {
    validate_budget_spec(spec).map_err(|issue| LinuxBudgetPlanError::InvalidRequest { issue })?;
    require_capability(facts)?;

    let limits = spec.limits;
    if limits.cpu_weight.is_some() {
        return Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::CpuWeightUnsupported,
        });
    }
    if limits.io_weight.is_some() {
        return Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::IoWeightUnsupported,
        });
    }
    if limits.memory_max_bytes.is_some() && !facts.memory_controller {
        return Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::MemoryControllerUnavailable,
        });
    }
    if limits.cpu_quota.is_some() && !facts.cpu_controller {
        return Err(LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::CpuControllerUnavailable,
        });
    }
    if let Some(quota) = limits.cpu_quota {
        if !(MIN_LINUX_CGROUP_CPU_PERIOD_US..=MAX_LINUX_CGROUP_CPU_PERIOD_US)
            .contains(&quota.period_us)
        {
            return Err(LinuxBudgetPlanError::InvalidLimit {
                limit: BudgetLimitKind::CpuQuota,
                issue: LinuxBudgetLimitIssue::CpuPeriodOutOfRange,
            });
        }
        if quota.quota_us < MIN_LINUX_CGROUP_CPU_QUOTA_US {
            return Err(LinuxBudgetPlanError::InvalidLimit {
                limit: BudgetLimitKind::CpuQuota,
                issue: LinuxBudgetLimitIssue::CpuQuotaOutOfRange,
            });
        }
    }

    let request = CgroupLimitRequest {
        memory_max: limits.memory_max_bytes.map(LimitValue::Value),
        memory_high: None,
        cpu_max: limits.cpu_quota.map(|quota| CgroupCpuLimit {
            quota_us: LimitValue::Value(quota.quota_us),
            period_us: quota.period_us,
        }),
        pids_max: None,
    };
    let identity = spec.target.process_identity();
    let cgroup_plan =
        plan_cgroup_limits(identity, memberships, request).map_err(map_cgroup_plan_error)?;
    Ok(LinuxBudgetPlan {
        budget_id: spec.id.clone(),
        target: spec.target.clone(),
        cgroup_plan,
    })
}

fn require_capability(facts: &LinuxCgroupBudgetFacts) -> Result<(), LinuxBudgetPlanError> {
    match probe_linux_cgroup_budget_capability(facts) {
        LinuxCgroupBudgetCapability::Supported => Ok(()),
        LinuxCgroupBudgetCapability::Unsupported { reason } => {
            Err(LinuxBudgetPlanError::Unsupported { reason })
        }
        LinuxCgroupBudgetCapability::PermissionDenied { reason } => {
            Err(LinuxBudgetPlanError::PermissionDenied { reason })
        }
    }
}

fn map_cgroup_plan_error(error: CgroupLimitPlanError) -> LinuxBudgetPlanError {
    match error {
        CgroupLimitPlanError::MissingUnifiedCgroup => LinuxBudgetPlanError::Unsupported {
            reason: LinuxBudgetUnsupportedReason::MissingUnifiedCgroup,
        },
        CgroupLimitPlanError::InvalidCpuPeriod => LinuxBudgetPlanError::InvalidLimit {
            limit: BudgetLimitKind::CpuQuota,
            issue: LinuxBudgetLimitIssue::CpuPeriodOutOfRange,
        },
        CgroupLimitPlanError::EmptyRequest => LinuxBudgetPlanError::InvalidRequest {
            issue: BudgetValidationError::EmptyLimits,
        },
        CgroupLimitPlanError::MissingIdentity
        | CgroupLimitPlanError::NotConfirmed
        | CgroupLimitPlanError::ConfirmationIdentityMismatch => {
            LinuxBudgetPlanError::CgroupPlan { error }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_resource_budget_tests.rs"]
mod tests;
