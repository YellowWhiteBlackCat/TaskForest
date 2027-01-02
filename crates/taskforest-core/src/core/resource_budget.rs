//! Per-application resource budgets: typed CPU quota/weight, memory ceiling,
//! optional I/O weight, default-off lifecycle, honest execution receipts,
//! release/expiry semantics and platform support (DIAG-0907).
//!
//! Budgets are disabled and not applied by default. A budget can enter
//! [`ApplicationBudgetStatus::Applied`] only with an explicit external receipt
//! carrying observed limits read back from the enforcing platform; release
//! claims restoration only when an observation confirms it. Core never kills
//! or cleans up processes, never reads a clock and never performs OS I/O.

use serde::{Deserialize, Serialize};

use crate::core::process::ProcessLiveKey;
use crate::core::process_telemetry::ProcessIdentity;

pub const MAX_APPLICATION_BUDGET_ID_CHARS: usize = 128;
pub const MAX_BUDGET_APPLICATION_KEY_CHARS: usize = 256;
pub const MAX_BUDGET_AUDIT_ENTRIES: usize = 64;
pub const MIN_BUDGET_CPU_QUOTA_US: u64 = 1;
pub const MAX_BUDGET_CPU_QUOTA_US: u64 = 1_000_000_000_000;
pub const MIN_BUDGET_CPU_PERIOD_US: u64 = 1;
pub const MAX_BUDGET_CPU_PERIOD_US: u64 = 10_000_000;
pub const MIN_BUDGET_CPU_WEIGHT: u32 = 1;
pub const MAX_BUDGET_CPU_WEIGHT: u32 = 10_000;
pub const MIN_BUDGET_MEMORY_MAX_BYTES: u64 = 1;
pub const MAX_BUDGET_MEMORY_MAX_BYTES: u64 = 1 << 50;
pub const MIN_BUDGET_IO_WEIGHT: u32 = 1;
pub const MAX_BUDGET_IO_WEIGHT: u32 = 10_000;

const CPU_QUOTA_BOUNDS: (u64, u64) = (MIN_BUDGET_CPU_QUOTA_US, MAX_BUDGET_CPU_QUOTA_US);
const CPU_PERIOD_BOUNDS: (u64, u64) = (MIN_BUDGET_CPU_PERIOD_US, MAX_BUDGET_CPU_PERIOD_US);
const CPU_WEIGHT_BOUNDS: (u64, u64) = (MIN_BUDGET_CPU_WEIGHT as u64, MAX_BUDGET_CPU_WEIGHT as u64);
const MEMORY_BOUNDS: (u64, u64) = (MIN_BUDGET_MEMORY_MAX_BYTES, MAX_BUDGET_MEMORY_MAX_BYTES);
const IO_WEIGHT_BOUNDS: (u64, u64) = (MIN_BUDGET_IO_WEIGHT as u64, MAX_BUDGET_IO_WEIGHT as u64);

/// Stable caller-assigned identifier for one application budget.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ApplicationBudgetId(String);

impl ApplicationBudgetId {
    pub fn new(value: impl Into<String>) -> Result<Self, BudgetValidationError> {
        let trimmed = value.into().trim().to_owned();
        budget_id_text(&trimmed)?;
        Ok(Self(trimmed))
    }
}

/// Validated application launcher key, never a fuzzy display name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BudgetApplicationKey(String);

impl BudgetApplicationKey {
    pub fn new(value: impl Into<String>) -> Result<Self, BudgetValidationError> {
        let trimmed = value.into().trim().to_owned();
        application_key_text(&trimmed)?;
        Ok(Self(trimmed))
    }
}

fn budget_id_text(text: &str) -> Result<(), BudgetValidationError> {
    if text.trim().is_empty() {
        return Err(BudgetValidationError::EmptyBudgetId);
    }
    if text.trim().chars().count() > MAX_APPLICATION_BUDGET_ID_CHARS {
        return Err(BudgetValidationError::BudgetIdTooLong);
    }
    Ok(())
}

fn application_key_text(text: &str) -> Result<(), BudgetValidationError> {
    if text.trim().is_empty() {
        return Err(BudgetValidationError::EmptyApplicationKey);
    }
    if text.trim().chars().count() > MAX_BUDGET_APPLICATION_KEY_CHARS {
        return Err(BudgetValidationError::ApplicationKeyTooLong);
    }
    Ok(())
}

