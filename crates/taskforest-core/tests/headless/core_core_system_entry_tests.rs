//! Behavior tests for PLAT-0906 Windows system-entry contracts: default-off
//! consent, replacement/restore post-state verification, hotkey validation
//! and conflict, bounded argv run-new-task, Explorer restart identity, platform
//! matrix, bounded audit, and serde round-trips.

use super::*;
use crate::core::dangerous_actions::{DangerousActionAudit, PermissionState, PrivilegeRequirement};
use crate::core::process::ProcessLiveKey;

fn key(pid: u32, token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, token).expect("non-zero fixture identity")
}

fn audit(request_id: &str) -> DangerousActionAudit {
    DangerousActionAudit {
        request_id: request_id.to_owned(),
        requested_by: "operator".to_owned(),
        requested_at_ms: 1_000,
        reason: Some("fixture".to_owned()),
    }
}

fn location() -> TaskManagerEntryLocation {
    TaskManagerEntryLocation::new(
        RegistryHive::LocalMachine,
        "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options\\taskmgr.exe",
        "Debugger",
    )
}

fn handler() -> String {
    "C:\\Program Files\\TaskForest\\taskforest.exe".to_owned()
}

fn original_handler() -> String {
    "%SystemRoot%\\System32\\Taskmgr.exe".to_owned()
}

fn prefs(capability: SystemEntryCapability) -> SystemEntryPreferences {
    SystemEntryPreferences::default().with_enabled(capability, true)
}

fn consent(capability: SystemEntryCapability) -> SystemEntryConsent {
    SystemEntryConsent::granted(capability, "operator", 900)
}

fn replace_action() -> SystemEntryAction {
    SystemEntryAction::ReplaceTaskManager {
        location: location(),
        replacement_handler: handler(),
    }
}

fn restore_action(prior: &RegistryValueState) -> SystemEntryAction {
    SystemEntryAction::RestoreTaskManager {
        location: location(),
        prior_value: prior.clone(),
    }
}

fn open_action() -> SystemEntryAction {
    SystemEntryAction::OpenOriginalTaskManager {
        location: location(),
        original_handler: original_handler(),
    }
}

fn replacement_request(prior_value: RegistryValueState) -> TaskManagerReplacementRequest {
    let action = replace_action();
    TaskManagerReplacementRequest {
        platform: SystemEntryPlatform::Windows,
        snapshot_revision: 7,
        preferences: prefs(SystemEntryCapability::TaskManagerReplacement),
        consent: Some(consent(SystemEntryCapability::TaskManagerReplacement)),
        permission: PermissionState::Granted,
        location: location(),
        replacement_handler: handler(),
        prior_value,
        original_handler: original_handler(),
        confirmation: Some(SystemEntryConfirmation::confirmed_for(&action, 7)),
        audit: audit("req-replace"),
    }
}

fn restore_request(record: TaskManagerRollbackRecord) -> TaskManagerRestoreRequest {
    let action = restore_action(&record.prior_value);
    TaskManagerRestoreRequest {
        platform: SystemEntryPlatform::Windows,
        snapshot_revision: 8,
        preferences: prefs(SystemEntryCapability::TaskManagerReplacement),
        consent: Some(consent(SystemEntryCapability::TaskManagerReplacement)),
        permission: PermissionState::Granted,
        rollback_record: record,
        confirmation: Some(SystemEntryConfirmation::confirmed_for(&action, 8)),
        audit: audit("req-restore"),
    }
}

fn observation(value: RegistryValueState) -> TaskManagerEntryObservation {
    TaskManagerEntryObservation {
        location: location(),
        value,
    }
}

fn entry_receipt(
    observed: Option<TaskManagerEntryObservation>,
    failure: Option<SystemEntryFailure>,
) -> TaskManagerEntryReceipt {
    TaskManagerEntryReceipt { observed, failure }
}

fn hotkey_request(
    chord: HotkeyChord,
    lifecycle: HotkeyLifecycleAction,
    existing: Vec<HotkeyRegistration>,
) -> HotkeyRegistrationRequest {
    let action = match lifecycle {
        HotkeyLifecycleAction::Register => SystemEntryAction::RegisterShowHideHotkey { chord },
        HotkeyLifecycleAction::Unregister => SystemEntryAction::UnregisterShowHideHotkey { chord },
    };
    HotkeyRegistrationRequest {
        platform: SystemEntryPlatform::Windows,
        snapshot_revision: 11,
        preferences: prefs(SystemEntryCapability::GlobalShowHideHotkey),
        consent: Some(consent(SystemEntryCapability::GlobalShowHideHotkey)),
        permission: PermissionState::NotGranted,
        lifecycle,
        chord,
        owner: "TaskForest".to_owned(),
        existing_registrations: existing,
        confirmation: Some(SystemEntryConfirmation::confirmed_for(&action, 11)),
        audit: audit("req-hotkey"),
    }
}

