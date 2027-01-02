//! Behavior tests for the Windows entry-integration fixture seam: pure
//! registry fixture parsing/write/restore/post-state verification and hotkey
//! registration fixture validation. No real registry, hotkey, or process I/O.

use super::hotkey_fixture::*;
use super::registry_fixture::*;
use taskforest_core::core::system_entry::{
    HotkeyChord, HotkeyChordError, RegistryHive, RegistryValueState, SystemEntryPlatform,
    TaskManagerEntryLocation,
};

fn location() -> TaskManagerEntryLocation {
    TaskManagerEntryLocation::new(
        RegistryHive::LocalMachine,
        "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options\\taskmgr.exe",
        "Debugger",
    )
}

fn read(text: &str) -> RegistryFixtureRead {
    RegistryFixtureRead::FixtureText(text.to_owned())
}

fn fixture_with_prior(handler: &str) -> String {
    format!(
        "# Task Manager entry fixture\nHKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options\\taskmgr.exe|Debugger|{}\n",
        handler
    )
}

#[test]
fn registry_fixture_parses_entries_and_renders_round_trip() {
    let text = "\
# comment
; another comment
HKCU\\Software\\Example|Value|data with spaces
HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options\\taskmgr.exe|Debugger|C:\\Windows\\System32\\Taskmgr.exe
";
    let snapshot = parse_registry_fixture(&read(text)).expect("valid fixture");
    assert_eq!(snapshot.entries().len(), 2);
    let taskmgr = location();
    assert_eq!(
        snapshot.get(&taskmgr),
        RegistryValueState::present("C:\\Windows\\System32\\Taskmgr.exe")
    );
    assert!(snapshot.contains_key(taskmgr.hive, &taskmgr.key_path));
    assert!(
        snapshot
            .require_key(taskmgr.hive, &taskmgr.key_path)
            .is_ok()
    );
    let hkcu =
        TaskManagerEntryLocation::new(RegistryHive::CurrentUser, "software\\example", "VALUE");
    assert_eq!(
        snapshot.get(&hkcu),
        RegistryValueState::present("data with spaces")
    );
    let rendered = snapshot.render();
    let reparsed = parse_registry_fixture_text(&rendered).expect("rendered fixture parses");
    assert_eq!(reparsed, snapshot);
}

#[test]
fn registry_fixture_reports_malformed_permission_and_missing_key() {
    assert_eq!(
        parse_registry_fixture(&RegistryFixtureRead::PermissionDenied),
        Err(RegistryFixtureError::PermissionDenied)
    );
    assert_eq!(
        parse_registry_fixture(&RegistryFixtureRead::MissingKey),
        Err(RegistryFixtureError::MissingKey { key_path: None })
    );
    let snapshot =
        parse_registry_fixture_text("HKCU\\Software\\Only|Value|data\n").expect("valid fixture");
    assert_eq!(
        snapshot.require_key(RegistryHive::LocalMachine, "SOFTWARE\\Missing",),
        Err(RegistryFixtureError::MissingKey {
            key_path: Some("SOFTWARE\\Missing".to_owned()),
        })
    );

    let malformed_cases = [
        (
            "missing delimiters\n",
            RegistryFixtureLineIssue::MissingFields,
        ),
        (
            "HKCU\\Software|Value\n",
            RegistryFixtureLineIssue::MissingFields,
        ),
        (
            "UNKNOWN\\Software|Value|data\n",
            RegistryFixtureLineIssue::UnknownHive,
        ),
        (
            "HKCU\\|Value|data\n",
            RegistryFixtureLineIssue::EmptyKeyPath,
        ),
        (
            "HKCU\\Software||data\n",
            RegistryFixtureLineIssue::EmptyValueName,
        ),
        (
            "HKCU\\ Software|Value|data\n",
            RegistryFixtureLineIssue::WhitespacePadding,
        ),
        (
            "HKCU\\Software| Value |data\n",
            RegistryFixtureLineIssue::WhitespacePadding,
        ),
        (
            "HKCU\\Software|Value|bad\tline\n",
            RegistryFixtureLineIssue::ControlCharacter,
        ),
        (
            "HKCU\\Soft*ware|Value|data\n",
            RegistryFixtureLineIssue::Wildcard,
        ),
        (
            "HKCU\\Software|Val?ue|data\n",
            RegistryFixtureLineIssue::Wildcard,
        ),
    ];
    for (text, issue) in malformed_cases {
        let error = parse_registry_fixture_text(text).expect_err("malformed fixture rejected");
        assert!(
            matches!(error, RegistryFixtureError::MalformedLine { issue: actual, .. } if actual == issue),
            "unexpected malformed outcome for {text:?}: {error:?}"
        );
    }

    let long_line = format!(
        "HKCU\\Software|Value|{}\n",
        "x".repeat(MAX_REGISTRY_FIXTURE_LINE_CHARS)
    );
    assert!(matches!(
        parse_registry_fixture_text(&long_line),
        Err(RegistryFixtureError::LineTooLong { .. })
    ));

    let duplicate = "HKCU\\Software|Value|one\nhkcu\\software|value|two\n";
    assert!(matches!(
        parse_registry_fixture_text(duplicate),
        Err(RegistryFixtureError::DuplicateValue { line: 2, .. })
    ));
}

