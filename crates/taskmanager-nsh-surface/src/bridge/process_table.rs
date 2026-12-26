//! Bounded rows and pointer selection over the shell's one sorted projection.
//!
//! Only one page is formatted on each tick. Its origin is *derived* from
//! the shell cursor, so navigation, pointer hits and control targets never
//! consult separate paging state.

use taskforest_core::core::process::{ProcessItem, ProcessLiveKey};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::t;
use taskmanager_application::{AppAction, AppPage};
use taskmanager_shell::{ProcessRowAnchor, ProcessRowId};

use super::cells::proc_cells;
use super::process_labels::process_row_name;
use super::projections::sparkline;
use super::{MAX_ROWS, ProcRow, Session};

mod tree;
pub(super) use tree::ProcessTreeState;
pub use tree::{ProcessRowTarget, ProcessTreeCell, ProcessView};

/// Coordinates refer to the entire filtered projection, not the raw
/// provider inventory. `start` is inclusive, `end()` exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessPage {
    pub start: usize,
    pub total: usize,
    pub selected_count: usize,
}

impl ProcessPage {
    #[must_use]
    pub fn end(self) -> usize {
        self.start.saturating_add(MAX_ROWS).min(self.total)
    }

    #[must_use]
    pub const fn has_previous(self) -> bool {
        self.start > 0
    }

    #[must_use]
    pub fn has_next(self) -> bool {
        self.end() < self.total
    }
}

/// Plain, Ctrl/Cmd, Shift and context clicks feed the shared selection owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessPick {
    Single,
    Toggle,
    Extend,
    /// Keep the marked set only when the context target belongs to it.
    Context,
}

impl Session {
    pub(super) fn process_page(&self) -> ProcessPage {
        if self.shell.page() != AppPage::Applications {
            return ProcessPage::default();
        }
        if self.process_view() == ProcessView::Tree {
            return self.tree_page();
        }
        let total = self.shell.visible_process_count();
        let cursor = self.shell.selected.min(total.saturating_sub(1));
        ProcessPage {
            start: cursor / MAX_ROWS * MAX_ROWS,
            total,
            selected_count: self.shell.selected_identities().len(),
        }
    }

    pub(super) fn process_rows(
        &self,
        page: ProcessPage,
        selected: Option<&ProcessItem>,
        units: UnitPreferences,
    ) -> Vec<ProcRow> {
        if page.total == 0 {
            return Vec::new();
        }
        if self.process_view() == ProcessView::Tree {
            return self.tree_rows(page, units);
        }
        let store = self.shell.projection();
        let generation = store.process_projection_generation();
        let visible = self.shell.visible_process_indices();
        (page.start..page.end())
            .filter_map(|index| {
                let item = store.processes_slice().get(*visible.get(index)?)?;
                let (cells, zero) = proc_cells(item, units, &self.local_time_rules);
                let focused = selected.is_some() && index == self.shell.selected;
                let label = self.process_custom_label(item);
                Some(ProcRow {
                    index,
                    anchor: ProcessRowId::from_process(item)
                        .map(|id| ProcessRowAnchor::new(id, generation)),
                    focused,
                    marked: self.shell.is_process_selected(item),
                    pid: item.pid,
                    name: process_row_name(&item.name, label.as_ref()),
                    cells,
                    zero,
                    spark: sparkline(&item.cpu_history),
                    tree: None,
                })
            })
            .collect()
    }

    /// An invalidated selection is not a license to look up whichever
    /// process now occupies the cursor. Never decode identity from copy.
    pub(super) fn focused_process(&self) -> Option<&ProcessItem> {
        if self.shell.page() != AppPage::Applications {
            return None;
        }
        let item = self.shell.visible_process_at(self.shell.selected)?;
        let key = ProcessLiveKey::from_process(item)?;
        if self.process_view() == ProcessView::Tree && !self.tree_shows_focus(key) {
            return None;
        }
        // The normal path compares two live keys in place. Do not scan
        // and clone an entire frozen identity for every frame. Only the
        // legacy initial cursor may need the shell's guarded fallback.
        match self.shell.selected_row_anchor() {
            Some(anchor) => (anchor.id() == ProcessRowId::Process(key)).then_some(item),
            None => (self.shell.selected_process_identity()?.live_key()? == key).then_some(item),
        }
    }

    pub(super) fn process_table_active(&self) -> bool {
        self.shell.page() == AppPage::Applications && self.base_page_owns_input()
    }

    pub(super) fn accepts_tree_keyboard(&self) -> bool {
        self.process_view() == ProcessView::Tree && self.process_table_active()
    }