/// Typed reason a budget spec or receipt value was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "issue", rename_all = "snake_case")]
pub enum BudgetValidationError {
    EmptyBudgetId,
    BudgetIdTooLong,
    EmptyApplicationKey,
    ApplicationKeyTooLong,
    EmptyLimits,
    LimitOutOfRange {
        limit: BudgetLimitKind,
        value: u64,
        minimum: u64,
        maximum: u64,
    },
}

/// One budget dimension, used by typed validation and failure reasons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetLimitKind {
    CpuQuota,
    CpuWeight,
    MemoryMax,
    IoWeight,
}

/// Exact budget target: an application/process target always carries PID plus
/// start token so a reused PID never inherits a prior budget.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ApplicationBudgetTarget {
    Application {
        application: BudgetApplicationKey,
        process: ProcessLiveKey,
    },
    Process {
        process: ProcessLiveKey,
    },
}

impl ApplicationBudgetTarget {
    pub const fn process_identity(&self) -> ProcessIdentity {
        match self {
            Self::Application { process, .. } | Self::Process { process } => process.identity(),
        }
    }
}

/// CPU bandwidth quota: CPU-time granted in one period, both in microseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BudgetCpuQuota {
    pub quota_us: u64,
    pub period_us: u64,
}

/// Typed requested (or observed) budget limits. Every dimension is optional and
/// finite: `None` means "not requested/not observed", never zero or unlimited.
/// Unsigned fields exclude negative and NaN values; inclusive bounds reject zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct ApplicationBudgetLimits {
    #[serde(default)]
    pub cpu_quota: Option<BudgetCpuQuota>,
    #[serde(default)]
    pub cpu_weight: Option<u32>,
    #[serde(default)]
    pub memory_max_bytes: Option<u64>,
    #[serde(default)]
    pub io_weight: Option<u32>,
}

impl ApplicationBudgetLimits {
    pub fn validate(&self) -> Result<(), BudgetValidationError> {
        if self.cpu_quota.is_none()
            && self.cpu_weight.is_none()
            && self.memory_max_bytes.is_none()
            && self.io_weight.is_none()
        {
            return Err(BudgetValidationError::EmptyLimits);
        }
        self.validate_present_values()
    }

    fn validate_present_values(&self) -> Result<(), BudgetValidationError> {
        if let Some(quota) = self.cpu_quota {
            range_error(BudgetLimitKind::CpuQuota, quota.quota_us, CPU_QUOTA_BOUNDS)?;
            range_error(
                BudgetLimitKind::CpuQuota,
                quota.period_us,
                CPU_PERIOD_BOUNDS,
            )?;
        }
        if let Some(weight) = self.cpu_weight {
            range_error(
                BudgetLimitKind::CpuWeight,
                u64::from(weight),
                CPU_WEIGHT_BOUNDS,
            )?;
        }
        if let Some(bytes) = self.memory_max_bytes {
            range_error(BudgetLimitKind::MemoryMax, bytes, MEMORY_BOUNDS)?;
        }
        if let Some(weight) = self.io_weight {
            range_error(
                BudgetLimitKind::IoWeight,
                u64::from(weight),
                IO_WEIGHT_BOUNDS,
            )?;
        }
        Ok(())
    }
}

fn range_error(
    limit: BudgetLimitKind,
    value: u64,
    (minimum, maximum): (u64, u64),
) -> Result<(), BudgetValidationError> {
    if (minimum..=maximum).contains(&value) {
        return Ok(());
    }
    Err(BudgetValidationError::LimitOutOfRange {
        limit,
        value,
        minimum,
        maximum,
    })
}

/// Complete validated budget request definition. `expires_at_ms` is a
/// caller-supplied absolute timestamp; core never reads a clock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationBudgetSpec {
    pub id: ApplicationBudgetId,
    pub target: ApplicationBudgetTarget,
    pub limits: ApplicationBudgetLimits,
    #[serde(default)]
    pub expires_at_ms: Option<u64>,
}

/// Revalidate a specification decoded from an external payload.
pub fn validate_budget_spec(spec: &ApplicationBudgetSpec) -> Result<(), BudgetValidationError> {
    budget_id_text(&spec.id.0)?;
    if let ApplicationBudgetTarget::Application { application, .. } = &spec.target {
        application_key_text(&application.0)?;
    }
    spec.limits.validate()
}

/// Explicit consent bound to one budget and its exact target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetConfirmation {
    pub confirmed: bool,
    pub budget_id: ApplicationBudgetId,
    pub target: ApplicationBudgetTarget,
}