fn run_action(request: &RunTaskRequest) -> SystemEntryAction {
    SystemEntryAction::RunNewTask {
        executable: request.executable.clone(),
        args: request.args.clone(),
        working_directory: request.working_directory.clone(),
        identity: request.identity,
    }
}

fn run_task_request(args: Vec<String>) -> RunTaskRequest {
    let mut request = RunTaskRequest {
        platform: SystemEntryPlatform::Windows,
        snapshot_revision: 13,
        preferences: prefs(SystemEntryCapability::RunNewTask),
        consent: Some(consent(SystemEntryCapability::RunNewTask)),
        permission: PermissionState::NotGranted,
        executable: "C:\\Windows\\System32\\notepad.exe".to_owned(),
        args,
        working_directory: "C:\\Users\\Operator".to_owned(),
        identity: RunTaskIdentity::CurrentUser,
        resolution_policy: ExecutableResolutionPolicy::ExactAbsolutePath,
        confirmation: None,
        audit: audit("req-run"),
    };
    let action = run_action(&request);
    request.confirmation = Some(SystemEntryConfirmation::confirmed_for(&action, 13));
    request
}

fn run_receipt(process: Option<ProcessLiveKey>, failure: Option<RunTaskFailure>) -> RunTaskReceipt {
    RunTaskReceipt {
        launched_process: process,
        failure,
    }
}

fn explorer_target() -> ExplorerRestartTarget {
    ExplorerRestartTarget::new(key(4_242, 100), "C:\\Windows\\explorer.exe")
}

fn explorer_action() -> SystemEntryAction {
    SystemEntryAction::RestartExplorer {
        target: explorer_target(),
    }
}

fn explorer_request() -> ExplorerRestartRequest {
    ExplorerRestartRequest {
        platform: SystemEntryPlatform::Windows,
        snapshot_revision: 17,
        preferences: prefs(SystemEntryCapability::RestartExplorer),
        consent: Some(consent(SystemEntryCapability::RestartExplorer)),
        permission: PermissionState::NotGranted,
        target: explorer_target(),
        observed_identity: Some(key(4_242, 100)),
        confirmation: Some(SystemEntryConfirmation::confirmed_for(
            &explorer_action(),
            17,
        )),
        audit: audit("req-explorer"),
    }
}

fn explorer_receipt(
    revalidated: Option<ProcessLiveKey>,
    restarted: Option<ProcessLiveKey>,
) -> ExplorerRestartReceipt {
    ExplorerRestartReceipt {
        revalidated_identity: revalidated,
        restarted_process: restarted,
        failure: None,
    }
}

#[test]
fn default_preferences_are_off_and_opt_in_requires_explicit_consent() {
    let defaults = SystemEntryPreferences::default();
    for capability in [
        SystemEntryCapability::TaskManagerReplacement,
        SystemEntryCapability::GlobalShowHideHotkey,
        SystemEntryCapability::RunNewTask,
        SystemEntryCapability::RestartExplorer,
    ] {
        assert!(!defaults.is_enabled(capability));
    }

    let mut disabled = replacement_request(RegistryValueState::Absent);
    disabled.preferences = SystemEntryPreferences::default();
    assert_eq!(
        plan_task_manager_replacement(&disabled),
        Err(SystemEntryError::CapabilityDisabled {
            capability: SystemEntryCapability::TaskManagerReplacement
        })
    );
    let mut no_consent = replacement_request(RegistryValueState::Absent);
    no_consent.consent = None;
    assert_eq!(
        plan_task_manager_replacement(&no_consent),
        Err(SystemEntryError::ConsentRequired {
            capability: SystemEntryCapability::TaskManagerReplacement
        })
    );
    let mut revoked = replacement_request(RegistryValueState::Absent);
    revoked.consent.as_mut().expect("consent").granted = false;
    assert_eq!(
        plan_task_manager_replacement(&revoked),
        Err(SystemEntryError::ConsentRequired {
            capability: SystemEntryCapability::TaskManagerReplacement
        })
    );
    let mut wrong_capability = replacement_request(RegistryValueState::Absent);
    wrong_capability.consent = Some(consent(SystemEntryCapability::RunNewTask));
    assert_eq!(
        plan_task_manager_replacement(&wrong_capability),
        Err(SystemEntryError::ConsentCapabilityMismatch {
            expected: SystemEntryCapability::TaskManagerReplacement,
            actual: SystemEntryCapability::RunNewTask
        })
    );
}