#[test]
fn registry_write_and_restore_are_reversible_and_verify_post_state() {
    let prior_handler = "C:\\Windows\\System32\\Taskmgr.exe";
    let initial = fixture_with_prior(prior_handler);
    let initial_snapshot = parse_registry_fixture(&read(&initial)).expect("initial fixture");
    let target = location();
    let replacement = "C:\\Program Files\\TaskForest\\taskforest.exe";

    let write = plan_registry_write_from_fixture(
        &read(&initial),
        &target,
        RegistryValueState::present(replacement),
    )
    .expect("write plan");
    assert!(write.key_present_before);
    assert_eq!(
        write.prior_value,
        RegistryValueState::present(prior_handler)
    );
    assert_eq!(
        write.expected_post_state,
        RegistryValueState::present(replacement)
    );
    assert_eq!(
        write.operations,
        vec![RegistryFixtureOperation::SetValue {
            location: target.clone(),
            data: replacement.to_owned(),
        }]
    );
    assert_eq!(
        write.rollback_operations,
        vec![RegistryFixtureOperation::SetValue {
            location: target.clone(),
            data: prior_handler.to_owned(),
        }]
    );

    let after_write = apply_registry_fixture_operations(&initial_snapshot, &write.operations);
    let after_write_text = after_write.render();
    assert_eq!(
        verify_registry_fixture_post_state(
            &read(&after_write_text),
            &target,
            &RegistryValueState::present(replacement),
        ),
        Ok(RegistryValueState::present(replacement))
    );
    assert_eq!(
        verify_registry_fixture_post_state(
            &read(&after_write_text),
            &target,
            &RegistryValueState::present(prior_handler),
        ),
        Err(RegistryFixtureError::PostStateMismatch {
            expected: RegistryValueState::present(prior_handler),
            actual: RegistryValueState::present(replacement),
        })
    );

    let restore =
        plan_registry_restore_from_fixture(&read(&after_write_text), &write).expect("restore plan");
    assert_eq!(
        restore.new_value,
        RegistryValueState::present(prior_handler)
    );
    assert_eq!(
        restore.operations,
        vec![RegistryFixtureOperation::SetValue {
            location: target.clone(),
            data: prior_handler.to_owned(),
        }]
    );
    let after_restore = apply_registry_fixture_operations(&after_write, &restore.operations);
    let after_restore_text = after_restore.render();
    assert_eq!(
        verify_registry_fixture_post_state(
            &read(&after_restore_text),
            &target,
            &RegistryValueState::present(prior_handler),
        ),
        Ok(RegistryValueState::present(prior_handler))
    );
    assert_eq!(
        parse_registry_fixture_text(&after_restore_text)
            .expect("restored fixture")
            .get(&target),
        RegistryValueState::present(prior_handler)
    );
}

