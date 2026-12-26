//! Common columns of the native Startup and Users tables. These are
//! independent cells, not a host-specific concatenation or sort policy.

use taskforest_core::core::session::SessionFamilyFact;
use taskforest_core::core::startup::StartupSource;
use taskmanager_application::AppPage;
use taskmanager_application::i18n::{session_family_label, t};
use taskmanager_shell::presentation::MISSING_VALUE;
use taskmanager_shell::{InfoSortCol, InfoTable, SortDir};

use super::super::{ListRow, PageKind, Session};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InventoryFacts {
    Startup {
        impact: String,
        source: StartupSource,
        command: String,
    },
    Session {
        id: String,
        seat: Option<String>,
        tty: Option<String>,
        family: SessionFamilyFact,
        logon: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InventoryColumn {
    StartupStatus,
    StartupName,
    StartupImpact,
    StartupSource,
    StartupCommand,
    SessionId,
    User,
    Seat,
    Tty,
    Family,
    Logon,
}

impl InventoryColumn {
    const STARTUP: [Self; 5] = [
        Self::StartupStatus,
        Self::StartupName,
        Self::StartupImpact,
        Self::StartupSource,
        Self::StartupCommand,
    ];
    const SESSIONS: [Self; 6] = [
        Self::SessionId,
        Self::User,
        Self::Seat,
        Self::Tty,
        Self::Family,
        Self::Logon,
    ];

    #[must_use]
    pub const fn for_page(page: PageKind) -> &'static [Self] {
        match page {
            PageKind::Startup => &Self::STARTUP,
            PageKind::Users => &Self::SESSIONS,
            _ => &[],
        }
    }

    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::StartupStatus => "common.status",
            Self::StartupName => "common.name",
            Self::StartupImpact => "startup.impact",
            Self::StartupSource => "startup.source",
            Self::StartupCommand => "startup.command",
            Self::SessionId => "users.session",
            Self::User => "common.user",
            Self::Seat => "users.seat",
            Self::Tty => "users.tty",
            Self::Family => "users.family",
            Self::Logon => "users.logon",
        }
    }

    #[must_use]
    pub const fn sort(self) -> Option<InfoSortCol> {
        match self {
            Self::StartupStatus => Some(InfoSortCol::Status),
            Self::StartupName | Self::User => Some(InfoSortCol::Name),
            Self::SessionId => Some(InfoSortCol::Session),
            Self::Seat => Some(InfoSortCol::Seat),
            _ => None,
        }
    }

    #[must_use]
    pub fn heading(self, sort: Option<(InfoSortCol, SortDir)>) -> String {
        let label = t(self.label_key());
        match sort.filter(|(column, _)| Some(*column) == self.sort()) {
            Some((_, SortDir::Asc)) => format!("{label} ↑"),
            Some((_, SortDir::Desc)) => format!("{label} ↓"),
            None => label.to_owned(),
        }
    }

    #[must_use]
    pub fn value(self, row: &ListRow) -> &str {
        match (self, &row.inventory_facts) {
            (Self::StartupStatus, Some(InventoryFacts::Startup { .. })) => t(if row.enabled {
                "common.enabled"
            } else {
                "common.disabled"
            }),
            (Self::StartupName, Some(InventoryFacts::Startup { .. }))
            | (Self::User, Some(InventoryFacts::Session { .. })) => observed(&row.title),
            (Self::StartupImpact, Some(InventoryFacts::Startup { impact, .. })) => impact,
            (Self::StartupSource, Some(InventoryFacts::Startup { source, .. })) => source.as_str(),
            (Self::StartupCommand, Some(InventoryFacts::Startup { command, .. })) => {
                observed(command)
            }
            (Self::SessionId, Some(InventoryFacts::Session { id, .. })) => observed(id),
            (Self::Seat, Some(InventoryFacts::Session { seat, .. })) => {
                seat.as_deref().map_or(MISSING_VALUE, observed)
            }
            (Self::Tty, Some(InventoryFacts::Session { tty, .. })) => {
                tty.as_deref().map_or(MISSING_VALUE, observed)
            }
            (Self::Family, Some(InventoryFacts::Session { family, .. })) => {
                session_family_label(*family)
            }
            (Self::Logon, Some(InventoryFacts::Session { logon, .. })) => {
                logon.as_deref().map_or(MISSING_VALUE, observed)
            }
            _ => MISSING_VALUE,
        }
    }
}

fn observed(s: &str) -> &str {
    if s.is_empty() { MISSING_VALUE } else { s }
}

impl Session {
    fn inventory_table(&self) -> Option<(InfoTable, PageKind)> {
        match self.shell.page() {
            AppPage::Startup => Some((InfoTable::Startup, PageKind::Startup)),
            AppPage::Users => Some((InfoTable::Users, PageKind::Users)),
            _ => None,
        }
    }

    pub(in crate::bridge) fn inventory_sort(&self) -> Option<(InfoSortCol, SortDir)> {
        match self.shell.page() {
            AppPage::Startup => self.shell.startup_sort,
            AppPage::Users => self.shell.sessions_sort,
            _ => None,
        }
    }

    /// Header clicks use Shell ordering, preserving the selected identity.
    pub fn sort_inventory(&mut self, column: InventoryColumn) {
        if let Some((table, page)) = self.inventory_table()
            && !self.confirmation_active()
            && InventoryColumn::for_page(page).contains(&column)
            && let Some(axis) = column.sort()
        {
            self.shell.set_info_sort(table, axis);
        }
    }

    /// Keyboard equivalent of the common column header sort.
    pub fn cycle_inventory_sort(&mut self, reverse: bool) {
        let Some((table, _)) = self.inventory_table() else {
            return;
        };
        if self.confirmation_active() {
            return;
        }
        if reverse {
            self.shell.toggle_info_sort_direction(table);
        } else {
            self.shell.cycle_info_sort_column(table);
        }
    }
}