#[test]
fn platform_support_matrix_is_windows_only() {
    let kinds = [
        SystemEntryActionKind::ReplaceTaskManager,
        SystemEntryActionKind::RestoreTaskManager,
        SystemEntryActionKind::OpenOriginalTaskManager,
        SystemEntryActionKind::RegisterShowHideHotkey,
        SystemEntryActionKind::UnregisterShowHideHotkey,
        SystemEntryActionKind::RunNewTask,
        SystemEntryActionKind::RestartExplorer,
    ];
    for kind in kinds {
        assert_eq!(
            system_entry_platform_support(SystemEntryPlatform::Windows, kind),
            crate::core::dangerous_actions::ActionPlatformSupport::Supported
        );
        for platform in [SystemEntryPlatform::Linux, SystemEntryPlatform::MacOs] {
            assert_eq!(
                system_entry_platform_support(platform, kind),
                crate::core::dangerous_actions::ActionPlatformSupport::Unsupported
            );
        }
    }
    for capability in [
        SystemEntryCapability::TaskManagerReplacement,
        SystemEntryCapability::GlobalShowHideHotkey,
        SystemEntryCapability::RunNewTask,
        SystemEntryCapability::RestartExplorer,
    ] {
        assert_eq!(
            system_entry_capability_support(SystemEntryPlatform::Windows, capability),
            crate::core::dangerous_actions::ActionPlatformSupport::Supported
        );
        assert_eq!(
            system_entry_capability_support(SystemEntryPlatform::Linux, capability),
            crate::core::dangerous_actions::ActionPlatformSupport::Unsupported
        );
        assert_eq!(
            system_entry_capability_support(SystemEntryPlatform::MacOs, capability),
            crate::core::dangerous_actions::ActionPlatformSupport::Unsupported
        );
    }
    assert_eq!(
        evaluate_system_entry_permission(
            SystemEntryPlatform::Linux,
            SystemEntryActionKind::RunNewTask,
            PrivilegeRequirement::Unprivileged,
            PermissionState::Granted,
        ),
        SystemEntryPermissionGate::Unsupported {
            platform: SystemEntryPlatform::Linux,
            kind: SystemEntryActionKind::RunNewTask,
        }
    );
    let mut linux = replacement_request(RegistryValueState::Absent);
    linux.platform = SystemEntryPlatform::Linux;
    assert_eq!(
        plan_task_manager_replacement(&linux),
        Err(SystemEntryError::PlatformUnsupported {
            platform: SystemEntryPlatform::Linux,
            kind: SystemEntryActionKind::ReplaceTaskManager,
        })
    );
}

#[test]
fn replacement_plan_records_rollback_and_requires_observed_post_state() {
    let prior = RegistryValueState::present("%SystemRoot%\\System32\\Taskmgr.exe");
    let plan = plan_task_manager_replacement(&replacement_request(prior.clone()))
        .expect("valid replacement plan");
    assert_eq!(plan.kind, SystemEntryActionKind::ReplaceTaskManager);
    assert!(!plan.execution.is_executed());
    assert!(plan.rollback_available);
    assert_eq!(plan.rollback_record.target, location());
    assert_eq!(plan.rollback_record.prior_value, prior);
    assert_eq!(plan.rollback_record.original_handler, original_handler());
    assert_eq!(
        plan.expected_post_state,
        RegistryValueState::present(handler())
    );
    assert!(plan.temporary_original_launch.available_while_replaced);
    assert_eq!(
        plan.temporary_original_launch.original_handler,
        original_handler()
    );
    assert!(!plan.rollback_record.backup_reference.is_empty());
    assert_eq!(plan.steps.len(), 4);
    assert!(matches!(
        plan.steps[2].operation,
        SystemEntryOperation::WriteRegistryValue { .. }
    ));

    let record = evaluate_task_manager_replacement(
        &plan,
        &entry_receipt(
            Some(observation(RegistryValueState::present(handler()))),
            None,
        ),
        2_000,
    );
    assert!(matches!(
        record.outcome,
        TaskManagerReplacementOutcome::Replaced { .. }
    ));
    assert_eq!(record.audit.outcome, SystemEntryAuditOutcome::Succeeded);
    assert!(record.audit.rollback_available);

    let missing = evaluate_task_manager_replacement(&plan, &entry_receipt(None, None), 2_001);
    assert_eq!(
        missing.outcome,
        TaskManagerReplacementOutcome::Failed {
            failure: SystemEntryFailure::MissingReceipt
        }
    );
    assert!(matches!(
        missing.audit.outcome,
        SystemEntryAuditOutcome::Failed { .. }
    ));

    let mismatch = evaluate_task_manager_replacement(
        &plan,
        &entry_receipt(
            Some(observation(RegistryValueState::present("C:\\other.exe"))),
            None,
        ),
        2_002,
    );
    assert_eq!(
        mismatch.outcome,
        TaskManagerReplacementOutcome::Failed {
            failure: SystemEntryFailure::PostStateMismatch {
                expected: RegistryValueState::present(handler()),
                actual: RegistryValueState::present("C:\\other.exe"),
            }
        }
    );

    let mut no_confirmation = replacement_request(prior.clone());
    no_confirmation.confirmation = None;
    assert_eq!(
        plan_task_manager_replacement(&no_confirmation),
        Err(SystemEntryError::ConfirmationRequired)
    );
    let mut stale_revision = replacement_request(RegistryValueState::Absent);
    stale_revision.snapshot_revision = 8;
    assert_eq!(
        plan_task_manager_replacement(&stale_revision),
        Err(SystemEntryError::SnapshotRevisionMismatch {
            snapshot: 8,
            confirmed: 7,
        })
    );
    let mut wrong_token = replacement_request(RegistryValueState::Absent);
    wrong_token
        .confirmation
        .as_mut()
        .expect("confirmation")
        .token = SystemEntryConfirmationToken::for_action(&open_action(), 7);
    assert_eq!(
        plan_task_manager_replacement(&wrong_token),
        Err(SystemEntryError::ConfirmationTokenMismatch)
    );
}

