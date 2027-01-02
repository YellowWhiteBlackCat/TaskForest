//! Typed system-entry errors, failures, and permission gate outcomes.

use serde::{Deserialize, Serialize};

use crate::core::dangerous_actions::PrivilegeRequirement;
use crate::core::process::ProcessLiveKey;

use super::hotkey::{HotkeyChord, HotkeyChordError};
use super::model::{
    SystemEntryActionKind, SystemEntryCapability, SystemEntryIdentityField,
    SystemEntryIdentityIssue, SystemEntryPlatform,
};
use super::registry::{RegistryValueState, TaskManagerEntryLocation};
use super::run_task::ExecutableResolutionPolicy;

/// Typed reason consent metadata was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentIssue {
    EmptyGrantedBy,
    WhitespacePadding,
    ControlCharacter,
    TooLong,
}

/// Typed executable validation issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutableIssue {
    Empty,
    WhitespacePadding,
    ControlCharacter,
    Wildcard,
    ShellMetacharacter,
    TooLong,
    ForbiddenShellInterpreter,
    ForbiddenScriptExtension,
    NotAbsolute,
}

/// Typed argument validation issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArgumentIssue {
    ControlCharacter,
    ShellMetacharacter,
}

/// Typed path validation issue for an executable or working directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathIssue {
    Empty,
    WhitespacePadding,
    ControlCharacter,
    Wildcard,
    ShellMetacharacter,
    TooLong,
    NotAbsolute,
}

/// Typed fail-closed reason a system-entry plan was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum SystemEntryError {
    PlatformUnsupported {
        platform: SystemEntryPlatform,
        kind: SystemEntryActionKind,
    },
    CapabilityDisabled {
        capability: SystemEntryCapability,
    },
    ConsentRequired {
        capability: SystemEntryCapability,
    },
    ConsentCapabilityMismatch {
        expected: SystemEntryCapability,
        actual: SystemEntryCapability,
    },
    ConsentRiskNotAcknowledged {
        capability: SystemEntryCapability,
    },
    InvalidConsent {
        issue: ConsentIssue,
    },
    PermissionDenied {
        platform: SystemEntryPlatform,
        kind: SystemEntryActionKind,
    },
    PrivilegeRequired {
        platform: SystemEntryPlatform,
        kind: SystemEntryActionKind,
    },
    InvalidIdentity {
        field: SystemEntryIdentityField,
        issue: SystemEntryIdentityIssue,
    },
    InvalidExecutable {
        issue: ExecutableIssue,
    },
    ExecutableResolutionRejected {
        policy: ExecutableResolutionPolicy,
    },
    TooManyArguments {
        count: usize,
        max: usize,
    },
    InvalidArgument {
        index: usize,
        issue: ArgumentIssue,
    },
    ArgumentTooLong {
        index: usize,
        chars: usize,
        max: usize,
    },
    ArgumentsTooLong {
        chars: usize,
        max: usize,
    },
    InvalidWorkingDirectory {
        issue: PathIssue,
    },
    InvalidHotkey {
        issue: HotkeyChordError,
    },
    HotkeyConflict {
        chord: HotkeyChord,
        owner: String,
    },
    HotkeyNotRegistered {
        chord: HotkeyChord,
    },
    NotSystemExplorer {
        image_name: String,
    },
    StaleProcessIdentity {
        expected: ProcessLiveKey,
        actual: ProcessLiveKey,
    },
    IdentityNotObserved {
        expected: ProcessLiveKey,
    },
    ConfirmationRequired,
    SnapshotRevisionMismatch {
        snapshot: u64,
        confirmed: u64,
    },
    ConfirmationTokenMismatch,
    InvalidAudit,
}

/// Typed failure outcome recorded in receipts and audit entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "failure", rename_all = "snake_case")]
pub enum SystemEntryFailure {
    PermissionDenied,
    Unsupported,
    Cancelled,
    ElevationDenied,
    MissingReceipt,
    PostStateUnobserved,
    PostStateMismatch {
        expected: RegistryValueState,
        actual: RegistryValueState,
    },
    TargetMismatch {
        expected: TaskManagerEntryLocation,
        actual: TaskManagerEntryLocation,
    },
    StaleIdentity {
        expected: ProcessLiveKey,
        actual: Option<ProcessLiveKey>,
    },
    IdentityChanged,
    HotkeyConflict {
        chord: HotkeyChord,
        owner: String,
    },
    MissingKey,
    MalformedFixture,
    ProviderFault,
    NotFound,
    Rejected,
}

/// Typed permission gate result. Failure variants are first-class outcomes,
/// never silently folded into success.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "gate", rename_all = "snake_case")]
pub enum SystemEntryPermissionGate {
    Allowed {
        requirement: PrivilegeRequirement,
    },
    PrivilegeRequired {
        platform: SystemEntryPlatform,
        kind: SystemEntryActionKind,
    },
    PermissionDenied {
        platform: SystemEntryPlatform,
        kind: SystemEntryActionKind,
    },
    Unsupported {
        platform: SystemEntryPlatform,
        kind: SystemEntryActionKind,
    },
}
