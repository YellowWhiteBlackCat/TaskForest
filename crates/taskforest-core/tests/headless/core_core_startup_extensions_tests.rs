//! test-intent: behavior
//!
//! PLAT-0905 extended startup inventory, invalidation evidence, platform
//! support matrix, and reversible enable/disable/delete plan behavior tests.

use super::*;
use crate::core::dangerous_actions::{
    ActionPlatformSupport, ConfirmationLevel, DangerousActionAudit, PermissionState,
    PrivilegeRequirement,
};
use crate::core::failure::FailureKind;
use crate::core::startup::StartupScope;
use crate::core::startup_extensions::StartupExtensionAvailability::{
    Available, ExternalBlocked, MissingObservation, PermissionDenied, Unsupported,
};

fn identity(
    kind: StartupExtensionKind,
    scope: StartupScope,
    id: &str,
    locator: &str,
) -> StartupExtensionIdentity {
    StartupExtensionIdentity::new(kind, id, scope, locator)
}

fn action(
    kind: StartupExtensionActionKind,
    identity: StartupExtensionIdentity,
) -> StartupExtensionAction {
    StartupExtensionAction { kind, identity }
}

fn audit() -> DangerousActionAudit {
    DangerousActionAudit {
        request_id: "req-0905".into(),
        requested_by: "operator".into(),
        requested_at_ms: 1_000,
        reason: Some("fixture".into()),
    }
}

fn request(
    action: StartupExtensionAction,
    platform: StartupExtensionPlatform,
    snapshot_revision: u64,
) -> StartupExtensionActionRequest {
    StartupExtensionActionRequest {
        action,
        platform,
        snapshot_revision,
        permission: PermissionState::NotGranted,
        confirmation: None,
        backup_reference: None,
        audit: audit(),
    }
}

#[test]
fn source_kinds_and_exact_identity_fields_are_distinct() {
    let kinds = [
        StartupExtensionKind::CronJob,
        StartupExtensionKind::SystemdTimer,
        StartupExtensionKind::LaunchdAgent,
        StartupExtensionKind::LaunchdDaemon,
        StartupExtensionKind::WindowsScheduledTask,
        StartupExtensionKind::XdgAutostart,
        StartupExtensionKind::Unknown,
    ];
    for (index, left) in kinds.iter().enumerate() {
        for (other_index, right) in kinds.iter().enumerate() {
            if index != other_index {
                assert_ne!(left, right);
                assert_ne!(left.stable_token(), right.stable_token());
            }
        }
    }

    let base = identity(
        StartupExtensionKind::SystemdTimer,
        StartupScope::User,
        "timer:backup",
        "backup.timer",
    );
    let variants = [
        identity(
            StartupExtensionKind::CronJob,
            StartupScope::User,
            "timer:backup",
            "backup.timer",
        ),
        identity(
            StartupExtensionKind::SystemdTimer,
            StartupScope::System,
            "timer:backup",
            "backup.timer",
        ),
        identity(
            StartupExtensionKind::SystemdTimer,
            StartupScope::User,
            "timer:other",
            "backup.timer",
        ),
        identity(
            StartupExtensionKind::SystemdTimer,
            StartupScope::User,
            "timer:backup",
            "other.timer",
        ),
    ];
    for variant in variants {
        assert_ne!(base, variant);
        assert_ne!(base.stable_key(), variant.stable_key());
    }
}

