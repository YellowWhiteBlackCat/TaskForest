//! Platform support matrix and per-feature permission gate model.
//!
//! Planning never executes anything. It evaluates whether the platform/action
//! pair is supported and whether the caller's explicit permission state meets
//! the target scope's requirement, returning typed `PrivilegeRequired`,
//! `PermissionDenied`, or `Unsupported` outcomes.

use serde::{Deserialize, Serialize};

use crate::core::services::ServiceScope;
use crate::core::startup::StartupScope;

use super::model::{DangerousAction, DangerousActionKind, DangerousPlatform, ScheduledTaskScope};

/// Typed platform support for one action kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionPlatformSupport {
    Supported,
    Unsupported,
}

/// Caller-supplied explicit permission state; default is not granted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionState {
    #[default]
    NotGranted,
    Granted,
    Denied,
}

/// Whether the target scope needs per-feature elevation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivilegeRequirement {
    Unprivileged,
    Elevated,
}

/// Typed result of the permission gate. The failure variants are not errors
/// swallowed by the caller; they are first-class gate outcomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "permission_gate", rename_all = "snake_case")]
pub enum PermissionGateOutcome {
    Allowed {
        requirement: PrivilegeRequirement,
    },
    PrivilegeRequired {
        platform: DangerousPlatform,
        kind: DangerousActionKind,
    },
    PermissionDenied {
        platform: DangerousPlatform,
        kind: DangerousActionKind,
    },
    Unsupported {
        platform: DangerousPlatform,
        kind: DangerousActionKind,
    },
}

/// Pure platform/action support matrix for Linux, Windows, and macOS.
///
/// Linux systemd unit deletion is typed `Unsupported`; macOS launchd has no
/// truthful Boot/System/Auto/Manual/Disabled ladder or action-ladder recovery
/// policy, so those actions are typed `Unsupported` instead of fabricated.
#[must_use]
pub const fn dangerous_action_platform_support(
    platform: DangerousPlatform,
    kind: DangerousActionKind,
) -> ActionPlatformSupport {
    use ActionPlatformSupport::{Supported, Unsupported};
    match platform {
        DangerousPlatform::Linux => match kind {
            DangerousActionKind::ServiceDelete => Unsupported,
            _ => Supported,
        },
        DangerousPlatform::Windows => Supported,
        DangerousPlatform::MacOs => match kind {
            DangerousActionKind::ServiceSetStartupType
            | DangerousActionKind::ServiceSetRecoveryPolicy
            | DangerousActionKind::ServiceDelete => Unsupported,
            _ => Supported,
        },
    }
}

/// Target-scope privilege requirement for one typed action.
#[must_use]
pub const fn dangerous_action_privilege_requirement(
    action: &DangerousAction,
) -> PrivilegeRequirement {
    match action {
        DangerousAction::ServiceRestart { target }
        | DangerousAction::ServiceSetStartupType { target, .. }
        | DangerousAction::ServiceSetRecoveryPolicy { target, .. }
        | DangerousAction::ServiceDelete { target } => match target.scope {
            ServiceScope::System => PrivilegeRequirement::Elevated,
            ServiceScope::User => PrivilegeRequirement::Unprivileged,
        },
        DangerousAction::StartupItemDelete { target }
        | DangerousAction::StartupItemMarkInvalidated { target, .. } => match target.scope {
            StartupScope::System => PrivilegeRequirement::Elevated,
            StartupScope::User | StartupScope::Session => PrivilegeRequirement::Unprivileged,
            StartupScope::Unknown => PrivilegeRequirement::Elevated,
        },
        DangerousAction::ScheduledTaskDisable { target }
        | DangerousAction::ScheduledTaskDelete { target } => match target.scope {
            ScheduledTaskScope::System => PrivilegeRequirement::Elevated,
            ScheduledTaskScope::User => PrivilegeRequirement::Unprivileged,
        },
    }
}

/// Evaluate the typed permission gate without executing anything.
///
/// Platform support is checked first, then explicit denial, then elevation
/// requirement. Missing privilege yields `PrivilegeRequired`, never a silent
/// elevation or success.
#[must_use]
pub fn evaluate_permission_gate(
    platform: DangerousPlatform,
    action: &DangerousAction,
    permission: PermissionState,
) -> PermissionGateOutcome {
    let kind = action.kind();
    if dangerous_action_platform_support(platform, kind) != ActionPlatformSupport::Supported {
        return PermissionGateOutcome::Unsupported { platform, kind };
    }
    if permission == PermissionState::Denied {
        return PermissionGateOutcome::PermissionDenied { platform, kind };
    }
    let requirement = dangerous_action_privilege_requirement(action);
    if requirement == PrivilegeRequirement::Elevated && permission != PermissionState::Granted {
        return PermissionGateOutcome::PrivilegeRequired { platform, kind };
    }
    PermissionGateOutcome::Allowed { requirement }
}