#[test]
fn restore_plan_claims_restored_only_with_matching_prior_state() {
    let prior = RegistryValueState::Absent;
    let replace = plan_task_manager_replacement(&replacement_request(prior.clone()))
        .expect("valid replacement plan");
    let restore = plan_task_manager_restore(&restore_request(replace.rollback_record.clone()))
        .expect("valid restore plan");
    assert_eq!(restore.kind, SystemEntryActionKind::RestoreTaskManager);
    assert_eq!(restore.expected_post_state, prior);
    assert!(!restore.rollback_available);
    assert_eq!(restore.steps.len(), 3);

    let record = evaluate_task_manager_restore(
        &restore,
        &entry_receipt(Some(observation(RegistryValueState::Absent)), None),
        3_000,
    );
    assert_eq!(
        record.outcome,
        TaskManagerRestoreOutcome::Restored {
            observed: observation(RegistryValueState::Absent)
        }
    );
    assert_eq!(
        record.audit.outcome,
        SystemEntryAuditOutcome::RollbackRestored
    );

    let still_replaced = evaluate_task_manager_restore(
        &restore,
        &entry_receipt(
            Some(observation(RegistryValueState::present(handler()))),
            None,
        ),
        3_001,
    );
    assert_eq!(
        still_replaced.outcome,
        TaskManagerRestoreOutcome::Failed {
            failure: SystemEntryFailure::PostStateMismatch {
                expected: RegistryValueState::Absent,
                actual: RegistryValueState::present(handler()),
            }
        }
    );

    let missing = evaluate_task_manager_restore(&restore, &entry_receipt(None, None), 3_002);
    assert_eq!(
        missing.outcome,
        TaskManagerRestoreOutcome::Failed {
            failure: SystemEntryFailure::MissingReceipt
        }
    );
    assert!(matches!(
        missing.audit.outcome,
        SystemEntryAuditOutcome::RollbackFailed { .. }
    ));

    let mut open = OpenOriginalTaskManagerRequest {
        platform: SystemEntryPlatform::Windows,
        snapshot_revision: 9,
        preferences: prefs(SystemEntryCapability::TaskManagerReplacement),
        consent: Some(consent(SystemEntryCapability::TaskManagerReplacement)),
        permission: PermissionState::NotGranted,
        location: location(),
        original_handler: original_handler(),
        confirmation: Some(SystemEntryConfirmation::confirmed_for(&open_action(), 9)),
        audit: audit("req-open"),
    };
    let open_plan = plan_open_original_task_manager(&open).expect("temporary original launch");
    assert_eq!(
        open_plan.kind,
        SystemEntryActionKind::OpenOriginalTaskManager
    );
    assert!(matches!(
        open_plan.steps[0].operation,
        SystemEntryOperation::LaunchOriginalTaskManager { .. }
    ));
    open.confirmation = None;
    assert_eq!(
        plan_open_original_task_manager(&open),
        Err(SystemEntryError::ConfirmationRequired)
    );
}

#[test]
fn entry_permission_mapping_is_typed_by_hive_and_denial() {
    let mut denied = replacement_request(RegistryValueState::Absent);
    denied.permission = PermissionState::Denied;
    assert_eq!(
        plan_task_manager_replacement(&denied),
        Err(SystemEntryError::PermissionDenied {
            platform: SystemEntryPlatform::Windows,
            kind: SystemEntryActionKind::ReplaceTaskManager,
        })
    );
    let mut hklm_unprivileged = replacement_request(RegistryValueState::Absent);
    hklm_unprivileged.permission = PermissionState::NotGranted;
    assert_eq!(
        plan_task_manager_replacement(&hklm_unprivileged),
        Err(SystemEntryError::PrivilegeRequired {
            platform: SystemEntryPlatform::Windows,
            kind: SystemEntryActionKind::ReplaceTaskManager,
        })
    );
    let mut hkcu = replacement_request(RegistryValueState::Absent);
    hkcu.location.hive = RegistryHive::CurrentUser;
    hkcu.permission = PermissionState::NotGranted;
    hkcu.confirmation = Some(SystemEntryConfirmation::confirmed_for(
        &SystemEntryAction::ReplaceTaskManager {
            location: hkcu.location.clone(),
            replacement_handler: hkcu.replacement_handler.clone(),
        },
        7,
    ));
    let plan = plan_task_manager_replacement(&hkcu).expect("HKCU is unprivileged");
    assert_eq!(
        plan.privilege_requirement,
        PrivilegeRequirement::Unprivileged
    );
}