#[test]
fn registry_write_from_absent_prior_restores_by_deleting_value() {
    let empty = RegistryFixtureRead::FixtureText(String::new());
    let target = location();
    let replacement = "C:\\Program Files\\TaskForest\\taskforest.exe";
    let write =
        plan_registry_write_from_fixture(&empty, &target, RegistryValueState::present(replacement))
            .expect("write plan on empty fixture");
    assert!(!write.key_present_before);
    assert_eq!(write.prior_value, RegistryValueState::Absent);
    assert_eq!(
        write.rollback_operations,
        vec![RegistryFixtureOperation::DeleteValue {
            location: target.clone(),
        }]
    );
    let after_write = apply_registry_fixture_operations(
        &parse_registry_fixture(&empty).expect("empty snapshot"),
        &write.operations,
    );
    assert_eq!(
        after_write.get(&target),
        RegistryValueState::present(replacement)
    );
    let restore = plan_registry_restore(&after_write, &write).expect("restore plan");
    let after_restore = apply_registry_fixture_operations(&after_write, &restore.operations);
    assert_eq!(after_restore.get(&target), RegistryValueState::Absent);
    assert_eq!(
        verify_registry_fixture_post_state(
            &read(&after_restore.render()),
            &target,
            &RegistryValueState::Absent,
        ),
        Ok(RegistryValueState::Absent)
    );
}

#[test]
fn registry_restore_refuses_changed_state_and_propagates_read_outcomes() {
    let target = location();
    let initial = fixture_with_prior("C:\\Windows\\System32\\Taskmgr.exe");
    let write = plan_registry_write_from_fixture(
        &read(&initial),
        &target,
        RegistryValueState::present("C:\\Program Files\\TaskForest\\taskforest.exe"),
    )
    .expect("write plan");
    let changed = fixture_with_prior("C:\\Windows\\System32\\Other.exe");
    let changed_snapshot = parse_registry_fixture(&read(&changed)).expect("changed fixture");
    assert_eq!(
        plan_registry_restore(&changed_snapshot, &write),
        Err(RegistryFixtureError::StateChanged {
            expected: write.new_value.clone(),
            actual: RegistryValueState::present("C:\\Windows\\System32\\Other.exe"),
        })
    );
    assert_eq!(
        plan_registry_restore_from_fixture(&RegistryFixtureRead::PermissionDenied, &write),
        Err(RegistryFixtureError::PermissionDenied)
    );
    assert_eq!(
        plan_registry_restore_from_fixture(&RegistryFixtureRead::MissingKey, &write),
        Err(RegistryFixtureError::MissingKey { key_path: None })
    );
    assert!(matches!(
        plan_registry_write_from_fixture(
            &read("broken line\n"),
            &target,
            RegistryValueState::Absent,
        ),
        Err(RegistryFixtureError::MalformedLine { line: 1, .. })
    ));
    assert_eq!(
        verify_registry_fixture_post_state(
            &RegistryFixtureRead::PermissionDenied,
            &target,
            &RegistryValueState::Absent,
        ),
        Err(RegistryFixtureError::PermissionDenied)
    );
}