    pub(super) fn process_actions_available(&self) -> bool {
        self.process_table_active() && self.focused_process().is_some() && self.marks_visible()
    }

    pub(super) fn accepts_process_command(&self, action: AppAction) -> bool {
        match action {
            AppAction::OpenProperties => {
                self.process_table_active() && self.focused_process().is_some()
            }
            AppAction::RequestEndTask => self.process_actions_available(),
            _ => true,
        }
    }

    /// The shell drops dead identities; a still-live process can also
    /// *leave the filter*, e.g. when a Running row goes to sleep. Discard
    /// the selection rather than applying a batch to hidden targets.
    pub(super) fn marks_visible(&self) -> bool {
        if self.process_view() == ProcessView::Tree {
            return self.tree_marks_visible();
        }
        let marked = self.shell.selected_identities();
        if marked.is_empty() {
            return true;
        }
        if marked.len() == 1 {
            return self
                .shell
                .row_identity_at(self.shell.selected)
                .is_some_and(|key| marked.contains(&key));
        }
        let items = self.shell.projection().processes_slice();
        self.shell
            .visible_process_indices()
            .iter()
            .filter_map(|&raw| items.get(raw))
            .filter(|item| self.shell.is_process_selected(item))
            .count()
            == marked.len()
    }

    pub(super) fn reconcile_process_selection(&mut self) {
        let tree =
            self.process_view() == ProcessView::Tree && self.shell.page() == AppPage::Applications;
        if tree {
            self.forget_exited_tree_branches();
        }
        if self.shell.page() == AppPage::Applications
            && (self.shell.selected_row_anchor().is_some()
                || !self.shell.selected_identities().is_empty())
            && (self.focused_process().is_none() || !self.marks_visible())
        {
            self.shell.clear_process_selection();
            self.proc_action_feedback = Some(t("feedback.target_changed").to_owned());
        }
        if tree {
            self.reconcile_tree_cursor();
        }
    }

    /// Sort, filter and page changes restart the shell's positional
    /// cursor. Its semantic selection and batch must move with it.
    pub(super) fn reset_table_cursor(&mut self) {
        self.cancel_col_drag();
        self.proc_action_feedback = None;
        self.reset_list_cursor();
        if self.process_view() == ProcessView::Tree && self.shell.page() == AppPage::Applications {
            self.reset_tree_cursor();
            return;
        }
        if self.shell.page() != AppPage::Applications || !self.shell.select_row(0) {
            self.shell.clear_process_selection();
        }
    }

    /// Revalidate both the snapshot and the rendered geometry: sorting
    /// and filtering can change the latter without a provider refresh.
    #[must_use]
    pub fn select_process_row(&mut self, row: &ProcRow) -> bool {
        self.pick_process_row(row, ProcessPick::Single)
    }

    #[must_use]
    pub fn pick_process_row(&mut self, row: &ProcRow, pick: ProcessPick) -> bool {
        if self.process_view() == ProcessView::Tree {
            return self.pick_tree_row(row, pick);
        }
        if row.tree.is_some() {
            return false;
        }
        let Some(anchor) = row.anchor else {
            return false;
        };
        if !self.process_table_active()
            || self.local_bar != super::LocalBar::None
            || self.shell.row_anchor_at(row.index) != Some(anchor)
            || self.process_page().start != row.index / MAX_ROWS * MAX_ROWS
        {
            return false;
        }
        let changed = match pick {
            ProcessPick::Toggle => self.toggle_process_row(row.index),
            ProcessPick::Extend if self.focused_process().is_some() => {
                self.shell.extend_row_selection(row.index)
            }
            ProcessPick::Context if self.marked_at(row.index) => self.focus_mark(row.index),
            ProcessPick::Single | ProcessPick::Extend | ProcessPick::Context => {
                self.shell.select_row_anchor(anchor)
            }
        };
        if changed {
            self.shell.close_search();
            self.proc_action_feedback = None;
        }
        changed
    }

    fn marked_at(&self, index: usize) -> bool {
        self.shell
            .visible_process_at(index)
            .is_some_and(|item| self.shell.is_process_selected(item))
    }

    fn focus_mark(&mut self, index: usize) -> bool {
        let remaining = self.shell.selected_identities().clone();
        if !self.shell.select_row(index) {
            return false;
        }
        for identity in remaining {
            self.shell.add_selected_identity(identity);
        }
        true
    }