#[test]
fn hotkey_chord_validation_and_conflict_are_typed() {
    let chord = HotkeyChord::parse("Ctrl+Shift+Space").expect("valid chord");
    assert!(chord.ctrl && chord.shift && !chord.alt && !chord.win);
    assert_eq!(chord.key, HotkeyKey::Space);
    assert_eq!(
        HotkeyChord::parse("ctrl+alt+f12").expect("valid F12").key,
        HotkeyKey::Function(12)
    );
    assert_eq!(HotkeyChord::parse("   "), Err(HotkeyChordError::Empty));
    assert_eq!(
        HotkeyChord::parse("Ctrl+Shift"),
        Err(HotkeyChordError::MissingKey)
    );
    assert_eq!(
        HotkeyChord::parse("Ctrl+Ctrl+A"),
        Err(HotkeyChordError::DuplicateModifier {
            token: "Ctrl".to_owned()
        })
    );
    assert_eq!(
        HotkeyChord::parse("Ctrl+A+B"),
        Err(HotkeyChordError::MultipleKeys)
    );
    assert_eq!(
        HotkeyChord::parse("Ctrl+Nope"),
        Err(HotkeyChordError::UnknownToken {
            token: "Nope".to_owned()
        })
    );
    assert_eq!(
        HotkeyChord::parse("Shift+A"),
        Err(HotkeyChordError::ModifierRequired)
    );
    assert_eq!(
        HotkeyChord::parse("Ctrl+Shift+Esc"),
        Err(HotkeyChordError::ReservedChord)
    );
    assert_eq!(
        HotkeyChord::parse("Ctrl+Alt+Delete"),
        Err(HotkeyChordError::ReservedChord)
    );

    let plan = plan_hotkey_registration(&hotkey_request(
        chord,
        HotkeyLifecycleAction::Register,
        Vec::new(),
    ))
    .expect("valid hotkey plan");
    assert!(!plan.execution.is_executed());
    assert!(plan.release_on_disable);
    assert!(!plan.uses_low_level_keyboard_hook);
    assert_eq!(plan.steps.len(), 2);
    assert!(matches!(
        plan.steps[1].operation,
        SystemEntryOperation::RegisterHotkey { .. }
    ));

    let conflict = HotkeyRegistration {
        chord,
        owner: "OtherApp".to_owned(),
    };
    assert_eq!(
        plan_hotkey_registration(&hotkey_request(
            chord,
            HotkeyLifecycleAction::Register,
            vec![conflict],
        )),
        Err(SystemEntryError::HotkeyConflict {
            chord,
            owner: "OtherApp".to_owned(),
        })
    );
    let mut linux = hotkey_request(chord, HotkeyLifecycleAction::Register, Vec::new());
    linux.platform = SystemEntryPlatform::Linux;
    assert_eq!(
        plan_hotkey_registration(&linux),
        Err(SystemEntryError::PlatformUnsupported {
            platform: SystemEntryPlatform::Linux,
            kind: SystemEntryActionKind::RegisterShowHideHotkey,
        })
    );
    let mut denied = hotkey_request(chord, HotkeyLifecycleAction::Register, Vec::new());
    denied.permission = PermissionState::Denied;
    assert_eq!(
        plan_hotkey_registration(&denied),
        Err(SystemEntryError::PermissionDenied {
            platform: SystemEntryPlatform::Windows,
            kind: SystemEntryActionKind::RegisterShowHideHotkey,
        })
    );

    let unregister = hotkey_request(chord, HotkeyLifecycleAction::Unregister, Vec::new());
    assert_eq!(
        plan_hotkey_registration(&unregister),
        Err(SystemEntryError::HotkeyNotRegistered { chord })
    );
    let own = HotkeyRegistration {
        chord,
        owner: "TaskForest".to_owned(),
    };
    let mut unregister = hotkey_request(chord, HotkeyLifecycleAction::Unregister, vec![own]);
    unregister.preferences = SystemEntryPreferences::default();
    unregister.consent = None;
    let plan = plan_hotkey_registration(&unregister).expect("unregister works after opt-out");
    assert_eq!(plan.kind, SystemEntryActionKind::UnregisterShowHideHotkey);
    assert!(matches!(
        plan.steps[0].operation,
        SystemEntryOperation::UnregisterHotkey { .. }
    ));
}