#[test]
fn invalidation_marker_is_distinct_from_disabled_state() {
    let base = identity(
        StartupExtensionKind::XdgAutostart,
        StartupScope::User,
        "xdg:demo",
        "/home/<user>/.config/autostart/demo.desktop",
    );
    let disabled = StartupExtensionRow::new(
        base.clone(),
        "Demo",
        StartupSchedule::LoginAutostart,
        StartupEnabledState::Disabled,
    );
    assert!(disabled.is_disabled());
    assert!(!disabled.is_enabled());
    assert!(!disabled.is_invalidated());

    let invalid_enabled = StartupExtensionRow::new(
        base.clone(),
        "Demo",
        StartupSchedule::LoginAutostart,
        StartupEnabledState::Enabled,
    )
    .with_invalidation(StartupInvalidation::executable_missing("/opt/missing/demo"));
    assert!(invalid_enabled.is_enabled());
    assert!(invalid_enabled.is_invalidated());
    assert_eq!(invalid_enabled.enabled, StartupEnabledState::Enabled);
    let marker = invalid_enabled
        .invalidation
        .as_ref()
        .expect("invalidation marker");
    assert_eq!(marker.reason, StartupInvalidationReason::ExecutableMissing);
    assert_eq!(marker.missing_target, "/opt/missing/demo");
    assert_ne!(
        marker.reason.stable_token(),
        StartupEnabledState::Disabled.stable_token()
    );

    let disabled_invalid = StartupExtensionRow::new(
        base,
        "Demo",
        StartupSchedule::LoginAutostart,
        StartupEnabledState::Disabled,
    )
    .with_invalidation(StartupInvalidation::target_path_missing(
        "/opt/missing/demo",
    ));
    assert!(disabled_invalid.is_disabled());
    assert!(disabled_invalid.is_invalidated());
    assert_eq!(
        disabled_invalid
            .invalidation
            .as_ref()
            .expect("invalidation marker")
            .reason,
        StartupInvalidationReason::TargetPathMissing
    );
    assert_eq!(StartupEnabledState::Unknown.stable_token(), "unknown");
}

#[test]
fn enable_plan_requires_confirmation_and_exact_identity() {
    let target = identity(
        StartupExtensionKind::XdgAutostart,
        StartupScope::User,
        "xdg:demo",
        "/home/<user>/.config/autostart/demo.desktop",
    );
    let enable = action(StartupExtensionActionKind::Enable, target);
    let platform = StartupExtensionPlatform::Linux;
    let revision = 7;

    let missing = request(enable.clone(), platform, revision);
    assert_eq!(
        plan_startup_extension_action(&missing).unwrap_err(),
        StartupExtensionPlanError::ConfirmationRequired
    );

    let mut default_confirmation = request(enable.clone(), platform, revision);
    default_confirmation.confirmation = Some(StartupExtensionConfirmation::default());
    assert_eq!(
        plan_startup_extension_action(&default_confirmation).unwrap_err(),
        StartupExtensionPlanError::ConfirmationRequired
    );

    let mut confirmed = request(enable.clone(), platform, revision);
    confirmed.confirmation = Some(StartupExtensionConfirmation::confirmed_first_step(
        &enable, revision,
    ));
    let plan = plan_startup_extension_action(&confirmed).expect("confirmed enable plan");
    assert_eq!(plan.action, enable);
    assert_eq!(plan.platform, platform);
    assert_eq!(plan.snapshot_revision, revision);
    assert_eq!(plan.confirmation_level, ConfirmationLevel::Single);
    assert_eq!(
        plan.privilege_requirement,
        PrivilegeRequirement::Unprivileged
    );
    assert_eq!(plan.backup_reference, None);
    assert_eq!(
        plan.rollback,
        StartupExtensionRollback::InverseAction {
            inverse: StartupExtensionActionKind::Disable,
            requires_confirmation: true,
        }
    );
    assert_eq!(
        plan.execution,
        StartupExtensionExecutionState::PlannedNotExecuted
    );
    assert!(!plan.is_executed());
    assert_eq!(plan.audit, audit());
    assert!(plan.confirmation.confirmed);
    assert_eq!(
        plan.confirmation.token,
        StartupExtensionConfirmationToken::for_action(&enable, revision)
    );
    assert!(
        StartupExtensionConfirmationToken::for_rollback(&enable, revision)
            .as_str()
            .starts_with("startup-ext-rollback-confirm:")
    );

    let other = action(
        StartupExtensionActionKind::Enable,
        identity(
            StartupExtensionKind::XdgAutostart,
            StartupScope::User,
            "xdg:other",
            "/home/<user>/.config/autostart/other.desktop",
        ),
    );
    let mut wrong_identity = request(enable.clone(), platform, revision);
    wrong_identity.confirmation = Some(StartupExtensionConfirmation::confirmed_first_step(
        &other, revision,
    ));
    assert_eq!(
        plan_startup_extension_action(&wrong_identity).unwrap_err(),
        StartupExtensionPlanError::ConfirmationTokenMismatch
    );

    let mut stale = request(enable.clone(), platform, revision + 1);
    stale.confirmation = Some(StartupExtensionConfirmation::confirmed_first_step(
        &enable, revision,
    ));
    assert_eq!(
        plan_startup_extension_action(&stale).unwrap_err(),
        StartupExtensionPlanError::SnapshotRevisionMismatch {
            snapshot: revision + 1,
            confirmed: revision,
        }
    );
}