#[test]
fn hotkey_fixture_parses_and_validates_registration_conflicts() {
    let fixture = "\
# existing global hotkeys
OtherApp|Ctrl+Alt+T
TaskForest|Ctrl+Shift+Space
";
    let parsed = parse_hotkey_fixture(&HotkeyFixtureRead::FixtureText(fixture.to_owned()))
        .expect("valid hotkey fixture");
    assert_eq!(parsed.entries().len(), 2);

    let conflict = HotkeyChord::parse("Ctrl+Alt+T").expect("valid chord");
    assert_eq!(
        validate_hotkey_registration_fixture(
            SystemEntryPlatform::Windows,
            &HotkeyFixtureRead::FixtureText(fixture.to_owned()),
            &conflict,
        ),
        Err(HotkeyFixtureError::Conflict {
            chord: conflict,
            owner: "OtherApp".to_owned(),
        })
    );

    let proposed = HotkeyChord::parse("Ctrl+Alt+K").expect("valid chord");
    let validation = validate_hotkey_registration_fixture(
        SystemEntryPlatform::Windows,
        &HotkeyFixtureRead::FixtureText(fixture.to_owned()),
        &proposed,
    )
    .expect("conflict-free chord");
    assert_eq!(validation.platform, SystemEntryPlatform::Windows);
    assert_eq!(validation.chord, proposed);
    assert!(validation.conflict_free);
    assert_eq!(validation.existing_registrations, 2);
    assert!(validation.release_on_disable);
    assert!(!validation.uses_low_level_keyboard_hook);

    assert_eq!(
        validate_hotkey_registration_fixture(
            SystemEntryPlatform::Windows,
            &HotkeyFixtureRead::PermissionDenied,
            &proposed,
        ),
        Err(HotkeyFixtureError::PermissionDenied)
    );
    assert_eq!(
        validate_hotkey_registration_fixture(
            SystemEntryPlatform::Linux,
            &HotkeyFixtureRead::FixtureText(fixture.to_owned()),
            &proposed,
        ),
        Err(HotkeyFixtureError::Unsupported {
            platform: SystemEntryPlatform::Linux,
        })
    );
    assert_eq!(
        validate_hotkey_registration_fixture(
            SystemEntryPlatform::MacOs,
            &HotkeyFixtureRead::FixtureText(fixture.to_owned()),
            &proposed,
        ),
        Err(HotkeyFixtureError::Unsupported {
            platform: SystemEntryPlatform::MacOs,
        })
    );
}

#[test]
fn hotkey_fixture_reports_malformed_lines_and_invalid_chords() {
    let malformed_cases = [
        ("missing separator\n", HotkeyFixtureLineIssue::MissingFields),
        ("|Ctrl+Alt+K\n", HotkeyFixtureLineIssue::EmptyOwner),
        (
            "OtherApp |Ctrl+Alt+T\n",
            HotkeyFixtureLineIssue::WhitespacePadding,
        ),
        (
            "OtherApp| Ctrl+Alt+T\n",
            HotkeyFixtureLineIssue::WhitespacePadding,
        ),
        (
            "OtherApp|Ctrl+Alt+T\nbad\0line|Ctrl+Alt+T\n",
            HotkeyFixtureLineIssue::ControlCharacter,
        ),
    ];
    for (text, issue) in malformed_cases {
        let error = parse_hotkey_fixture(&HotkeyFixtureRead::FixtureText(text.to_owned()))
            .expect_err("malformed hotkey fixture rejected");
        assert!(
            matches!(error, HotkeyFixtureError::MalformedLine { issue: actual, .. } if actual == issue),
            "unexpected hotkey fixture outcome for {text:?}: {error:?}"
        );
    }

    let invalid = parse_hotkey_fixture(&HotkeyFixtureRead::FixtureText(
        "OtherApp|Shift+A\n".to_owned(),
    ))
    .expect_err("invalid chord rejected");
    assert_eq!(
        invalid,
        HotkeyFixtureError::InvalidChord {
            line: Some(1),
            issue: HotkeyChordError::ModifierRequired,
        }
    );
    assert_eq!(
        parse_hotkey_fixture(&HotkeyFixtureRead::FixtureText(
            "OtherApp|Ctrl+Shift+Esc\n".to_owned()
        )),
        Err(HotkeyFixtureError::InvalidChord {
            line: Some(1),
            issue: HotkeyChordError::ReservedChord,
        })
    );
    let long_line = format!("OtherApp|{}\n", "x".repeat(MAX_HOTKEY_FIXTURE_LINE_CHARS));
    assert!(matches!(
        parse_hotkey_fixture(&HotkeyFixtureRead::FixtureText(long_line)),
        Err(HotkeyFixtureError::LineTooLong { .. })
    ));
}