#[test]
fn run_new_task_rejects_injection_and_bounds_and_plans_valid_argv() {
    let valid = plan_run_task(&run_task_request(vec![
        "--file".to_owned(),
        "C:\\Users\\Operator\\report.txt".to_owned(),
    ]))
    .expect("valid argv plan");
    assert_eq!(valid.kind, SystemEntryActionKind::RunNewTask);
    assert!(!valid.execution.is_executed());
    assert_eq!(valid.steps.len(), 1);
    assert!(matches!(
        valid.steps[0].operation,
        SystemEntryOperation::LaunchProcess { .. }
    ));

    for executable in [
        "C:\\Windows\\System32\\cmd.exe",
        "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe",
        "C:\\Program Files\\PowerShell\\7\\pwsh.exe",
        "C:\\Windows\\System32\\wsl.exe",
        "C:\\Windows\\System32\\script.bat",
    ] {
        let mut request = run_task_request(Vec::new());
        request.executable = executable.to_owned();
        let action = run_action(&request);
        request.confirmation = Some(SystemEntryConfirmation::confirmed_for(&action, 13));
        let error = plan_run_task(&request).expect_err("shell/script must be rejected");
        assert!(
            matches!(
                error,
                SystemEntryError::InvalidExecutable {
                    issue: ExecutableIssue::ForbiddenShellInterpreter
                        | ExecutableIssue::ForbiddenScriptExtension
                }
            ),
            "unexpected executable rejection: {error:?}"
        );
    }

    for bad_arg in [
        "a|b",
        "a>b",
        "a<b",
        "a&b",
        "a;b",
        "a`b",
        "$(whoami)",
        "line\nbreak",
        "nul\0byte",
    ] {
        let request = run_task_request(vec![bad_arg.to_owned()]);
        assert!(
            matches!(
                plan_run_task(&request),
                Err(SystemEntryError::InvalidArgument {
                    index: 0,
                    issue: ArgumentIssue::ControlCharacter | ArgumentIssue::ShellMetacharacter,
                })
            ),
            "argument must be rejected: {bad_arg:?}"
        );
    }

    assert_eq!(
        plan_run_task(&run_task_request(vec![
            "a".to_owned();
            MAX_RUN_TASK_ARGUMENTS + 1
        ])),
        Err(SystemEntryError::TooManyArguments {
            count: MAX_RUN_TASK_ARGUMENTS + 1,
            max: MAX_RUN_TASK_ARGUMENTS,
        })
    );
    let long_arg = "x".repeat(MAX_RUN_TASK_ARGUMENT_CHARS + 1);
    assert_eq!(
        plan_run_task(&run_task_request(vec![long_arg])),
        Err(SystemEntryError::ArgumentTooLong {
            index: 0,
            chars: MAX_RUN_TASK_ARGUMENT_CHARS + 1,
            max: MAX_RUN_TASK_ARGUMENT_CHARS,
        })
    );
    let total_long = vec!["y".repeat(1000); 9];
    assert!(matches!(
        plan_run_task(&run_task_request(total_long)),
        Err(SystemEntryError::ArgumentsTooLong { .. })
    ));
    let mut policy = run_task_request(Vec::new());
    policy.resolution_policy = ExecutableResolutionPolicy::PathSearch;
    assert_eq!(
        plan_run_task(&policy),
        Err(SystemEntryError::ExecutableResolutionRejected {
            policy: ExecutableResolutionPolicy::PathSearch
        })
    );
    let mut relative = run_task_request(Vec::new());
    relative.executable = "notepad.exe".to_owned();
    assert_eq!(
        plan_run_task(&relative),
        Err(SystemEntryError::InvalidExecutable {
            issue: ExecutableIssue::NotAbsolute
        })
    );
    let mut bad_cwd = run_task_request(Vec::new());
    bad_cwd.working_directory = "C:\\Users\\a|b".to_owned();
    assert_eq!(
        plan_run_task(&bad_cwd),
        Err(SystemEntryError::InvalidWorkingDirectory {
            issue: PathIssue::ShellMetacharacter
        })
    );
}

