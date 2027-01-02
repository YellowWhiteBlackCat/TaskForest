//! test-intent: behavior
//!
//! PLAT-0905 Linux extended startup fixture parser tests: systemd timers,
//! cron user/system crontabs, XDG `.desktop` autostart fixtures, invalidation
//! detection from an explicit existence set, typed malformed/partial/empty
//! outcomes, bounded input/rows, and deterministic ordering.

use std::collections::BTreeSet;

use super::*;
use taskforest_core::core::startup::StartupScope;
use taskforest_core::core::startup_extensions::{
    MAX_STARTUP_EXTENSION_ROWS, StartupEnabledState, StartupExtensionAvailability,
    StartupExtensionKind, StartupExtensionSourceOutcome, StartupExtensionSourceSnapshot,
    StartupInvalidationReason, StartupSchedule, startup_scope_token,
};

fn targets(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn startup_extensions_systemd_timers_fixture_parses_valid_lines_deterministically() {
    let fixture = "\
NEXT                         LEFT       LAST                         PASSED    UNIT          ACTIVATES
Wed 2026-01-07 06:00:00 UTC  10h left   Tue 2026-01-06 06:00:00 UTC  14h ago   backup.timer  backup.service
# comment line
n/a                          -          n/a                          -         alpha.timer   alpha.service
2 timers listed.
";
    let existing = targets(&["backup.service", "alpha.service"]);
    let snapshot = parse_systemd_timers_fixture(fixture, StartupScope::User, &existing);
    assert_eq!(snapshot.kind, StartupExtensionKind::SystemdTimer);
    assert_eq!(
        snapshot.availability,
        StartupExtensionAvailability::Available
    );
    assert_eq!(snapshot.outcome, StartupExtensionSourceOutcome::Observed);
    assert_eq!(snapshot.malformed_lines, 0);
    assert!(!snapshot.truncated);
    assert_eq!(snapshot.rows.len(), 2);
    assert_eq!(
        snapshot.rows[0].identity.id.as_str(),
        "systemd-timer:user:alpha.timer"
    );
    assert_eq!(
        snapshot.rows[1].identity.id.as_str(),
        "systemd-timer:user:backup.timer"
    );
    for row in &snapshot.rows {
        assert_eq!(row.identity.kind, StartupExtensionKind::SystemdTimer);
        assert_eq!(row.identity.scope, StartupScope::User);
        assert_eq!(row.enabled, StartupEnabledState::Unknown);
        assert!(row.invalidation.is_none());
    }
    let StartupSchedule::SystemdTimer {
        next_elapse,
        activates_unit,
    } = &snapshot.rows[1].schedule
    else {
        panic!("expected systemd timer schedule");
    };
    assert!(
        next_elapse
            .as_deref()
            .is_some_and(|value| value.contains("Wed 2026-01-07"))
    );
    assert_eq!(activates_unit.as_deref(), Some("backup.service"));
    assert_eq!(snapshot.rows[1].identity.locator.as_str(), "backup.timer");

    let reversed = "\
n/a - n/a - alpha.timer alpha.service
Wed 2026-01-07 06:00:00 UTC 10h left Tue 2026-01-06 06:00:00 UTC 14h ago backup.timer backup.service
";
    let other = parse_systemd_timers_fixture(reversed, StartupScope::User, &existing);
    assert_eq!(other.rows, snapshot.rows);
}

#[test]
fn startup_extensions_systemd_timers_fixture_marks_missing_activation_and_malformed() {
    let existing = targets(&["alpha.service"]);
    let snapshot = parse_systemd_timers_fixture(
        "n/a - n/a - alpha.timer alpha.service\nn/a - n/a - ghost.timer ghost.service\ngarbage line\n",
        StartupScope::System,
        &existing,
    );
    assert_eq!(snapshot.outcome, StartupExtensionSourceOutcome::Partial);
    assert_eq!(snapshot.malformed_lines, 1);
    assert_eq!(snapshot.rows.len(), 2);
    let alpha = snapshot
        .rows
        .iter()
        .find(|row| row.identity.locator.as_str() == "alpha.timer")
        .expect("alpha row");
    let ghost = snapshot
        .rows
        .iter()
        .find(|row| row.identity.locator.as_str() == "ghost.timer")
        .expect("ghost row");
    assert!(alpha.invalidation.is_none());
    let marker = ghost.invalidation.as_ref().expect("activation marker");
    assert_eq!(marker.reason, StartupInvalidationReason::BackingUnitMissing);
    assert_eq!(marker.missing_target, "ghost.service");

    let malformed = parse_systemd_timers_fixture(
        "garbage line\nanother bad line\n",
        StartupScope::User,
        &existing,
    );
    assert_eq!(malformed.outcome, StartupExtensionSourceOutcome::Malformed);
    assert_eq!(
        malformed.availability,
        StartupExtensionAvailability::Available
    );
    assert_eq!(malformed.malformed_lines, 2);
    assert!(malformed.rows.is_empty());

    let empty = parse_systemd_timers_fixture(
        "NEXT LEFT LAST PASSED UNIT ACTIVATES\n",
        StartupScope::User,
        &existing,
    );
    assert_eq!(empty.outcome, StartupExtensionSourceOutcome::ObservedEmpty);
    assert_eq!(empty.availability, StartupExtensionAvailability::Available);
    assert!(empty.rows.is_empty());
    assert!(empty.is_available());
}

#[test]
fn startup_extensions_cron_user_fixture_parses_and_detects_missing_executable() {
    let fixture = "\
# user crontab
SHELL=/bin/bash
PATH=/usr/local/bin:/usr/bin
MAILTO=\"\"

0 3 * * * /usr/bin/backup --full
*/5 * * * * /opt/missing/tool --run
@reboot /usr/bin/boot
";
    let existing = targets(&["/usr/bin/backup", "/usr/bin/boot"]);
    let snapshot = parse_crontab_fixture(fixture, StartupScope::User, Some("alice"), &existing);
    assert_eq!(snapshot.kind, StartupExtensionKind::CronJob);
    assert_eq!(
        snapshot.availability,
        StartupExtensionAvailability::Available
    );
    assert_eq!(snapshot.outcome, StartupExtensionSourceOutcome::Observed);
    assert_eq!(snapshot.malformed_lines, 0);
    assert_eq!(snapshot.rows.len(), 3);
    for row in &snapshot.rows {
        assert_eq!(row.identity.kind, StartupExtensionKind::CronJob);
        assert_eq!(row.identity.scope, StartupScope::User);
        assert_eq!(row.enabled, StartupEnabledState::Enabled);
        assert_eq!(row.owner.user.as_deref(), Some("alice"));
        assert_eq!(row.identity.locator.as_str(), "crontab:user:alice");
    }
    let missing = snapshot
        .rows
        .iter()
        .find(|row| row.name == "tool")
        .expect("missing target row");
    let marker = missing.invalidation.as_ref().expect("missing executable");
    assert_eq!(marker.reason, StartupInvalidationReason::ExecutableMissing);
    assert_eq!(marker.missing_target, "/opt/missing/tool");
    let backup = snapshot
        .rows
        .iter()
        .find(|row| row.name == "backup")
        .expect("backup row");
    assert!(backup.invalidation.is_none());
    assert!(matches!(
        &backup.schedule,
        StartupSchedule::Cron { expression } if expression == "0 3 * * *"
    ));
    let reboot = snapshot
        .rows
        .iter()
        .find(|row| row.name == "boot")
        .expect("reboot row");
    assert!(matches!(
        &reboot.schedule,
        StartupSchedule::Cron { expression } if expression == "@reboot"
    ));

    let reversed = "\
@reboot /usr/bin/boot
*/5 * * * * /opt/missing/tool --run
0 3 * * * /usr/bin/backup --full
";
    let other = parse_crontab_fixture(reversed, StartupScope::User, Some("alice"), &existing);
    assert_eq!(other.rows, snapshot.rows);
}

#[test]
fn startup_extensions_cron_system_fixture_uses_user_field_and_reports_partial() {
    let fixture = "\
# /etc/crontab
0 1 * * * root /usr/sbin/cleanup --now
30 2 * * * backup /usr/local/bin/archive
not a valid cron line
";
    let existing = targets(&["/usr/sbin/cleanup", "/usr/local/bin/archive"]);
    let snapshot = parse_crontab_fixture(fixture, StartupScope::System, Some("ignored"), &existing);
    assert_eq!(snapshot.outcome, StartupExtensionSourceOutcome::Partial);
    assert_eq!(snapshot.malformed_lines, 1);
    assert_eq!(snapshot.rows.len(), 2);
    assert!(
        snapshot
            .rows
            .iter()
            .all(|row| row.identity.scope == StartupScope::System)
    );
    let cleanup = snapshot
        .rows
        .iter()
        .find(|row| row.name == "cleanup")
        .expect("cleanup row");
    assert_eq!(cleanup.owner.user.as_deref(), Some("root"));
    let archive = snapshot
        .rows
        .iter()
        .find(|row| row.name == "archive")
        .expect("archive row");
    assert_eq!(archive.owner.user.as_deref(), Some("backup"));

    let all_malformed =
        parse_crontab_fixture("not a cron line\n", StartupScope::System, None, &existing);
    assert_eq!(
        all_malformed.outcome,
        StartupExtensionSourceOutcome::Malformed
    );
    assert_eq!(all_malformed.malformed_lines, 1);

    let missing_user = parse_crontab_fixture(
        "0 1 * * * /usr/sbin/cleanup\n",
        StartupScope::System,
        None,
        &existing,
    );
    assert_eq!(
        missing_user.outcome,
        StartupExtensionSourceOutcome::Malformed
    );

    let reboot = parse_crontab_fixture(
        "@reboot root /usr/sbin/cleanup\n",
        StartupScope::System,
        None,
        &existing,
    );
    assert_eq!(reboot.rows.len(), 1);
    assert_eq!(reboot.rows[0].owner.user.as_deref(), Some("root"));
    assert!(matches!(
        &reboot.rows[0].schedule,
        StartupSchedule::Cron { expression } if expression == "@reboot"
    ));
}

#[test]
fn startup_extensions_cron_fixture_bounds_rows_and_input_deterministically() {
    let total = MAX_STARTUP_EXTENSION_ROWS + 5;
    let mut fixture = String::new();
    let mut existing = BTreeSet::new();
    for index in 0..total {
        fixture.push_str(&format!("0 0 * * * /usr/bin/tool-{index}\n"));
        existing.insert(format!("/usr/bin/tool-{index}"));
    }
    let snapshot = parse_crontab_fixture(&fixture, StartupScope::User, Some("alice"), &existing);
    assert_eq!(snapshot.rows.len(), MAX_STARTUP_EXTENSION_ROWS);
    assert!(snapshot.truncated);
    assert_eq!(snapshot.outcome, StartupExtensionSourceOutcome::Partial);
    for pair in snapshot.rows.windows(2) {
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
    let repeat = parse_crontab_fixture(&fixture, StartupScope::User, Some("alice"), &existing);
    assert_eq!(repeat, snapshot);

    let oversized = "0 0 * * * /usr/bin/x\n".repeat(80_000);
    let oversized_snapshot = parse_crontab_fixture(
        &oversized,
        StartupScope::User,
        Some("alice"),
        &targets(&["/usr/bin/x"]),
    );
    assert!(oversized_snapshot.truncated);
    assert_eq!(oversized_snapshot.rows.len(), MAX_STARTUP_EXTENSION_ROWS);
    assert_eq!(
        oversized_snapshot.outcome,
        StartupExtensionSourceOutcome::Partial
    );
}

#[test]
fn startup_extensions_xdg_autostart_fixture_parses_states_and_missing_executable() {
    let existing = targets(&["/usr/bin/taskforest-fixture"]);
    let path = "/home/<user>/.config/autostart/taskforest-fixture.desktop";
    let valid = parse_xdg_autostart_fixture(
        path,
        "[Desktop Entry]\nType=Application\nName=TaskForest Fixture\nExec=/usr/bin/taskforest-fixture --autostart %u\n",
        StartupScope::User,
        Some("alice"),
        &existing,
    );
    assert_eq!(valid.outcome, StartupExtensionSourceOutcome::Observed);
    assert_eq!(valid.availability, StartupExtensionAvailability::Available);
    assert_eq!(valid.rows.len(), 1);
    let row = &valid.rows[0];
    assert_eq!(row.identity.kind, StartupExtensionKind::XdgAutostart);
    assert_eq!(row.identity.scope, StartupScope::User);
    assert_eq!(
        row.identity.id.as_str(),
        "xdg-autostart:user:taskforest-fixture.desktop"
    );
    assert_eq!(row.identity.locator.as_str(), path);
    assert_eq!(row.name, "TaskForest Fixture");
    assert_eq!(row.schedule, StartupSchedule::LoginAutostart);
    assert_eq!(row.enabled, StartupEnabledState::Enabled);
    assert!(row.invalidation.is_none());
    assert_eq!(row.owner.user.as_deref(), Some("alice"));

    let missing = parse_xdg_autostart_fixture(
        "/etc/xdg/autostart/missing.desktop",
        "[Desktop Entry]\nName=Missing App\nExec=/opt/missing/app --flag\n",
        StartupScope::System,
        None,
        &existing,
    );
    let missing_row = &missing.rows[0];
    assert_eq!(missing_row.enabled, StartupEnabledState::Enabled);
    let marker = missing_row
        .invalidation
        .as_ref()
        .expect("missing executable");
    assert_eq!(marker.reason, StartupInvalidationReason::ExecutableMissing);
    assert_eq!(marker.missing_target, "/opt/missing/app");

    for (text, expected) in [
        (
            "[Desktop Entry]\nName=Hidden App\nExec=/usr/bin/taskforest-fixture\nHidden=true\n",
            StartupEnabledState::Disabled,
        ),
        (
            "[Desktop Entry]\nName=NoDisplay App\nExec=/usr/bin/taskforest-fixture\nNoDisplay=true\n",
            StartupEnabledState::Disabled,
        ),
        (
            "[Desktop Entry]\nName=Gnome App\nExec=/usr/bin/taskforest-fixture\nX-GNOME-Autostart-enabled=false\n",
            StartupEnabledState::Disabled,
        ),
    ] {
        let snapshot =
            parse_xdg_autostart_fixture(path, text, StartupScope::User, Some("alice"), &existing);
        assert_eq!(snapshot.rows.len(), 1);
        assert_eq!(snapshot.rows[0].enabled, expected);
        assert!(snapshot.rows[0].invalidation.is_none());
    }
}

#[test]
fn startup_extensions_xdg_malformed_and_batch_rows_are_typed() {
    let existing = targets(&["/usr/bin/demo"]);
    let good = XdgAutostartFixture {
        path: "/home/<user>/.config/autostart/demo.desktop",
        text: "[Desktop Entry]\nName=Demo\nExec=/usr/bin/demo\n",
        scope: StartupScope::User,
        owner: Some("alice"),
    };
    let bad = XdgAutostartFixture {
        path: "/home/<user>/.config/autostart/bad.desktop",
        text: "[Desktop Entry]\nType=Application\n",
        scope: StartupScope::User,
        owner: Some("alice"),
    };
    let partial = parse_xdg_autostart_fixtures(&[good, bad], &existing);
    assert_eq!(partial.outcome, StartupExtensionSourceOutcome::Partial);
    assert_eq!(partial.malformed_lines, 1);
    assert_eq!(partial.rows.len(), 1);

    let malformed = parse_xdg_autostart_fixture(
        "/home/<user>/.config/autostart/empty.desktop",
        "",
        StartupScope::User,
        None,
        &existing,
    );
    assert_eq!(malformed.outcome, StartupExtensionSourceOutcome::Malformed);
    assert!(malformed.rows.is_empty());

    let empty = parse_xdg_autostart_fixtures(&[], &existing);
    assert_eq!(empty.outcome, StartupExtensionSourceOutcome::ObservedEmpty);
    assert_eq!(empty.availability, StartupExtensionAvailability::Available);
    assert!(empty.rows.is_empty());
}

#[test]
fn startup_extensions_fixture_bounds_apply_to_timers_and_xdg() {
    let repeated = "n/a - n/a - backup.timer backup.service\n".repeat(80_000);
    let timer =
        parse_systemd_timers_fixture(&repeated, StartupScope::User, &targets(&["backup.service"]));
    assert!(timer.truncated);
    assert_eq!(timer.rows.len(), MAX_STARTUP_EXTENSION_ROWS);
    assert_eq!(timer.outcome, StartupExtensionSourceOutcome::Partial);

    let huge_text = format!(
        "[Desktop Entry]\nName=Big\nExec=/usr/bin/big\n#{}",
        "x".repeat(MAX_STARTUP_EXTENSION_FIXTURE_BYTES + 128)
    );
    let xdg = parse_xdg_autostart_fixture(
        "/home/<user>/.config/autostart/big.desktop",
        &huge_text,
        StartupScope::User,
        None,
        &targets(&["/usr/bin/big"]),
    );
    assert!(xdg.truncated);
    assert_eq!(xdg.rows.len(), 1);
    assert_eq!(xdg.outcome, StartupExtensionSourceOutcome::Partial);
}

#[test]
fn startup_extensions_empty_observed_is_distinct_from_unavailable_source() {
    let existing = targets(&[]);
    let timer = parse_systemd_timers_fixture("", StartupScope::User, &existing);
    let cron = parse_crontab_fixture(
        "# only comment\n\nSHELL=/bin/sh\n",
        StartupScope::User,
        None,
        &existing,
    );
    let xdg = parse_xdg_autostart_fixtures(&[], &existing);
    for snapshot in [timer, cron, xdg] {
        assert_eq!(
            snapshot.outcome,
            StartupExtensionSourceOutcome::ObservedEmpty
        );
        assert_eq!(
            snapshot.availability,
            StartupExtensionAvailability::Available
        );
        assert!(snapshot.is_empty_observed());
        assert!(snapshot.is_available());
        assert!(snapshot.rows.is_empty());
    }
    for availability in [
        StartupExtensionAvailability::MissingObservation,
        StartupExtensionAvailability::PermissionDenied,
        StartupExtensionAvailability::Unsupported,
        StartupExtensionAvailability::ExternalBlocked,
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
        assert!(!unavailable.is_empty_observed());
        assert!(!unavailable.is_available());
    }
}