#[test]
fn disable_plan_is_reversible_and_system_scope_requires_granted_permission() {
    let target = identity(
        StartupExtensionKind::SystemdTimer,
        StartupScope::System,
        "timer:backup",
        "backup.timer",
    );
    let disable = action(StartupExtensionActionKind::Disable, target);
    let platform = StartupExtensionPlatform::Linux;
    let revision = 3;

    let mut request_missing_privilege = request(disable.clone(), platform, revision);
    request_missing_privilege.confirmation = Some(
        StartupExtensionConfirmation::confirmed_first_step(&disable, revision),
    );
    assert_eq!(
        plan_startup_extension_action(&request_missing_privilege).unwrap_err(),
        StartupExtensionPlanError::PrivilegeRequired {
            platform,
            kind: StartupExtensionKind::SystemdTimer,
            action: StartupExtensionActionKind::Disable,
        }
    );

    let mut denied = request_missing_privilege.clone();
    denied.permission = PermissionState::Denied;
    assert_eq!(
        plan_startup_extension_action(&denied).unwrap_err(),
        StartupExtensionPlanError::PermissionDenied {
            platform,
            kind: StartupExtensionKind::SystemdTimer,
            action: StartupExtensionActionKind::Disable,
        }
    );

    let mut granted = request_missing_privilege;
    granted.permission = PermissionState::Granted;
    let plan = plan_startup_extension_action(&granted).expect("elevated disable plan");
    assert_eq!(plan.privilege_requirement, PrivilegeRequirement::Elevated);
    assert_eq!(
        plan.rollback,
        StartupExtensionRollback::InverseAction {
            inverse: StartupExtensionActionKind::Enable,
            requires_confirmation: true,
        }
    );
    assert_eq!(plan.confirmation_level, ConfirmationLevel::Single);
    assert!(!plan.is_executed());
}

#[test]
fn delete_requires_double_confirmation_backup_reference_and_never_claims_executed() {
    let target = identity(
        StartupExtensionKind::WindowsScheduledTask,
        StartupScope::User,
        "task:report",
        "\\TaskScheduler\\Report",
    );
    let delete = action(StartupExtensionActionKind::Delete, target);
    let platform = StartupExtensionPlatform::Windows;
    let revision = 11;
    let backup = StartupExtensionBackupReference {
        reference: "bk-report-0905".into(),
        prior_enabled: StartupEnabledState::Enabled,
    };

    let mut request_first_only = request(delete.clone(), platform, revision);
    request_first_only.confirmation = Some(StartupExtensionConfirmation::confirmed_first_step(
        &delete, revision,
    ));
    request_first_only.backup_reference = Some(backup.clone());
    assert_eq!(
        plan_startup_extension_action(&request_first_only).unwrap_err(),
        StartupExtensionPlanError::SecondConfirmationRequired
    );

    let mut double_confirmed = request(delete.clone(), platform, revision);
    double_confirmed.confirmation = Some(
        StartupExtensionConfirmation::confirmed_first_step(&delete, revision)
            .with_second_step(&delete, revision),
    );
    assert_eq!(
        plan_startup_extension_action(&double_confirmed).unwrap_err(),
        StartupExtensionPlanError::BackupReferenceRequired
    );

    let mut invalid_backup = double_confirmed.clone();
    invalid_backup.backup_reference = Some(StartupExtensionBackupReference {
        reference: " padded ".into(),
        prior_enabled: StartupEnabledState::Enabled,
    });
    assert_eq!(
        plan_startup_extension_action(&invalid_backup).unwrap_err(),
        StartupExtensionPlanError::InvalidBackupReference
    );

    let other = action(
        StartupExtensionActionKind::Delete,
        identity(
            StartupExtensionKind::WindowsScheduledTask,
            StartupScope::User,
            "task:other",
            "\\TaskScheduler\\Other",
        ),
    );
    let mut wrong_second = double_confirmed.clone();
    wrong_second.backup_reference = Some(backup.clone());
    wrong_second.confirmation = Some(
        StartupExtensionConfirmation::confirmed_first_step(&delete, revision)
            .with_second_step(&other, revision),
    );
    assert_eq!(
        plan_startup_extension_action(&wrong_second).unwrap_err(),
        StartupExtensionPlanError::SecondConfirmationTokenMismatch
    );

    double_confirmed.backup_reference = Some(backup.clone());
    let plan = plan_startup_extension_action(&double_confirmed).expect("confirmed delete plan");
    assert_eq!(plan.confirmation_level, ConfirmationLevel::Double);
    assert!(plan.confirmation.second_confirmed);
    assert_eq!(plan.backup_reference, Some(backup.clone()));
    assert_eq!(
        plan.rollback,
        StartupExtensionRollback::RestoreFromBackup {
            reference: backup.reference.clone(),
            prior_enabled: StartupEnabledState::Enabled,
            requires_confirmation: true,
        }
    );
    assert_eq!(
        plan.execution,
        StartupExtensionExecutionState::PlannedNotExecuted
    );
    assert!(!plan.is_executed());
    assert!(!plan.execution.is_executed());
}

