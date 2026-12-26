// test-intent: behavior
//! Both NSH products declare an explicit binding decision for every shared
//! command, and the declared Alt+digit page strokes match the registered
//! host keymaps.

use taskmanager_application::CommandId;
#[cfg_attr(
    not(test),
    allow(unused_imports, reason = "shared headless harness wiring")
)]
use taskmanager_ui_contract::{Binding, coverage_report, drift_findings, empty_binding_tokens};

#[cfg_attr(
    not(test),
    allow(unused_imports, reason = "shared headless harness wiring")
)]
use super::{GlobalHost, binding_declaration, declared_binding, is_wired};

const PAGE_COMMANDS: [CommandId; 7] = [
    CommandId::ShowPerformance,
    CommandId::ShowApplications,
    CommandId::ShowServices,
    CommandId::ShowSystem,
    CommandId::ShowStartup,
    CommandId::ShowUsers,
    CommandId::ShowAppHistory,
];
const PAGE_STROKES: [&str; 7] = [
    "alt+1", "alt+2", "alt+3", "alt+4", "alt+5", "alt+6", "alt+7",
];

#[test]
fn both_hosts_cover_every_command_without_drift_or_empty_tokens() {
    for host in [GlobalHost::Desktop, GlobalHost::Terminal] {
        let decl = binding_declaration(host);
        let report = coverage_report(&decl);
        assert!(drift_findings(&report).is_empty(), "{host:?}: {report:?}");
        assert!(
            empty_binding_tokens(&decl).is_empty(),
            "{host:?}: a bound entry must never carry an empty token"
        );
    }
}

#[test]
fn alt_digit_page_shortcuts_are_wired_identically_on_both_hosts() {
    let desktop = binding_declaration(GlobalHost::Desktop);
    let terminal = binding_declaration(GlobalHost::Terminal);
    for (index, command) in PAGE_COMMANDS.into_iter().enumerate() {
        let expected = PAGE_STROKES[index];
        for (host, decl) in [
            (GlobalHost::Desktop, &desktop),
            (GlobalHost::Terminal, &terminal),
        ] {
            assert_eq!(
                declared_binding(decl, command),
                Binding::Key(expected),
                "{host:?}: {command:?} must bind the owner page chord"
            );
            assert!(
                is_wired(host, command, expected),
                "{host:?}: {expected} must be registered in the host keymap"
            );
        }
    }
}

#[test]
fn every_global_declaration_token_is_a_registered_host_keystroke() {
    for host in [GlobalHost::Desktop, GlobalHost::Terminal] {
        let decl = binding_declaration(host);
        for entry in &decl.entries {
            if let Binding::Key(token) = entry.binding
                && super::global_action_for(entry.command).is_some()
            {
                assert!(
                    is_wired(host, entry.command, token),
                    "{host:?}: {command:?} declares an unregistered stroke {token}",
                    command = entry.command
                );
            }
        }
    }
}

#[test]
fn desktop_only_surface_commands_are_deliberately_unbound_on_terminal() {
    let desktop = binding_declaration(GlobalHost::Desktop);
    let terminal = binding_declaration(GlobalHost::Terminal);
    for command in [
        CommandId::ShowAlerts,
        CommandId::ShowContainers,
        CommandId::ShowHealth,
    ] {
        assert!(
            matches!(declared_binding(&desktop, command), Binding::Key(_)),
            "{command:?} is wired on the desktop host"
        );
        assert_eq!(
            declared_binding(&terminal, command),
            Binding::Unbound,
            "{command:?} has no terminal surface and must be explicitly unbound"
        );
    }
}
