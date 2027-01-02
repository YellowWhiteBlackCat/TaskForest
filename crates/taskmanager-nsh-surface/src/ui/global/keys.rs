//! These rows both register host keymaps and describe them in Help.

use nsh_core::element::try_apple_keys;
use taskmanager_application::i18n::t;
use taskmanager_shell::page_help;

use super::GlobalHost;
use crate::bridge::GlobalAction;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub stroke: &'static str,
    pub action: GlobalAction,
    pub while_editing: bool,
}

#[derive(Clone, Copy)]
pub(super) struct KeyRow {
    pub keys: &'static str,
    pub label: &'static str,
    pub description: Option<&'static str>,
    pub on: GlobalAction,
    bind: &'static [(&'static str, bool)],
}

pub(super) fn key_rows(host: GlobalHost) -> Vec<KeyRow> {
    let (search, bind): (_, &[_]) = match host {
        GlobalHost::Desktop if try_apple_keys().unwrap_or(false) => ("⌘F", &[("mod+f", false)]),
        GlobalHost::Desktop => ("Ctrl+F", &[("mod+f", false)]),
        GlobalHost::Terminal => ("Ctrl+F · /", &[("ctrl+f", false), ("/", false)]),
    };
    let mut rows = vec![
        KeyRow {
            keys: "F1 / ?",
            label: "settings.keyboard",
            description: None,
            on: GlobalAction::Help,
            bind: &[("f1", true), ("shift+/", false)],
        },
        KeyRow {
            keys: "F2",
            label: "tab.settings",
            description: None,
            on: GlobalAction::Settings,
            bind: &[("f2", false)],
        },
        KeyRow {
            keys: search,
            label: "settings.keys_search",
            description: Some("help.search_scope"),
            on: GlobalAction::Search,
            bind,
        },
        KeyRow {
            keys: "C",
            label: "proc.choose_columns",
            description: Some("command.show_applications.description"),
            on: GlobalAction::Columns,
            bind: &[("shift+c", false)],
        },
        KeyRow {
            keys: "F5",
            label: "settings.keys_refresh",
            description: None,
            on: GlobalAction::Refresh,
            bind: &[("f5", false)],
        },
        KeyRow {
            keys: "Ctrl+A",
            label: "about.system_information",
            description: None,
            on: GlobalAction::SystemInformation,
            bind: &[("ctrl+a", false)],
        },
    ];
    if host == GlobalHost::Desktop {
        rows.push(KeyRow {
            keys: "F4",
            label: "saved_views.title",
            description: Some("saved_views.help"),
            on: GlobalAction::SavedViews,
            bind: &[("f4", false)],
        });
        rows.push(KeyRow {
            keys: "Alt+8",
            label: "tab.alerts",
            description: None,
            on: GlobalAction::Alerts,
            bind: &[("alt+8", false)],
        });
        rows.push(KeyRow {
            keys: "Alt+9",
            label: "tab.containers",
            description: Some("containers.header"),
            on: GlobalAction::Containers,
            bind: &[("alt+9", false)],
        });
        rows.push(KeyRow {
            keys: "Alt+0",
            label: "health.title",
            description: Some("health.system_health_alerts"),
            on: GlobalAction::Health,
            bind: &[("alt+0", false)],
        });
    }
    rows
}

/// The actual NSH keystrokes, not the complete application router's
/// contract. Pages use the owner table and are never spelled twice.
#[must_use]
pub fn shortcuts(host: GlobalHost) -> Vec<Shortcut> {
    let mut output: Vec<_> = page_help()
        .into_iter()
        .map(|page| Shortcut {
            stroke: page.shortcut,
            action: GlobalAction::Page(page.page),
            while_editing: host == GlobalHost::Desktop,
        })
        .collect();
    output.extend(key_rows(host).into_iter().flat_map(|row| {
        row.bind
            .iter()
            .map(move |&(stroke, while_editing)| Shortcut {
                stroke,
                action: row.on,
                while_editing,
            })
    }));
    output
}

pub(crate) fn settings_hint(host: GlobalHost) -> String {
    let pages = page_help();
    let pages = pages
        .first()
        .zip(pages.last())
        .map_or_else(String::new, |(first, last)| {
            format!(
                "{}…{} {}",
                first.shortcut,
                last.shortcut,
                t("settings.keys_pages")
            )
        });
    let rows = key_rows(host);
    let mut hints = vec![pages];
    for row in rows
        .iter()
        .filter(|row| matches!(row.on, GlobalAction::Search | GlobalAction::Refresh))
    {
        hints.push(format!("{} {}", row.keys, t(row.label)));
    }
    hints.join(" · ")
}

/// A terminal-only shortcut row that the TUI root binds locally rather than
/// through the shared desktop `GlobalAction` table.
pub(super) struct TerminalHelpRow {
    pub(super) keys: &'static str,
    pub(super) label: &'static str,
    pub(super) description: Option<&'static str>,
}

pub(super) const TERMINAL_HELP_ROWS: &[TerminalHelpRow] = &[
    TerminalHelpRow {
        keys: "p",
        label: "settings.keys_pause",
        description: Some("command.toggle_pause.description"),
    },
    TerminalHelpRow {
        keys: "F8",
        label: "workbench.title",
        description: None,
    },
    TerminalHelpRow {
        keys: "F7",
        label: "settings.mode",
        description: None,
    },
    TerminalHelpRow {
        keys: "F",
        label: "common.follow",
        description: None,
    },
    TerminalHelpRow {
        keys: "k",
        label: "proc.signals",
        description: Some("proc.signal_review_body"),
    },
];

pub(super) const fn contextual_rows(
    host: GlobalHost,
) -> [(&'static str, &'static str, Option<&'static str>); 4] {
    [
        ("Esc", "settings.keys_close", None),
        (
            "↑ / ↓ · PgUp / PgDn",
            "settings.keys_select",
            Some("help.list_scope"),
        ),
        (
            "Delete",
            "settings.keys_end_task",
            Some("command.end_task.description"),
        ),
        (
            match host {
                GlobalHost::Desktop => "Shift+F10",
                GlobalHost::Terminal => "F9",
            },
            "common.actions",
            Some(match host {
                GlobalHost::Desktop => "help.desktop_actions_scope",
                GlobalHost::Terminal => "help.terminal_actions_scope",
            }),
        ),
    ]
}
