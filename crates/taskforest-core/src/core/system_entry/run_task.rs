//! Bounded argv run-new-task model and policy (ADR-069).
//!
//! A run-new-task request is an exact absolute executable plus a bounded
//! argument vector and explicit working directory. There is no command-string
//! API, no shell interpreter, no pipeline/redirection, and no implicit PATH
//! resolution. Elevation is an explicit typed identity mapping.

use serde::{Deserialize, Serialize};

use crate::core::dangerous_actions::{DangerousActionAudit, PermissionState, PrivilegeRequirement};
use crate::core::process::ProcessLiveKey;

use super::audit::{
    SystemEntryAuditEntry, SystemEntryAuditOutcome, SystemEntryAuditSpec, SystemEntryAuditTarget,
    run_task_argument_digest,
};
use super::error::{ArgumentIssue, SystemEntryError, SystemEntryFailure};
use super::model::{
    SystemEntryAction, SystemEntryActionKind, SystemEntryCapability, SystemEntryConsent,
    SystemEntryExecutionState, SystemEntryPlatform, SystemEntryPreferences,
};
use super::steps::{SystemEntryOperation, SystemEntryStep, indexed_steps};
use super::validation::{
    validate_audit, validate_capability_opt_in, validate_confirmation, validate_executable_path,
    validate_permission_gate, validate_platform_support, validate_working_directory,
};

/// Maximum accepted argv element count.
pub const MAX_RUN_TASK_ARGUMENTS: usize = 64;
/// Maximum accepted characters per argv element.
pub const MAX_RUN_TASK_ARGUMENT_CHARS: usize = 1024;
/// Maximum accepted total characters across all argv elements.
pub const MAX_RUN_TASK_TOTAL_ARG_CHARS: usize = 8192;
/// Maximum accepted executable path characters.
pub const MAX_RUN_TASK_EXECUTABLE_CHARS: usize = 4096;
/// Maximum accepted working-directory path characters.
pub const MAX_RUN_TASK_WORKING_DIR_CHARS: usize = 4096;

/// Typed launch identity/permission mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunTaskIdentity {
    CurrentUser,
    Elevated,
}

impl RunTaskIdentity {
    /// Privilege requirement for this identity mapping.
    #[must_use]
    pub const fn privilege_requirement(self) -> PrivilegeRequirement {
        match self {
            Self::CurrentUser => PrivilegeRequirement::Unprivileged,
            Self::Elevated => PrivilegeRequirement::Elevated,
        }
    }

    /// Stable machine token.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::CurrentUser => "current_user",
            Self::Elevated => "elevated",
        }
    }
}

/// Executable resolution policy. Only `ExactAbsolutePath` is accepted;
/// PATH search and shell-interpreter resolution are typed rejections.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutableResolutionPolicy {
    #[default]
    ExactAbsolutePath,
    PathSearch,
    ShellInterpreter,
}

impl ExecutableResolutionPolicy {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::ExactAbsolutePath => "exact_absolute_path",
            Self::PathSearch => "path_search",
            Self::ShellInterpreter => "shell_interpreter",
        }
    }
}

/// Typed launch failure outcome distinct from success.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunTaskFailure {
    Cancelled,
    PermissionDenied,
    ElevationDenied,
    ProviderFault,
    NotFound,
    Rejected,
    MissingProcessReceipt,
}

/// Adapter receipt for a launch attempt.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunTaskReceipt {
    #[serde(default)]
    pub launched_process: Option<ProcessLiveKey>,
    #[serde(default)]
    pub failure: Option<RunTaskFailure>,
}

/// Typed launch outcome; cancellation and denial are distinct outcomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "run_task_outcome", rename_all = "snake_case")]
pub enum RunTaskOutcome {
    Launched { process: ProcessLiveKey },
    Cancelled,
    PermissionDenied,
    ElevationDenied,
    Failed { failure: RunTaskFailure },
}

/// Launch outcome with its audit entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunTaskRecord {
    pub outcome: RunTaskOutcome,
    pub audit: SystemEntryAuditEntry,
}

/// Caller request for one bounded run-new-task plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunTaskRequest {
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub preferences: SystemEntryPreferences,
    #[serde(default)]
    pub consent: Option<SystemEntryConsent>,
    #[serde(default)]
    pub permission: PermissionState,
    pub executable: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub working_directory: String,
    pub identity: RunTaskIdentity,
    #[serde(default)]
    pub resolution_policy: ExecutableResolutionPolicy,
    #[serde(default)]
    pub confirmation: Option<super::confirmation::SystemEntryConfirmation>,
    pub audit: DangerousActionAudit,
}