/// Typed platform axis for the pure support decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetPlatform {
    Linux,
    Windows,
    MacOs,
}

/// Typed reason a budget is unsupported, declined, permission-denied or failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetReason {
    UserDeclined,
    ConsentWithdrawn,
    WindowsJobObjectNotImplemented,
    MacOsNoEnforcementMechanism,
    LinuxCgroupV2Unavailable,
    RequiredControllerUnavailable { limit: BudgetLimitKind },
    LimitUnsupported { limit: BudgetLimitKind },
    LinuxDelegationRequired,
    LinuxCgroupWriteDenied,
    PlatformPermissionDenied,
    ApplyFailed,
    ReleaseFailed,
    ReleaseUnverified,
    ReleaseStillEnforced { limit: BudgetLimitKind },
    ReleaseObservationInconsistent,
    ReleaseObservationInvalid,
    Restored,
    ProcessExited,
    PlannedDiscarded,
}

/// Pure support matrix: Linux cgroup v2 is supported; Windows Job Objects are
/// typed unsupported in this slice; macOS has no supported mechanism.
pub const fn application_budget_platform_support(
    platform: BudgetPlatform,
) -> Result<(), BudgetReason> {
    match platform {
        BudgetPlatform::Linux => Ok(()),
        BudgetPlatform::Windows => Err(BudgetReason::WindowsJobObjectNotImplemented),
        BudgetPlatform::MacOs => Err(BudgetReason::MacOsNoEnforcementMechanism),
    }
}

/// External receipt proving a backend observed the applied limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetApplyReceipt {
    pub budget_id: ApplicationBudgetId,
    pub target: ApplicationBudgetTarget,
    pub observed: ApplicationBudgetLimits,
    pub observed_at_ms: Option<u64>,
}

/// Typed backend outcome carried by a release attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetReleaseOutcome {
    Released,
    TargetExited,
    Failed,
}

/// Explicit observation proving what remains after a release attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "observation", rename_all = "snake_case")]
pub enum BudgetReleaseObservation {
    RemainingLimits { limits: ApplicationBudgetLimits },
    TargetGone,
}

/// External release receipt. Observations are optional so a failed or
/// unverified release is represented honestly without claiming restoration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetReleaseReceipt {
    pub budget_id: ApplicationBudgetId,
    pub target: ApplicationBudgetTarget,
    pub outcome: BudgetReleaseOutcome,
    pub observation: Option<BudgetReleaseObservation>,
    pub observed_at_ms: Option<u64>,
}

/// Coarse lifecycle state for audit and transition errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetLifecycleState {
    Disabled,
    Planned,
    Applied,
    Released,
    Declined,
    Unsupported,
    PermissionDenied,
    Failed,
}

/// Full lifecycle status. `Applied` always contains an explicit receipt;
/// `Released` never claims restoration without an observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ApplicationBudgetStatus {
    Disabled,
    Planned,
    Applied {
        receipt: BudgetApplyReceipt,
    },
    Released {
        reason: BudgetReason,
        observed: Option<ApplicationBudgetLimits>,
    },
    Declined {
        reason: BudgetReason,
    },
    Unsupported {
        reason: BudgetReason,
    },
    PermissionDenied {
        reason: BudgetReason,
    },
    Failed {
        reason: BudgetReason,
        observed: Option<ApplicationBudgetLimits>,
    },
}

impl ApplicationBudgetStatus {
    pub const fn kind(&self) -> BudgetLifecycleState {
        match self {
            Self::Disabled => BudgetLifecycleState::Disabled,
            Self::Planned => BudgetLifecycleState::Planned,
            Self::Applied { .. } => BudgetLifecycleState::Applied,
            Self::Released { .. } => BudgetLifecycleState::Released,
            Self::Declined { .. } => BudgetLifecycleState::Declined,
            Self::Unsupported { .. } => BudgetLifecycleState::Unsupported,
            Self::PermissionDenied { .. } => BudgetLifecycleState::PermissionDenied,
            Self::Failed { .. } => BudgetLifecycleState::Failed,
        }
    }
}

/// One bounded, clock-free audit entry; timestamps come from the caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetAuditEntry {
    pub state: BudgetLifecycleState,
    pub at_ms: Option<u64>,
}