#[test]
fn platform_support_matrix_is_typed_for_linux_windows_and_macos() {
    let cases = [
        (
            StartupExtensionPlatform::Linux,
            StartupExtensionKind::CronJob,
            Available,
            ActionPlatformSupport::Supported,
        ),
        (
            StartupExtensionPlatform::Linux,
            StartupExtensionKind::SystemdTimer,
            Available,
            ActionPlatformSupport::Supported,
        ),
        (
            StartupExtensionPlatform::Linux,
            StartupExtensionKind::XdgAutostart,
            Available,
            ActionPlatformSupport::Supported,
        ),
        (
            StartupExtensionPlatform::Linux,
            StartupExtensionKind::LaunchdAgent,
            Unsupported,
            ActionPlatformSupport::Unsupported,
        ),
        (
            StartupExtensionPlatform::Linux,
            StartupExtensionKind::WindowsScheduledTask,
            Unsupported,
            ActionPlatformSupport::Unsupported,
        ),
        (
            StartupExtensionPlatform::Linux,
            StartupExtensionKind::Unknown,
            Unsupported,
            ActionPlatformSupport::Unsupported,
        ),
        (
            StartupExtensionPlatform::Windows,
            StartupExtensionKind::WindowsScheduledTask,
            Available,
            ActionPlatformSupport::Supported,
        ),
        (
            StartupExtensionPlatform::Windows,
            StartupExtensionKind::CronJob,
            Unsupported,
            ActionPlatformSupport::Unsupported,
        ),
        (
            StartupExtensionPlatform::Windows,
            StartupExtensionKind::LaunchdDaemon,
            Unsupported,
            ActionPlatformSupport::Unsupported,
        ),
        (
            StartupExtensionPlatform::MacOs,
            StartupExtensionKind::LaunchdAgent,
            Available,
            ActionPlatformSupport::Supported,
        ),
        (
            StartupExtensionPlatform::MacOs,
            StartupExtensionKind::LaunchdDaemon,
            Available,
            ActionPlatformSupport::Supported,
        ),
        (
            StartupExtensionPlatform::MacOs,
            StartupExtensionKind::CronJob,
            Unsupported,
            ActionPlatformSupport::Unsupported,
        ),
        (
            StartupExtensionPlatform::MacOs,
            StartupExtensionKind::XdgAutostart,
            Unsupported,
            ActionPlatformSupport::Unsupported,
        ),
    ];
    for (platform, kind, availability, support) in cases {
        assert_eq!(startup_extension_platform_support(platform, kind), support);
        assert_eq!(
            startup_extension_platform_availability(platform, kind),
            availability
        );
    }

    assert_eq!(
        startup_extension_action_platform_support(
            StartupExtensionPlatform::Linux,
            StartupExtensionKind::XdgAutostart,
            StartupExtensionActionKind::Delete,
        ),
        ActionPlatformSupport::Supported
    );
    assert_eq!(
        startup_extension_action_platform_support(
            StartupExtensionPlatform::Linux,
            StartupExtensionKind::SystemdTimer,
            StartupExtensionActionKind::Delete,
        ),
        ActionPlatformSupport::Unsupported
    );
    assert_eq!(
        startup_extension_action_platform_support(
            StartupExtensionPlatform::Windows,
            StartupExtensionKind::WindowsScheduledTask,
            StartupExtensionActionKind::Delete,
        ),
        ActionPlatformSupport::Supported
    );
    assert_eq!(
        startup_extension_action_platform_support(
            StartupExtensionPlatform::MacOs,
            StartupExtensionKind::LaunchdAgent,
            StartupExtensionActionKind::Enable,
        ),
        ActionPlatformSupport::Supported
    );
    assert_eq!(
        startup_extension_action_platform_support(
            StartupExtensionPlatform::MacOs,
            StartupExtensionKind::CronJob,
            StartupExtensionActionKind::Enable,
        ),
        ActionPlatformSupport::Unsupported
    );
}