#[test]
fn run_new_task_identity_permission_confirmation_and_receipts_are_typed() {
    let mut elevated = run_task_request(Vec::new());
    elevated.identity = RunTaskIdentity::Elevated;
    let action = run_action(&elevated);
    elevated.confirmation = Some(SystemEntryConfirmation::confirmed_for(&action, 13));
    assert_eq!(
        plan_run_task(&elevated),
        Err(SystemEntryError::PrivilegeRequired {
            platform: SystemEntryPlatform::Windows,
            kind: SystemEntryActionKind::RunNewTask,
        })
    );
    elevated.permission = PermissionState::Denied;
    assert_eq!(
        plan_run_task(&elevated),
        Err(SystemEntryError::PermissionDenied {
            platform: SystemEntryPlatform::Windows,
            kind: SystemEntryActionKind::RunNewTask,
        })
    );
    elevated.permission = PermissionState::Granted;
    let elevated_plan = plan_run_task(&elevated).expect("explicit elevated permission");
    assert_eq!(
        elevated_plan.privilege_requirement,
        PrivilegeRequirement::Elevated
    );

    let mut unconfirmed = run_task_request(Vec::new());
    unconfirmed.confirmation = None;
    assert_eq!(
        plan_run_task(&unconfirmed),
        Err(SystemEntryError::ConfirmationRequired)
    );
    let mut linux = run_task_request(Vec::new());
    linux.platform = SystemEntryPlatform::Linux;
    assert_eq!(
        plan_run_task(&linux),
        Err(SystemEntryError::PlatformUnsupported {
            platform: SystemEntryPlatform::Linux,
            kind: SystemEntryActionKind::RunNewTask,
        })
    );

    let plan = plan_run_task(&run_task_request(vec!["--token=top-secret".to_owned()]))
        .expect("valid secret-bearing argv");
    let audit_entry = plan.planned_audit_entry();
    assert_eq!(audit_entry.outcome, SystemEntryAuditOutcome::Planned);
    let serialized = serde_json::to_string(&audit_entry).expect("serialize audit");
    assert!(!serialized.contains("top-secret"));
    assert!(serialized.contains("argument_digest"));
    assert!(matches!(
        audit_entry.target,
        SystemEntryAuditTarget::RunNewTask {
            argument_count: 1,
            ..
        }
    ));

    let process = key(5_000, 55);
    let launched = evaluate_run_task(&plan, &run_receipt(Some(process), None), 4_000);
    assert_eq!(launched.outcome, RunTaskOutcome::Launched { process });
    assert_eq!(launched.audit.outcome, SystemEntryAuditOutcome::Succeeded);
    let cancelled = evaluate_run_task(
        &plan,
        &run_receipt(None, Some(RunTaskFailure::Cancelled)),
        4_001,
    );
    assert_eq!(cancelled.outcome, RunTaskOutcome::Cancelled);
    assert_eq!(cancelled.audit.outcome, SystemEntryAuditOutcome::Cancelled);
    let denied = evaluate_run_task(
        &plan,
        &run_receipt(None, Some(RunTaskFailure::PermissionDenied)),
        4_002,
    );
    assert_eq!(denied.outcome, RunTaskOutcome::PermissionDenied);
    let missing = evaluate_run_task(&plan, &RunTaskReceipt::default(), 4_004);
    assert_eq!(
        missing.outcome,
        RunTaskOutcome::Failed {
            failure: RunTaskFailure::MissingProcessReceipt
        }
    );
}

#[test]
fn explorer_restart_requires_exact_identity_confirmation_and_audit() {
    let plan = plan_explorer_restart(&explorer_request()).expect("valid explorer restart");
    assert_eq!(plan.kind, SystemEntryActionKind::RestartExplorer);
    assert!(!plan.execution.is_executed());
    assert!(!plan.rollback_available);
    assert_eq!(plan.steps.len(), 2);
    assert!(matches!(
        plan.steps[0].operation,
        SystemEntryOperation::VerifyProcessIdentity { .. }
    ));
    assert!(matches!(
        plan.steps[1].operation,
        SystemEntryOperation::RestartExplorer { .. }
    ));

    let mut stale = explorer_request();
    stale.observed_identity = Some(key(4_242, 101));
    assert_eq!(
        plan_explorer_restart(&stale),
        Err(SystemEntryError::StaleProcessIdentity {
            expected: key(4_242, 100),
            actual: key(4_242, 101),
        })
    );
    let mut unobserved = explorer_request();
    unobserved.observed_identity = None;
    assert_eq!(
        plan_explorer_restart(&unobserved),
        Err(SystemEntryError::IdentityNotObserved {
            expected: key(4_242, 100),
        })
    );
    let mut not_explorer = explorer_request();
    not_explorer.target = ExplorerRestartTarget::new(key(4_242, 100), "C:\\Windows\\notepad.exe");
    not_explorer.confirmation = Some(SystemEntryConfirmation::confirmed_for(
        &SystemEntryAction::RestartExplorer {
            target: not_explorer.target.clone(),
        },
        17,
    ));
    assert_eq!(
        plan_explorer_restart(&not_explorer),
        Err(SystemEntryError::NotSystemExplorer {
            image_name: "C:\\Windows\\notepad.exe".to_owned(),
        })
    );
    let mut no_confirmation = explorer_request();
    no_confirmation.confirmation = None;
    assert_eq!(
        plan_explorer_restart(&no_confirmation),
        Err(SystemEntryError::ConfirmationRequired)
    );
    let mut mac = explorer_request();
    mac.platform = SystemEntryPlatform::MacOs;
    assert_eq!(
        plan_explorer_restart(&mac),
        Err(SystemEntryError::PlatformUnsupported {
            platform: SystemEntryPlatform::MacOs,
            kind: SystemEntryActionKind::RestartExplorer,
        })
    );
    assert!(matches!(
        plan.planned_audit_entry().target,
        SystemEntryAuditTarget::ExplorerProcess { pid: 4_242, .. }
    ));

    let restarted = evaluate_explorer_restart(
        &plan,
        &explorer_receipt(Some(key(4_242, 100)), Some(key(4_500, 200))),
        5_000,
    );
    assert_eq!(
        restarted.outcome,
        ExplorerRestartOutcome::Restarted {
            previous: key(4_242, 100),
            current: key(4_500, 200),
        }
    );
    let stale_receipt = evaluate_explorer_restart(
        &plan,
        &explorer_receipt(Some(key(4_242, 101)), Some(key(4_500, 200))),
        5_001,
    );
    assert_eq!(
        stale_receipt.outcome,
        ExplorerRestartOutcome::Failed {
            failure: SystemEntryFailure::StaleIdentity {
                expected: key(4_242, 100),
                actual: Some(key(4_242, 101)),
            }
        }
    );
    let missing =
        evaluate_explorer_restart(&plan, &explorer_receipt(Some(key(4_242, 100)), None), 5_002);
    assert_eq!(
        missing.outcome,
        ExplorerRestartOutcome::Failed {
            failure: SystemEntryFailure::MissingReceipt,
        }
    );
}

