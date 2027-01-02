//! Behavior tests for OPS-0915 dangerous service/startup actions: explicit
//! confirmation, permission/platform gates, backup/rollback, audit, typed
//! outcomes, and platform support matrix.

use super::*;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::services::ServiceScope;
use crate::core::startup::{
    StartupControlPolicy, StartupEntryId, StartupEntryLocator, StartupScope, StartupSource,
};
use crate::core::target::ServiceId;

use super::{
    ActionPlatformSupport, AuditField, BackupState, BackupUnavailableReason, ConfirmationLevel,
    DangerousAction, DangerousActionAudit, DangerousActionAuditLog, DangerousActionError,
    DangerousActionKind, DangerousActionPlan, DangerousActionRequest, DangerousActionSnapshot,
    DangerousAuditOutcome, DangerousConfirmation, DangerousConfirmationToken,
    DangerousExecutionOutcome, DangerousOperation, DangerousPlatform, DangerousStepFailure,
    DangerousStepOutcome, DangerousStepReceipt, IdentityField, IdentityIssue, ObservedState,
    PermissionGateOutcome, PermissionState, PriorState, PrivilegeRequirement, RecoveryPolicyIssue,
    RestoreAdvice, RollbackAvailability, RollbackConfirmation, RollbackFailure, RollbackOutcome,
    RollbackReceipt, ScheduledTaskScope, ServiceProvider, ServiceRecoveryAction,
    ServiceRestartPolicy, ServiceStartupType, StartupInvalidationMarker,
};

const REV: u64 = 7;

fn e_priv(pl: DangerousPlatform, k: DangerousActionKind) -> DangerousActionError {
    DangerousActionError::PrivilegeRequired {
        platform: pl,
        kind: k,
    }
}

fn e_perm(pl: DangerousPlatform, k: DangerousActionKind) -> DangerousActionError {
    DangerousActionError::PermissionDenied {
        platform: pl,
        kind: k,
    }
}

fn e_unsup(pl: DangerousPlatform, k: DangerousActionKind) -> DangerousActionError {
    DangerousActionError::PlatformUnsupported {
        platform: pl,
        kind: k,
    }
}

fn stale(cur: u64, shown: u64) -> DangerousActionError {
    DangerousActionError::SnapshotRevisionMismatch {
        snapshot: cur,
        confirmed: shown,
    }
}

fn bad_svc(f: IdentityField, i: IdentityIssue) -> DangerousActionError {
    DangerousActionError::InvalidServiceIdentity { field: f, issue: i }
}

fn bad_item(f: IdentityField, i: IdentityIssue) -> DangerousActionError {
    DangerousActionError::InvalidStartupItemIdentity { field: f, issue: i }
}

fn bad_task(f: IdentityField, i: IdentityIssue) -> DangerousActionError {
    DangerousActionError::InvalidScheduledTaskIdentity { field: f, issue: i }
}

fn src(state: DiagnosticEvidenceState) -> DangerousActionError {
    DangerousActionError::SourceUnavailable { state }
}

fn br(r: BackupUnavailableReason) -> DangerousActionError {
    DangerousActionError::BackupRequired { reason: r }
}

fn bad_audit(field: AuditField) -> DangerousActionError {
    DangerousActionError::InvalidAuditField { field }
}

fn bad_policy(i: RecoveryPolicyIssue) -> DangerousActionError {
    DangerousActionError::InvalidRecoveryPolicy { issue: i }
}

fn item_present(t: StartupItemTarget, inv: Option<StartupInvalidationMarker>) -> ObservedState {
    ObservedState::StartupItemPresent {
        target: t,
        enabled: false,
        invalidation: inv,
    }
}

fn rb_receipt(
    observed: Option<PriorState>,
    failure: Option<DangerousStepFailure>,
) -> RollbackReceipt {
    RollbackReceipt {
        observed_state: observed,
        failure,
    }
}

fn aud() -> DangerousActionAudit {
    DangerousActionAudit {
        request_id: "req-0915".into(),
        requested_by: "operator".into(),
        requested_at_ms: 1_000,
        reason: Some("fixture".into()),
    }
}

fn req(
    a: &DangerousAction,
    p: PermissionState,
    c: Option<DangerousConfirmation>,
) -> DangerousActionRequest {
    DangerousActionRequest {
        action: a.clone(),
        permission: p,
        confirmation: c,
        audit: aud(),
    }
}

fn fail(
    s: &DangerousActionSnapshot,
    a: &DangerousAction,
    p: PermissionState,
    c: Option<DangerousConfirmation>,
) -> DangerousActionError {
    s.plan_action(&req(a, p, c)).expect_err("must fail closed")
}

fn okp(
    s: &DangerousActionSnapshot,
    a: &DangerousAction,
    p: PermissionState,
    c: DangerousConfirmation,
) -> DangerousActionPlan {
    s.plan_action(&req(a, p, Some(c))).expect("confirmed plan")
}

fn c1(a: &DangerousAction) -> DangerousConfirmation {
    DangerousConfirmation::confirmed_first_step(a, REV)
}