/// Typed transition rejection that leaves lifecycle state unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum BudgetTransitionError {
    InvalidSpec {
        issue: BudgetValidationError,
    },
    ConfirmationRequired,
    ConfirmationMismatch,
    InvalidTransition {
        from: BudgetLifecycleState,
        to: BudgetLifecycleState,
    },
    ReceiptBudgetIdMismatch,
    ReceiptTargetMismatch,
    InvalidObservedLimits {
        issue: BudgetValidationError,
    },
    UnobservedLimit {
        limit: BudgetLimitKind,
    },
    ObservedLimitNotRestrictive {
        limit: BudgetLimitKind,
    },
    NotExpired,
}

fn invalid(from: BudgetLifecycleState, to: BudgetLifecycleState) -> BudgetTransitionError {
    BudgetTransitionError::InvalidTransition { from, to }
}

/// One application budget record: validated spec, default-off lifecycle status,
/// observed vs requested limits and bounded audit trail. No kill/cleanup action
/// exists on this model; enforcement is always an external platform receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationBudget {
    pub spec: ApplicationBudgetSpec,
    pub status: ApplicationBudgetStatus,
    pub audit: Vec<BudgetAuditEntry>,
}

impl ApplicationBudget {
    /// Create a budget in the default disabled/not-applied state.
    pub fn new(spec: ApplicationBudgetSpec) -> Result<Self, BudgetValidationError> {
        validate_budget_spec(&spec)?;
        Ok(Self {
            spec,
            status: ApplicationBudgetStatus::Disabled,
            audit: Vec::new(),
        })
    }

    /// Whether an active budget's expiry is due and release should be attempted
    /// with an observed release receipt. Expiry itself only plans release.
    pub fn needs_release_at(&self, now_ms: u64) -> bool {
        let active = matches!(
            &self.status,
            ApplicationBudgetStatus::Planned | ApplicationBudgetStatus::Applied { .. }
        );
        active && matches!(self.spec.expires_at_ms, Some(expires_at) if now_ms >= expires_at)
    }

    /// Explicitly consent and move to `Planned`. Re-planning after release or
    /// failure is allowed; changing an `Applied` budget requires release first.
    pub fn plan(
        &mut self,
        confirmation: &BudgetConfirmation,
        at_ms: Option<u64>,
    ) -> Result<(), BudgetTransitionError> {
        validate_budget_spec(&self.spec)
            .map_err(|issue| BudgetTransitionError::InvalidSpec { issue })?;
        self.ensure_not_applied(BudgetLifecycleState::Planned)?;
        if !confirmation.confirmed {
            return Err(BudgetTransitionError::ConfirmationRequired);
        }
        if confirmation.budget_id != self.spec.id || confirmation.target != self.spec.target {
            return Err(BudgetTransitionError::ConfirmationMismatch);
        }
        self.status = ApplicationBudgetStatus::Planned;
        self.push_audit(at_ms);
        Ok(())
    }

    pub fn decline(
        &mut self,
        reason: BudgetReason,
        at_ms: Option<u64>,
    ) -> Result<(), BudgetTransitionError> {
        self.ensure_not_applied(BudgetLifecycleState::Declined)?;
        self.status = ApplicationBudgetStatus::Declined { reason };
        self.push_audit(at_ms);
        Ok(())
    }

    pub fn record_unsupported(
        &mut self,
        reason: BudgetReason,
    ) -> Result<(), BudgetTransitionError> {
        self.ensure_not_applied(BudgetLifecycleState::Unsupported)?;
        self.status = ApplicationBudgetStatus::Unsupported { reason };
        self.push_audit(None);
        Ok(())
    }

    pub fn record_permission_denied(
        &mut self,
        reason: BudgetReason,
    ) -> Result<(), BudgetTransitionError> {
        self.ensure_not_applied(BudgetLifecycleState::PermissionDenied)?;
        self.status = ApplicationBudgetStatus::PermissionDenied { reason };
        self.push_audit(None);
        Ok(())
    }

    /// Record an apply failure without fabricating observed limits.
    pub fn fail(
        &mut self,
        reason: BudgetReason,
        observed: Option<ApplicationBudgetLimits>,
        at_ms: Option<u64>,
    ) -> Result<(), BudgetTransitionError> {
        if !matches!(
            &self.status,
            ApplicationBudgetStatus::Planned | ApplicationBudgetStatus::Applied { .. }
        ) {
            return Err(invalid(self.status.kind(), BudgetLifecycleState::Failed));
        }
        if let Some(observed) = &observed {
            validate_observed(observed)?;
        }
        self.status = failed(reason, observed);
        self.push_audit(at_ms);
        Ok(())
    }