#[test]
fn unsupported_platform_plan_fails_typed() {
    let enable = action(
        StartupExtensionActionKind::Enable,
        identity(
            StartupExtensionKind::XdgAutostart,
            StartupScope::User,
            "xdg:demo",
            "/home/<user>/.config/autostart/demo.desktop",
        ),
    );
    let mut mac_request = request(enable.clone(), StartupExtensionPlatform::MacOs, 1);
    mac_request.confirmation = Some(StartupExtensionConfirmation::confirmed_first_step(
        &enable, 1,
    ));
    assert_eq!(
        plan_startup_extension_action(&mac_request).unwrap_err(),
        StartupExtensionPlanError::PlatformUnsupported {
            platform: StartupExtensionPlatform::MacOs,
            kind: StartupExtensionKind::XdgAutostart,
            action: StartupExtensionActionKind::Enable,
        }
    );

    let timer_delete = action(
        StartupExtensionActionKind::Delete,
        identity(
            StartupExtensionKind::SystemdTimer,
            StartupScope::User,
            "timer:backup",
            "backup.timer",
        ),
    );
    let mut timer_request = request(timer_delete.clone(), StartupExtensionPlatform::Linux, 2);
    timer_request.confirmation = Some(
        StartupExtensionConfirmation::confirmed_first_step(&timer_delete, 2)
            .with_second_step(&timer_delete, 2),
    );
    timer_request.backup_reference = Some(StartupExtensionBackupReference {
        reference: "bk-timer".into(),
        prior_enabled: StartupEnabledState::Enabled,
    });
    assert_eq!(
        plan_startup_extension_action(&timer_request).unwrap_err(),
        StartupExtensionPlanError::PlatformUnsupported {
            platform: StartupExtensionPlatform::Linux,
            kind: StartupExtensionKind::SystemdTimer,
            action: StartupExtensionActionKind::Delete,
        }
    );
}

#[test]
fn availability_maps_failure_kinds_and_keeps_states_distinct() {
    assert_eq!(
        StartupExtensionAvailability::from_failure_kind(FailureKind::PermissionDenied),
        PermissionDenied
    );
    assert_eq!(
        StartupExtensionAvailability::from_failure_kind(FailureKind::RequiresEscalation),
        PermissionDenied
    );
    assert_eq!(
        StartupExtensionAvailability::from_failure_kind(FailureKind::Unsupported),
        Unsupported
    );
    assert_eq!(
        StartupExtensionAvailability::from_failure_kind(FailureKind::IdentityChanged),
        MissingObservation
    );
    for failure in [
        FailureKind::MissingDependency,
        FailureKind::TimedOut,
        FailureKind::TemporarilyUnavailable,
        FailureKind::ProviderFault,
        FailureKind::Rejected,
    ] {
        assert_eq!(
            StartupExtensionAvailability::from_failure_kind(failure),
            ExternalBlocked
        );
    }
    assert!(Available.is_available());
    for availability in [
        MissingObservation,
        PermissionDenied,
        Unsupported,
        ExternalBlocked,
    ] {
        assert!(!availability.is_available());
        assert!(!availability.stable_code().is_empty());
    }
}