fn c2(a: &DangerousAction) -> DangerousConfirmation {
    c1(a).with_second_step(a, REV)
}

fn svc(sp: ServiceProvider, sc: ServiceScope, id: &str, name: &str) -> ServiceTarget {
    ServiceTarget {
        provider: sp,
        scope: sc,
        id: ServiceId::new(id),
        name: name.into(),
    }
}

fn user_svc() -> ServiceTarget {
    svc(
        ServiceProvider::Systemd,
        ServiceScope::User,
        "sysd-u-nginx",
        "nginx.service",
    )
}

fn win_svc() -> ServiceTarget {
    svc(
        ServiceProvider::WindowsScm,
        ServiceScope::System,
        "scm:Spooler",
        "Spooler",
    )
}

fn startup() -> StartupItemTarget {
    StartupItemTarget {
        id: StartupEntryId::new("startup:xdg:sync.desktop"),
        path: StartupEntryLocator::new("/opt/fixture/sync.desktop"),
        user: "operator".into(),
        source: StartupSource::DesktopEntry,
        scope: StartupScope::User,
    }
}

fn startup_desc() -> StartupItemDescriptor {
    StartupItemDescriptor {
        target: startup(),
        enabled: true,
        invalidation: None,
        control_policy: StartupControlPolicy::Direct,
    }
}

fn task() -> ScheduledTaskTarget {
    ScheduledTaskTarget {
        task_id: "{9F1C0000-0000-0000-0000-000000000915}".into(),
        path: "\\TaskForest\\NightlyBackup".into(),
        scope: ScheduledTaskScope::User,
    }
}

fn task_desc() -> ScheduledTaskDescriptor {
    ScheduledTaskDescriptor {
        target: task(),
        enabled: true,
    }
}

fn policy(rp: ServiceRestartPolicy) -> ServiceRecoveryPolicy {
    ServiceRecoveryPolicy::new(
        rp,
        vec![
            ServiceRecoveryAction::RestartService,
            ServiceRecoveryAction::NoAction,
        ],
        300,
    )
}

fn svc_row(t: ServiceTarget, display: &str) -> ServiceInventoryRow {
    ServiceInventoryRow {
        identity: Some(t),
        is_group: false,
        display_name: display.into(),
        state: DiagnosticEvidenceState::Observed,
        startup_type: Some(ServiceStartupType::Auto),
        recovery_policy: Some(policy(ServiceRestartPolicy::OnFailure)),
    }
}

fn svc_snap() -> DangerousActionSnapshot {
    let mut s = DangerousActionSnapshot::new(DangerousPlatform::Linux, REV);
    s.services.push(svc_row(user_svc(), "Nginx Web Server"));
    s
}

fn win_snap() -> DangerousActionSnapshot {
    let mut s = DangerousActionSnapshot::new(DangerousPlatform::Windows, REV);
    s.services.push(svc_row(win_svc(), "Print Spooler"));
    s
}

fn startup_snap() -> DangerousActionSnapshot {
    let mut s = DangerousActionSnapshot::new(DangerousPlatform::Linux, REV);
    s.startup_items.push(StartupItemInventoryRow {
        identity: Some(startup()),
        is_group: false,
        display_name: "Sync Notes".into(),
        state: DiagnosticEvidenceState::Observed,
        descriptor: Some(startup_desc()),
    });
    s
}

fn task_snap() -> DangerousActionSnapshot {
    let mut s = DangerousActionSnapshot::new(DangerousPlatform::Windows, REV);
    s.scheduled_tasks.push(ScheduledTaskInventoryRow {
        identity: Some(task()),
        is_group: false,
        display_name: "Nightly Backup".into(),
        state: DiagnosticEvidenceState::Observed,
        descriptor: Some(task_desc()),
    });
    s
}

fn restart(t: ServiceTarget) -> DangerousAction {
    DangerousAction::ServiceRestart { target: t }
}

fn ok0(i: u32) -> DangerousStepReceipt {
    DangerousStepReceipt {
        step_index: i,
        outcome: DangerousStepOutcome::Succeeded { observed: None },
    }
}

fn receipts(observed: Option<ObservedState>) -> Vec<DangerousStepReceipt> {
    let last = DangerousStepReceipt {
        step_index: 2,
        outcome: DangerousStepOutcome::Succeeded { observed },
    };
    vec![ok0(0), ok0(1), last]
}

fn partial(failure: DangerousStepFailure) -> DangerousExecutionOutcome {
    DangerousExecutionOutcome::PartiallyApplied {
        completed_steps: 2,
        failed_step: 2,
        failure,
    }
}

fn rt<ServiceStartupType>(v: &ServiceStartupType) -> ServiceStartupType
where
    ServiceStartupType: serde::Serialize + serde::de::DeserializeOwned,
{
    let json = serde_json::to_string(v).expect("serialize");
    serde_json::from_str(&json).expect("deserialize")
}

fn pick(s: &DangerousActionSnapshot, name: &str) -> Result<ServiceTarget, DangerousActionError> {
    s.select_service_by_display_name(name)
}

#[path = "core_core_dangerous_actions_extra_tests.rs"]
mod core_core_dangerous_actions_extra_tests;