    /// Move from `Planned` to `Applied` only with an explicit external receipt
    /// whose observed limits cover every requested dimension and are at least
    /// as restrictive as requested. Failure leaves the state unchanged.
    pub fn mark_applied(
        &mut self,
        receipt: BudgetApplyReceipt,
    ) -> Result<(), BudgetTransitionError> {
        if !matches!(&self.status, ApplicationBudgetStatus::Planned) {
            return Err(invalid(self.status.kind(), BudgetLifecycleState::Applied));
        }
        check_receipt_binding(
            &receipt.budget_id,
            &receipt.target,
            &self.spec.id,
            &self.spec.target,
        )?;
        validate_observed(&receipt.observed)?;
        verify_observed_covers_requested(&self.spec.limits, &receipt.observed)?;
        let at_ms = receipt.observed_at_ms;
        self.status = ApplicationBudgetStatus::Applied { receipt };
        self.push_audit(at_ms);
        Ok(())
    }

    /// Attempt to release an applied (or previously failed) budget. A stale
    /// receipt id/target is rejected without changing state. A failed or
    /// unverified release transitions to `Failed`, never `Released`; a release
    /// claims restoration only when observation confirms requested dimensions
    /// are no longer present. A planned (never applied) budget is discarded
    /// with the explicit `PlannedDiscarded` reason.
    pub fn release(&mut self, receipt: BudgetReleaseReceipt) -> Result<(), BudgetTransitionError> {
        check_receipt_binding(
            &receipt.budget_id,
            &receipt.target,
            &self.spec.id,
            &self.spec.target,
        )?;
        let at_ms = receipt.observed_at_ms;
        let requested = self.spec.limits;
        let next = match &self.status {
            ApplicationBudgetStatus::Planned => match receipt.outcome {
                BudgetReleaseOutcome::Failed => failed(BudgetReason::ReleaseFailed, None),
                _ => released(BudgetReason::PlannedDiscarded, None),
            },
            ApplicationBudgetStatus::Applied { .. } | ApplicationBudgetStatus::Failed { .. } => {
                release_applied(receipt, requested)
            }
            _ => return Err(invalid(self.status.kind(), BudgetLifecycleState::Released)),
        };
        self.status = next;
        self.push_audit(at_ms);
        Ok(())
    }

    /// Run an expiry-triggered release. Expiry is only a due signal; the same
    /// observed release receipt semantics as [`Self::release`] apply.
    pub fn expire(
        &mut self,
        now_ms: u64,
        receipt: BudgetReleaseReceipt,
    ) -> Result<(), BudgetTransitionError> {
        if !self.needs_release_at(now_ms) {
            return Err(BudgetTransitionError::NotExpired);
        }
        self.release(receipt)
    }

    fn ensure_not_applied(&self, to: BudgetLifecycleState) -> Result<(), BudgetTransitionError> {
        if matches!(&self.status, ApplicationBudgetStatus::Applied { .. }) {
            return Err(invalid(self.status.kind(), to));
        }
        Ok(())
    }

    fn push_audit(&mut self, at_ms: Option<u64>) {
        if self.audit.len() >= MAX_BUDGET_AUDIT_ENTRIES {
            self.audit.remove(0);
        }
        self.audit.push(BudgetAuditEntry {
            state: self.status.kind(),
            at_ms,
        });
    }
}

fn release_applied(
    receipt: BudgetReleaseReceipt,
    requested: ApplicationBudgetLimits,
) -> ApplicationBudgetStatus {
    if receipt.outcome == BudgetReleaseOutcome::Failed {
        let observed = match receipt.observation {
            Some(BudgetReleaseObservation::RemainingLimits { limits })
                if limits.validate_present_values().is_ok() =>
            {
                Some(limits)
            }
            _ => None,
        };
        return failed(BudgetReason::ReleaseFailed, observed);
    }
    if receipt.outcome == BudgetReleaseOutcome::TargetExited {
        return match receipt.observation {
            Some(BudgetReleaseObservation::TargetGone) => {
                released(BudgetReason::ProcessExited, None)
            }
            Some(BudgetReleaseObservation::RemainingLimits { limits }) => {
                failed(BudgetReason::ReleaseUnverified, Some(limits))
            }
            None => failed(BudgetReason::ReleaseUnverified, None),
        };
    }
    match receipt.observation {
        None => failed(BudgetReason::ReleaseUnverified, None),
        Some(BudgetReleaseObservation::TargetGone) => {
            failed(BudgetReason::ReleaseObservationInconsistent, None)
        }
        Some(BudgetReleaseObservation::RemainingLimits { limits }) => {
            if limits.validate_present_values().is_err() {
                failed(BudgetReason::ReleaseObservationInvalid, None)
            } else if let Some(limit) = still_enforced_limit(&requested, &limits) {
                failed(BudgetReason::ReleaseStillEnforced { limit }, Some(limits))
            } else {
                released(BudgetReason::Restored, Some(limits))
            }
        }
    }
}