#[test]
fn source_outcomes_distinguish_empty_partial_malformed_and_unavailable() {
    let empty = StartupExtensionSourceSnapshot::observed(StartupExtensionKind::CronJob, Vec::new());
    assert_eq!(empty.outcome, StartupExtensionSourceOutcome::ObservedEmpty);
    assert_eq!(empty.availability, Available);
    assert!(empty.is_empty_observed());
    assert!(empty.is_available());
    assert!(!empty.has_rows());

    let row = StartupExtensionRow::new(
        identity(
            StartupExtensionKind::CronJob,
            StartupScope::User,
            "cron:backup",
            "crontab:user:alice",
        ),
        "backup",
        StartupSchedule::cron("0 3 * * *"),
        StartupEnabledState::Enabled,
    );
    let observed =
        StartupExtensionSourceSnapshot::observed(StartupExtensionKind::CronJob, vec![row.clone()]);
    assert_eq!(observed.outcome, StartupExtensionSourceOutcome::Observed);
    assert!(observed.has_rows());

    let partial = StartupExtensionSourceSnapshot::from_parse(
        StartupExtensionKind::CronJob,
        vec![row],
        2,
        false,
    );
    assert_eq!(partial.outcome, StartupExtensionSourceOutcome::Partial);
    assert_eq!(partial.malformed_lines, 2);
    assert_eq!(partial.rows.len(), 1);

    let malformed = StartupExtensionSourceSnapshot::malformed(StartupExtensionKind::CronJob, 3);
    assert_eq!(malformed.outcome, StartupExtensionSourceOutcome::Malformed);
    assert_eq!(malformed.availability, Available);
    assert_eq!(malformed.malformed_lines, 3);
    assert!(malformed.rows.is_empty());
    assert_ne!(malformed.outcome, empty.outcome);

    for availability in [
        MissingObservation,
        PermissionDenied,
        Unsupported,
        ExternalBlocked,
    ] {
        let unavailable = StartupExtensionSourceSnapshot::unavailable(
            StartupExtensionKind::CronJob,
            availability,
        );
        assert_eq!(
            unavailable.outcome,
            StartupExtensionSourceOutcome::Unavailable
        );
        assert_eq!(unavailable.availability, availability);
        assert!(!unavailable.is_available());
        assert!(!unavailable.is_empty_observed());
        assert!(unavailable.rows.is_empty());
        assert_ne!(unavailable.outcome, empty.outcome);
        assert_ne!(
            unavailable.outcome.stable_code(),
            empty.outcome.stable_code()
        );
    }
}

#[test]
fn inventory_sorts_bounds_rows_and_preserves_availability() {
    let mut rows = Vec::new();
    for index in 0..(MAX_STARTUP_EXTENSION_ROWS + 5) {
        let kind = if index % 2 == 0 {
            StartupExtensionKind::CronJob
        } else {
            StartupExtensionKind::SystemdTimer
        };
        let id = format!("item-{index:03}");
        rows.push(StartupExtensionRow::new(
            identity(kind, StartupScope::User, &id, &format!("/opt/{id}")),
            &id,
            StartupSchedule::Unknown,
            StartupEnabledState::Enabled,
        ));
    }
    let source =
        StartupExtensionSourceSnapshot::observed(StartupExtensionKind::CronJob, rows.clone());
    assert_eq!(source.rows.len(), MAX_STARTUP_EXTENSION_ROWS);
    assert!(source.truncated);
    assert_eq!(source.outcome, StartupExtensionSourceOutcome::Partial);
    for pair in source.rows.windows(2) {
        let left = (
            pair[0].identity.kind.stable_token(),
            startup_scope_token(pair[0].identity.scope),
            pair[0].identity.id.as_str(),
            pair[0].identity.locator.as_str(),
        );
        let right = (
            pair[1].identity.kind.stable_token(),
            startup_scope_token(pair[1].identity.scope),
            pair[1].identity.id.as_str(),
            pair[1].identity.locator.as_str(),
        );
        assert!(left <= right, "rows must be deterministically sorted");
    }

    let mut reversed = rows;
    reversed.reverse();
    let reverse_source =
        StartupExtensionSourceSnapshot::observed(StartupExtensionKind::CronJob, reversed);
    assert_eq!(reverse_source.rows, source.rows);
    assert_eq!(reverse_source.truncated, source.truncated);

    let one_row = StartupExtensionSourceSnapshot::observed(
        StartupExtensionKind::CronJob,
        vec![StartupExtensionRow::new(
            identity(
                StartupExtensionKind::CronJob,
                StartupScope::User,
                "cron:backup",
                "crontab:user:alice",
            ),
            "backup",
            StartupSchedule::cron("0 3 * * *"),
            StartupEnabledState::Enabled,
        )],
    );
    let combined = StartupExtensionInventory::from_sources(
        StartupExtensionPlatform::Linux,
        vec![
            one_row,
            StartupExtensionSourceSnapshot::unavailable(
                StartupExtensionKind::SystemdTimer,
                PermissionDenied,
            ),
        ],
    );
    assert_eq!(combined.platform, StartupExtensionPlatform::Linux);
    assert_eq!(combined.availability, Available);
    assert_eq!(combined.rows.len(), 1);

    let all_unavailable = StartupExtensionInventory::from_sources(
        StartupExtensionPlatform::Linux,
        vec![StartupExtensionSourceSnapshot::unavailable(
            StartupExtensionKind::CronJob,
            Unsupported,
        )],
    );
    assert_eq!(all_unavailable.availability, Unsupported);
    assert!(all_unavailable.rows.is_empty());

    let no_sources =
        StartupExtensionInventory::from_sources(StartupExtensionPlatform::Linux, Vec::new());
    assert_eq!(no_sources.availability, MissingObservation);
    assert!(no_sources.rows.is_empty());
}