/// Validated bounded run-new-task plan. Never executes and never claims
/// execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunTaskPlan {
    pub action: SystemEntryAction,
    pub kind: SystemEntryActionKind,
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub executable: String,
    pub args: Vec<String>,
    pub working_directory: String,
    pub identity: RunTaskIdentity,
    pub resolution_policy: ExecutableResolutionPolicy,
    pub privilege_requirement: PrivilegeRequirement,
    pub permission_gate: super::error::SystemEntryPermissionGate,
    pub confirmation: super::confirmation::SystemEntryConfirmation,
    pub audit: DangerousActionAudit,
    pub steps: Vec<SystemEntryStep>,
    pub rollback_available: bool,
    pub execution: SystemEntryExecutionState,
}

impl RunTaskPlan {
    /// Audit target carrying only argument digest/count/size, never raw args.
    #[must_use]
    pub fn audit_target(&self) -> SystemEntryAuditTarget {
        SystemEntryAuditTarget::RunNewTask {
            executable: self.executable.clone(),
            argument_count: self.args.len(),
            argument_digest: run_task_argument_digest(&self.args),
            total_argument_chars: self.args.iter().map(String::len).sum(),
            identity: self.identity,
        }
    }

    /// Build the planned audit entry at request time.
    #[must_use]
    pub fn planned_audit_entry(&self) -> SystemEntryAuditEntry {
        self.audit_entry(self.audit.requested_at_ms, SystemEntryAuditOutcome::Planned)
    }

    /// Build an audit entry for this exact plan and outcome.
    #[must_use]
    pub fn audit_entry(
        &self,
        at_ms: u64,
        outcome: SystemEntryAuditOutcome,
    ) -> SystemEntryAuditEntry {
        SystemEntryAuditEntry::planned(
            &self.audit,
            SystemEntryAuditSpec {
                platform: self.platform,
                action_kind: self.kind,
                target: self.audit_target(),
                snapshot_revision: self.snapshot_revision,
                backup_reference: None,
                privilege_requirement: self.privilege_requirement,
                rollback_available: self.rollback_available,
            },
        )
        .with_outcome(at_ms, outcome)
    }
}

/// Absolute path check for Windows and POSIX-style paths.
#[must_use]
pub(crate) fn is_absolute_path_for_platform(path: &str, platform: SystemEntryPlatform) -> bool {
    match platform {
        SystemEntryPlatform::Windows => {
            let bytes = path.as_bytes();
            let drive_absolute = bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && (bytes[2] == b'\\' || bytes[2] == b'/');
            drive_absolute || path.starts_with("\\\\")
        }
        SystemEntryPlatform::Linux | SystemEntryPlatform::MacOs => path.starts_with('/'),
    }
}

fn validate_arguments(args: &[String]) -> Result<(), SystemEntryError> {
    if args.len() > MAX_RUN_TASK_ARGUMENTS {
        return Err(SystemEntryError::TooManyArguments {
            count: args.len(),
            max: MAX_RUN_TASK_ARGUMENTS,
        });
    }
    let mut total_chars = 0usize;
    for (index, arg) in args.iter().enumerate() {
        let chars = arg.chars().count();
        if chars > MAX_RUN_TASK_ARGUMENT_CHARS {
            return Err(SystemEntryError::ArgumentTooLong {
                index,
                chars,
                max: MAX_RUN_TASK_ARGUMENT_CHARS,
            });
        }
        total_chars = total_chars.saturating_add(chars);
        if arg.chars().any(char::is_control) {
            return Err(SystemEntryError::InvalidArgument {
                index,
                issue: ArgumentIssue::ControlCharacter,
            });
        }
        if arg
            .chars()
            .any(|ch| matches!(ch, '|' | '&' | ';' | '<' | '>' | '`'))
            || arg.contains("$(")
        {
            return Err(SystemEntryError::InvalidArgument {
                index,
                issue: ArgumentIssue::ShellMetacharacter,
            });
        }
    }
    if total_chars > MAX_RUN_TASK_TOTAL_ARG_CHARS {
        return Err(SystemEntryError::ArgumentsTooLong {
            chars: total_chars,
            max: MAX_RUN_TASK_TOTAL_ARG_CHARS,
        });
    }
    Ok(())
}