#[test]
fn audit_log_is_bounded_and_evicts_oldest() {
    let plan = plan_task_manager_replacement(&replacement_request(RegistryValueState::Absent))
        .expect("valid plan");
    let mut log = SystemEntryAuditLog::new();
    assert!(log.is_empty());
    assert_eq!(log.len(), 0);
    for index in 0..(MAX_SYSTEM_ENTRY_AUDIT_ENTRIES + 3) {
        log.record(plan.audit_entry(
            index as u64,
            SystemEntryAuditOutcome::Failed {
                failure: SystemEntryFailure::ProviderFault,
            },
        ));
    }
    assert_eq!(log.len(), MAX_SYSTEM_ENTRY_AUDIT_ENTRIES);
    assert_eq!(log.entries()[0].at_ms, 3);
    assert_eq!(
        log.entries().last().expect("last entry").at_ms,
        (MAX_SYSTEM_ENTRY_AUDIT_ENTRIES + 2) as u64
    );
}

#[test]
fn invalid_audit_metadata_and_serde_round_trip() {
    let mut bad_audit = replacement_request(RegistryValueState::Absent);
    bad_audit.audit.request_id = "  ".to_owned();
    assert_eq!(
        plan_task_manager_replacement(&bad_audit),
        Err(SystemEntryError::InvalidAudit)
    );

    let prior = RegistryValueState::present("%SystemRoot%\\System32\\Taskmgr.exe");
    let replace = plan_task_manager_replacement(&replacement_request(prior.clone()))
        .expect("valid replacement");
    let json = serde_json::to_string(&replace).expect("serialize replacement");
    assert_eq!(
        serde_json::from_str::<TaskManagerReplacementPlan>(&json).expect("deserialize replacement"),
        replace
    );
    let restore = plan_task_manager_restore(&restore_request(replace.rollback_record.clone()))
        .expect("valid restore");
    let json = serde_json::to_string(&restore).expect("serialize restore");
    assert_eq!(
        serde_json::from_str::<TaskManagerRestorePlan>(&json).expect("deserialize restore"),
        restore
    );
    let preferences = prefs(SystemEntryCapability::TaskManagerReplacement)
        .with_enabled(SystemEntryCapability::RunNewTask, true);
    let json = serde_json::to_string(&preferences).expect("serialize preferences");
    assert_eq!(
        serde_json::from_str::<SystemEntryPreferences>(&json).expect("deserialize preferences"),
        preferences
    );
    let confirmation = SystemEntryConfirmation::confirmed_for(&replace_action(), 7);
    let json = serde_json::to_string(&confirmation).expect("serialize confirmation");
    assert_eq!(
        serde_json::from_str::<SystemEntryConfirmation>(&json).expect("deserialize confirmation"),
        confirmation
    );
    assert_ne!(
        SystemEntryConfirmationToken::for_action(&replace_action(), 7),
        SystemEntryConfirmationToken::for_action(&restore_action(&prior), 7)
    );
    assert_ne!(
        SystemEntryConfirmationToken::for_action(&replace_action(), 7),
        SystemEntryConfirmationToken::for_action(&replace_action(), 8)
    );
}