#[test]
fn malformed_identity_and_audit_fail_closed() {
    let platform = StartupExtensionPlatform::Linux;
    let valid_target = || {
        identity(
            StartupExtensionKind::XdgAutostart,
            StartupScope::User,
            "xdg:demo",
            "/home/<user>/.config/autostart/demo.desktop",
        )
    };
    let cases = [
        (
            identity(
                StartupExtensionKind::XdgAutostart,
                StartupScope::User,
                "",
                "/home/<user>/.config/autostart/demo.desktop",
            ),
            StartupExtensionIdentityField::Id,
            StartupExtensionIdentityIssue::Empty,
        ),
        (
            identity(
                StartupExtensionKind::XdgAutostart,
                StartupScope::User,
                " xdg:demo ",
                "/home/<user>/.config/autostart/demo.desktop",
            ),
            StartupExtensionIdentityField::Id,
            StartupExtensionIdentityIssue::WhitespacePadding,
        ),
        (
            identity(
                StartupExtensionKind::XdgAutostart,
                StartupScope::User,
                "xdg\ndemo",
                "/home/<user>/.config/autostart/demo.desktop",
            ),
            StartupExtensionIdentityField::Id,
            StartupExtensionIdentityIssue::ControlCharacter,
        ),
        (
            identity(
                StartupExtensionKind::XdgAutostart,
                StartupScope::User,
                "xdg:demo",
                "/opt/*/demo",
            ),
            StartupExtensionIdentityField::Locator,
            StartupExtensionIdentityIssue::Wildcard,
        ),
        (
            identity(
                StartupExtensionKind::XdgAutostart,
                StartupScope::User,
                &"x".repeat(MAX_STARTUP_EXTENSION_ID_CHARS + 1),
                "/home/<user>/.config/autostart/demo.desktop",
            ),
            StartupExtensionIdentityField::Id,
            StartupExtensionIdentityIssue::TooLong,
        ),
        (
            identity(
                StartupExtensionKind::Unknown,
                StartupScope::User,
                "xdg:demo",
                "/home/<user>/.config/autostart/demo.desktop",
            ),
            StartupExtensionIdentityField::Source,
            StartupExtensionIdentityIssue::Unknown,
        ),
        (
            identity(
                StartupExtensionKind::XdgAutostart,
                StartupScope::Unknown,
                "xdg:demo",
                "/home/<user>/.config/autostart/demo.desktop",
            ),
            StartupExtensionIdentityField::Scope,
            StartupExtensionIdentityIssue::Unknown,
        ),
    ];
    for (target, field, issue) in cases {
        let enable = action(StartupExtensionActionKind::Enable, target);
        let request = request(enable, platform, 1);
        assert_eq!(
            plan_startup_extension_action(&request).unwrap_err(),
            StartupExtensionPlanError::InvalidIdentity { field, issue }
        );
    }

    let enable = action(StartupExtensionActionKind::Enable, valid_target());
    let mut request = request(enable.clone(), platform, 1);
    request.confirmation = Some(StartupExtensionConfirmation::confirmed_first_step(
        &enable, 1,
    ));
    request.audit.request_id = " bad ".into();
    assert_eq!(
        plan_startup_extension_action(&request).unwrap_err(),
        StartupExtensionPlanError::InvalidAudit
    );
    request.audit = audit();
    assert!(plan_startup_extension_action(&request).is_ok());
}