fn check_receipt_binding(
    budget_id: &ApplicationBudgetId,
    target: &ApplicationBudgetTarget,
    expected_id: &ApplicationBudgetId,
    expected_target: &ApplicationBudgetTarget,
) -> Result<(), BudgetTransitionError> {
    if budget_id != expected_id {
        return Err(BudgetTransitionError::ReceiptBudgetIdMismatch);
    }
    if target != expected_target {
        return Err(BudgetTransitionError::ReceiptTargetMismatch);
    }
    Ok(())
}

fn validate_observed(observed: &ApplicationBudgetLimits) -> Result<(), BudgetTransitionError> {
    observed
        .validate_present_values()
        .map_err(|issue| BudgetTransitionError::InvalidObservedLimits { issue })
}

fn failed(
    reason: BudgetReason,
    observed: Option<ApplicationBudgetLimits>,
) -> ApplicationBudgetStatus {
    ApplicationBudgetStatus::Failed { reason, observed }
}

fn released(
    reason: BudgetReason,
    observed: Option<ApplicationBudgetLimits>,
) -> ApplicationBudgetStatus {
    ApplicationBudgetStatus::Released { reason, observed }
}

fn verify_observed_covers_requested(
    requested: &ApplicationBudgetLimits,
    observed: &ApplicationBudgetLimits,
) -> Result<(), BudgetTransitionError> {
    if let Some(requested_quota) = requested.cpu_quota {
        let observed_quota = observed
            .cpu_quota
            .ok_or(BudgetTransitionError::UnobservedLimit {
                limit: BudgetLimitKind::CpuQuota,
            })?;
        let observed_ratio =
            u128::from(observed_quota.quota_us) * u128::from(requested_quota.period_us);
        let requested_ratio =
            u128::from(requested_quota.quota_us) * u128::from(observed_quota.period_us);
        if observed_ratio > requested_ratio {
            return Err(BudgetTransitionError::ObservedLimitNotRestrictive {
                limit: BudgetLimitKind::CpuQuota,
            });
        }
    }
    observed_at_most(
        requested.cpu_weight.map(u64::from),
        observed.cpu_weight.map(u64::from),
        BudgetLimitKind::CpuWeight,
    )?;
    observed_at_most(
        requested.memory_max_bytes,
        observed.memory_max_bytes,
        BudgetLimitKind::MemoryMax,
    )?;
    observed_at_most(
        requested.io_weight.map(u64::from),
        observed.io_weight.map(u64::from),
        BudgetLimitKind::IoWeight,
    )
}

fn observed_at_most(
    requested: Option<u64>,
    observed: Option<u64>,
    kind: BudgetLimitKind,
) -> Result<(), BudgetTransitionError> {
    let Some(requested) = requested else {
        return Ok(());
    };
    let observed = observed.ok_or(BudgetTransitionError::UnobservedLimit { limit: kind })?;
    if observed > requested {
        Err(BudgetTransitionError::ObservedLimitNotRestrictive { limit: kind })
    } else {
        Ok(())
    }
}

fn still_enforced_limit(
    requested: &ApplicationBudgetLimits,
    observed: &ApplicationBudgetLimits,
) -> Option<BudgetLimitKind> {
    if requested.cpu_quota.is_some() && observed.cpu_quota.is_some() {
        return Some(BudgetLimitKind::CpuQuota);
    }
    if requested.cpu_weight.is_some() && observed.cpu_weight.is_some() {
        return Some(BudgetLimitKind::CpuWeight);
    }
    if requested.memory_max_bytes.is_some() && observed.memory_max_bytes.is_some() {
        return Some(BudgetLimitKind::MemoryMax);
    }
    if requested.io_weight.is_some() && observed.io_weight.is_some() {
        return Some(BudgetLimitKind::IoWeight);
    }
    None
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_resource_budget_tests.rs"]
mod tests;