    /// If the clicked row was removed, follow a surviving visible mark
    /// instead of leaving the single-target actions on an unmarked row.
    fn toggle_process_row(&mut self, index: usize) -> bool {
        // A fresh compatibility cursor can precede an explicit mark.
        // Promote it before toggling so Ctrl-click always edits what
        // the user saw highlighted.
        if self.shell.selected_identities().is_empty() && self.focused_process().is_some() {
            let _ = self.shell.select_row(self.shell.selected);
        }
        if !self.shell.toggle_row_selection(index) {
            return false;
        }
        if self.marked_at(index) {
            return true;
        }
        let items = self.shell.projection().processes_slice();
        let survivor = self
            .shell
            .visible_process_indices()
            .iter()
            .position(|&raw| {
                items
                    .get(raw)
                    .is_some_and(|item| self.shell.is_process_selected(item))
            });
        if !survivor.is_some_and(|index| self.focus_mark(index)) {
            self.shell.clear_process_selection();
        }
        true
    }

    pub fn clear_process_selection(&mut self) {
        if self.process_table_active() {
            self.shell.clear_process_selection();
            self.proc_action_feedback = None;
        }
    }

    /// Toggle a keyboard mark without dropping the current cursor when
    /// the last mark is removed. If a different target set survives,
    /// keep the primary cursor inside that set so controls never disagree.
    pub fn toggle_focused_process_mark(&mut self) {
        if !self.process_table_active()
            || self.shell.search_active()
            || self.local_bar != super::LocalBar::None
        {
            return;
        }
        let Some(key) = self
            .focused_process()
            .and_then(ProcessLiveKey::from_process)
        else {
            return;
        };
        if self.shell.selected_identities().len() <= 1 {
            self.shell.toggle_selected_identity(key);
        } else if self.process_view() == ProcessView::Tree {
            self.toggle_tree_mark();
        } else {
            let _ = self.toggle_process_row(self.shell.selected);
        }
        self.proc_action_feedback = None;
    }

    /// Extend the marked range by one visual motion, even across a formatting
    /// boundary. Rows without exact identity never join the set.
    pub fn extend_process_selection_by(&mut self, delta: isize) {
        if self.process_view() == ProcessView::Tree {
            return self.extend_tree_selection(delta);
        }
        if !self.process_table_active()
            || self.shell.search_active()
            || self.local_bar != super::LocalBar::None
            || self.focused_process().is_none()
            || delta == 0
        {
            return;
        }
        let Some(last) = self.shell.visible_process_count().checked_sub(1) else {
            return;
        };
        let mut target = self.shell.selected.saturating_add_signed(delta).min(last);
        while self.shell.row_identity_at(target).is_none() {
            target = match delta.is_positive() {
                true if target < last => target + 1,
                false if target > 0 => target - 1,
                _ => return,
            };
        }
        if self.shell.extend_row_selection(target) {
            self.proc_action_feedback = None;
        }
    }

    /// Navigate by the actual row budget of a terminal viewport.
    /// A page step can cross a formatting boundary in either direction.
    pub fn page_processes_by(&mut self, forward: bool, step: usize) {
        if self.process_view() == ProcessView::Tree {
            return self.navigate_process_tree(if forward { "PageDown" } else { "PageUp" }, step);
        }
        if !self.process_table_active()
            || self.shell.search_active()
            || self.local_bar != super::LocalBar::None
            || step == 0
        {
            return;
        }
        let Some(last) = self.shell.visible_process_count().checked_sub(1) else {
            return;
        };
        let cursor = self.shell.selected.min(last);
        let next = if forward {
            cursor.saturating_add(step).min(last)
        } else {
            cursor.saturating_sub(step)
        };
        self.focus_process_index(next);
    }

    /// Page buttons move to the first row in the adjacent bounded
    /// window. A missing provider token must not strand the table on
    /// the current page or arm a neighboring row.
    pub fn page_processes(&mut self, forward: bool) {
        if !self.process_table_active() {
            return;
        }
        let page = self.process_page();
        let index = match forward {
            true if page.has_next() => page.end(),
            false if page.has_previous() => page.start.saturating_sub(MAX_ROWS),
            _ => return,
        };
        if self.process_view() == ProcessView::Tree {
            return self.focus_tree_at(index);
        }
        self.focus_process_index(index);
    }

    fn focus_process_index(&mut self, index: usize) {
        self.shell.close_search();
        self.proc_action_feedback = None;
        if !self.shell.select_row(index) {
            self.shell.clear_process_selection();
            self.shell.move_selection_to(index);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_process_table_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/headless/bridge_process_tree_tests.rs"]
mod tree_tests;