#[test]
fn schedule_owner_and_invalidation_text_are_bounded() {
    let long = "x".repeat(MAX_STARTUP_EXTENSION_SCHEDULE_CHARS + 80);
    let schedule = StartupSchedule::cron(&long);
    let StartupSchedule::Cron { expression } = schedule else {
        panic!("expected cron schedule");
    };
    assert_eq!(
        expression.chars().count(),
        MAX_STARTUP_EXTENSION_SCHEDULE_CHARS
    );

    let timer = StartupSchedule::systemd_timer(Some(&long), Some("   "));
    let StartupSchedule::SystemdTimer {
        next_elapse,
        activates_unit,
    } = timer
    else {
        panic!("expected systemd timer schedule");
    };
    assert_eq!(
        next_elapse
            .as_deref()
            .map(|text| text.chars().count())
            .unwrap_or_default(),
        MAX_STARTUP_EXTENSION_SCHEDULE_CHARS
    );
    assert_eq!(activates_unit, None);

    let long_owner = "u".repeat(MAX_STARTUP_EXTENSION_TEXT_CHARS + 50);
    let owner = StartupExtensionOwner::from_parts(Some(&long_owner), Some("pkg"), Some(""));
    assert_eq!(
        owner.user.as_deref().map(|text| text.chars().count()),
        Some(MAX_STARTUP_EXTENSION_TEXT_CHARS)
    );
    assert_eq!(owner.package.as_deref(), Some("pkg"));
    assert_eq!(owner.application, None);

    let long_path = format!("/{}", "p".repeat(MAX_STARTUP_EXTENSION_LOCATOR_CHARS + 50));
    let invalidation = StartupInvalidation::executable_missing(&long_path);
    assert_eq!(
        invalidation.missing_target.chars().count(),
        MAX_STARTUP_EXTENSION_LOCATOR_CHARS
    );
}

#[test]
fn typed_models_round_trip_through_serde() {
    let target = identity(
        StartupExtensionKind::XdgAutostart,
        StartupScope::User,
        "xdg:demo",
        "/home/<user>/.config/autostart/demo.desktop",
    );
    let row = StartupExtensionRow::new(
        target.clone(),
        "Demo",
        StartupSchedule::LoginAutostart,
        StartupEnabledState::Enabled,
    )
    .with_owner(StartupExtensionOwner::from_parts(
        Some("alice"),
        Some("demo-package"),
        Some("Demo"),
    ))
    .with_invalidation(StartupInvalidation::executable_missing("/opt/missing/demo"));
    let snapshot =
        StartupExtensionSourceSnapshot::observed(StartupExtensionKind::XdgAutostart, vec![row]);
    let json = serde_json::to_string(&snapshot).expect("serialize source snapshot");
    let decoded: StartupExtensionSourceSnapshot =
        serde_json::from_str(&json).expect("deserialize source snapshot");
    assert_eq!(decoded, snapshot);

    let enable = action(StartupExtensionActionKind::Enable, target);
    let mut request = request(enable.clone(), StartupExtensionPlatform::Linux, 9);
    request.confirmation = Some(StartupExtensionConfirmation::confirmed_first_step(
        &enable, 9,
    ));
    let plan = plan_startup_extension_action(&request).expect("confirmed plan");
    let json = serde_json::to_string(&plan).expect("serialize action plan");
    let decoded: StartupExtensionActionPlan =
        serde_json::from_str(&json).expect("deserialize action plan");
    assert_eq!(decoded, plan);

    assert_eq!(
        serde_json::to_string(&StartupExtensionKind::SystemdTimer).expect("kind json"),
        "\"systemd_timer\""
    );
    assert_eq!(
        serde_json::to_string(&StartupExtensionAvailability::ExternalBlocked)
            .expect("availability json"),
        "\"external_blocked\""
    );
}
