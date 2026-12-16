//! Persist each Applications sort through the existing configuration owner.
//! Interactive sort conventions remain in the shell; a config publication
//! restores the exact pair, never a simulated header click.

use taskforest_core::config::Config;
use taskmanager_application::AppPage;
use taskmanager_shell::saved_views::{sort_from_legacy_token, sort_token};
use taskmanager_shell::{ProcessViewing, SortCol, SortDir};

use super::{ProcessView, Session};

pub(super) fn write_process_sort(config: &mut Config, sort: (SortCol, SortDir)) {
    config.process_sort_col = sort_token(sort.0).to_owned();
    config.process_sort_asc = sort.1 == SortDir::Asc;
}

impl Session {
    /// Apply an absolute pair using the selection and notice owner.
    pub(super) fn apply_process_sort(&mut self, sort: (SortCol, SortDir)) -> bool {
        let previous = self.shell.process_sort;
        if previous.0 != sort.0 {
            self.shell.set_sort_column(sort.0);
        }
        if previous.1 != sort.1 {
            self.shell.toggle_sort_direction();
        }
        previous != sort
    }

    pub(super) fn restore_process_sort(&mut self, config: &Config) {
        let Some(column) = sort_from_legacy_token(&config.process_sort_col) else {
            return;
        };
        let direction = if config.process_sort_asc {
            SortDir::Asc
        } else {
            SortDir::Desc
        };
        if self.apply_process_sort((column, direction))
            && self.shell.page() == AppPage::Applications
        {
            self.clear_process_preferences_target();
        }
    }

    /// A restored setting or preset is not a click on a process row.
    /// Clear the old lease without promoting whichever row now comes
    /// first, even when the user explicitly chose Flat.
    pub(super) fn clear_process_preferences_target(&mut self) {
        self.cancel_col_drag();
        self.proc_action_feedback = None;
        if self.process_view() == ProcessView::Tree {
            self.reset_tree_cursor();
        } else {
            self.shell.clear_process_selection();
        }
    }

    pub(super) fn persist_process_sort(&mut self) {
        let sort = self.shell.process_sort;
        if self.config_snapshot.process_sort_col == sort_token(sort.0)
            && self.config_snapshot.process_sort_asc == (sort.1 == SortDir::Asc)
        {
            return;
        }
        self.mutate_config(|config| write_process_sort(config, sort));
    }

    /// The desktop header uses the shared click policy; the terminal's
    /// sort keys persist the same pair after the shell changes it.
    pub fn sort_by_column(&mut self, column: SortCol) {
        if !self.process_table_active() {
            return;
        }
        let (previous, direction) = self.shell.process_sort;
        let mut policy = ProcessViewing::default();
        policy.set_sort(previous, direction);
        policy.click_sort_column(column);
        if self.apply_process_sort(policy.sort()) {
            self.reset_table_cursor();
            self.persist_process_sort();
        }
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_process_sort_tests.rs"]
mod tests;