/// Validate and plan one bounded run-new-task action without executing
/// anything. Fails closed on unsupported platforms, missing opt-in/consent,
/// denied/insufficient permission, shell/interpreter or metacharacter
/// injection, non-absolute paths, and oversized argv.
pub fn plan_run_task(request: &RunTaskRequest) -> Result<RunTaskPlan, SystemEntryError> {
    let kind = SystemEntryActionKind::RunNewTask;
    validate_platform_support(request.platform, kind)?;
    validate_capability_opt_in(
        &request.preferences,
        request.consent.as_ref(),
        SystemEntryCapability::RunNewTask,
    )?;
    let privilege_requirement = request.identity.privilege_requirement();
    let permission_gate = validate_permission_gate(
        request.platform,
        kind,
        privilege_requirement,
        request.permission,
    )?;
    if request.resolution_policy != ExecutableResolutionPolicy::ExactAbsolutePath {
        return Err(SystemEntryError::ExecutableResolutionRejected {
            policy: request.resolution_policy,
        });
    }
    validate_executable_path(&request.executable, request.platform)?;
    validate_arguments(&request.args)?;
    validate_working_directory(&request.working_directory, request.platform)?;
    validate_audit(&request.audit)?;
    let action = SystemEntryAction::RunNewTask {
        executable: request.executable.clone(),
        args: request.args.clone(),
        working_directory: request.working_directory.clone(),
        identity: request.identity,
    };
    let confirmation = validate_confirmation(
        &action,
        request.snapshot_revision,
        request.confirmation.as_ref(),
    )?;
    let steps = indexed_steps(vec![SystemEntryOperation::LaunchProcess {
        executable: request.executable.clone(),
        args: request.args.clone(),
        working_directory: request.working_directory.clone(),
        identity: request.identity,
    }]);
    Ok(RunTaskPlan {
        action,
        kind,
        platform: request.platform,
        snapshot_revision: request.snapshot_revision,
        executable: request.executable.clone(),
        args: request.args.clone(),
        working_directory: request.working_directory.clone(),
        identity: request.identity,
        resolution_policy: request.resolution_policy,
        privilege_requirement,
        permission_gate,
        confirmation,
        audit: request.audit.clone(),
        steps,
        rollback_available: false,
        execution: SystemEntryExecutionState::PlannedNotExecuted,
    })
}

fn failure_for_audit(failure: RunTaskFailure) -> SystemEntryFailure {
    match failure {
        RunTaskFailure::Cancelled => SystemEntryFailure::Cancelled,
        RunTaskFailure::PermissionDenied => SystemEntryFailure::PermissionDenied,
        RunTaskFailure::ElevationDenied => SystemEntryFailure::ElevationDenied,
        RunTaskFailure::ProviderFault => SystemEntryFailure::ProviderFault,
        RunTaskFailure::NotFound => SystemEntryFailure::NotFound,
        RunTaskFailure::Rejected => SystemEntryFailure::Rejected,
        RunTaskFailure::MissingProcessReceipt => SystemEntryFailure::MissingReceipt,
    }
}

/// Evaluate an adapter launch receipt. `Launched` requires an observed
/// process identity; cancellation and denial remain distinct typed outcomes.
#[must_use]
pub fn evaluate_run_task(
    plan: &RunTaskPlan,
    receipt: &RunTaskReceipt,
    at_ms: u64,
) -> RunTaskRecord {
    let outcome = if let Some(failure) = receipt.failure {
        match failure {
            RunTaskFailure::Cancelled => RunTaskOutcome::Cancelled,
            RunTaskFailure::PermissionDenied => RunTaskOutcome::PermissionDenied,
            RunTaskFailure::ElevationDenied => RunTaskOutcome::ElevationDenied,
            other => RunTaskOutcome::Failed { failure: other },
        }
    } else if let Some(process) = receipt.launched_process {
        RunTaskOutcome::Launched { process }
    } else {
        RunTaskOutcome::Failed {
            failure: RunTaskFailure::MissingProcessReceipt,
        }
    };
    let audit_outcome = match &outcome {
        RunTaskOutcome::Launched { .. } => SystemEntryAuditOutcome::Succeeded,
        RunTaskOutcome::Cancelled => SystemEntryAuditOutcome::Cancelled,
        RunTaskOutcome::PermissionDenied => SystemEntryAuditOutcome::Failed {
            failure: SystemEntryFailure::PermissionDenied,
        },
        RunTaskOutcome::ElevationDenied => SystemEntryAuditOutcome::Failed {
            failure: SystemEntryFailure::ElevationDenied,
        },
        RunTaskOutcome::Failed { failure } => SystemEntryAuditOutcome::Failed {
            failure: failure_for_audit(*failure),
        },
    };
    RunTaskRecord {
        outcome,
        audit: plan.audit_entry(at_ms, audit_outcome),
    }
}
