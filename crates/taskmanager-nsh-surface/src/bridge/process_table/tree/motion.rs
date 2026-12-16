//! Pure tree navigation and interaction. The shell remains the process
//! selection and control authority; branch bookkeeping is only display.

use taskmanager_application::i18n::t;
use taskmanager_application::process_category_projection::default_category_expansions;
use taskmanager_shell::{PAGE_STEP, app_tree_expansion_key, container_expansion_key};

use super::{
    Hash, HashSet, LocalBar, MAX_ROWS, ProcRow, ProcessLiveKey, ProcessPick, ProcessRowAnchor,
    ProcessRowId, ProcessView, Projection, Session, Toggle,
};

impl Session {
    pub(in crate::bridge) fn toggle_tree_mark(&mut self) {
        let tree = self.tree_projection();
        if let Some(index) = tree.index(self.process_tree.focus.as_ref()) {
            let _ = self.move_tree_focus(&tree, index, ProcessPick::Toggle);
        }
    }

    pub(in crate::bridge) fn focus_tree_at(&mut self, index: usize) {
        if self.tree_input_allowed() {
            let tree = self.tree_projection();
            let _ = self.move_tree_focus(&tree, index, ProcessPick::Single);
        }
    }

    pub fn set_process_view(&mut self, view: ProcessView) {
        if view == self.process_view()
            || !self.process_table_active()
            || self.local_bar != LocalBar::None
        {
            return;
        }
        let focus = self
            .focused_process()
            .and_then(ProcessLiveKey::from_process);
        self.process_tree.view = view;
        self.process_tree.focus = None;
        self.process_tree.cache.get_mut().take();
        if view == ProcessView::Tree {
            let tree = self.tree_projection();
            if let Some(index) = focus.and_then(|key| {
                tree.entries
                    .iter()
                    .position(|entry| entry.identity == Some(key))
            }) {
                let _ = self.move_tree_focus(&tree, index, ProcessPick::Context);
            } else {
                self.reset_tree_cursor();
            }
        } else if focus.is_none() {
            self.shell.clear_process_selection();
        }
        self.proc_action_feedback = None;
    }

    pub fn toggle_process_view(&mut self) {
        self.set_process_view(match self.process_view() {
            ProcessView::Flat => ProcessView::Tree,
            ProcessView::Tree => ProcessView::Flat,
        });
    }

    pub(super) fn move_tree_focus(
        &mut self,
        tree: &Projection,
        mut index: usize,
        pick: ProcessPick,
    ) -> bool {
        let Some(entry) = tree.entries.get(index) else {
            return false;
        };
        let previous = self.shell.selected_identities();
        let mut keys = match (pick, entry.identity) {
            (_, None) => HashSet::new(),
            (ProcessPick::Context, Some(key)) if previous.contains(&key) => previous.clone(),
            (ProcessPick::Toggle, Some(key)) => {
                let mut keys = previous.clone();
                if !keys.insert(key) {
                    keys.remove(&key);
                    if let Some(survivor) = tree
                        .entries
                        .iter()
                        .position(|entry| entry.identity.is_some_and(|id| keys.contains(&id)))
                    {
                        index = survivor;
                    }
                }
                keys
            }
            (ProcessPick::Extend, Some(key)) => {
                if let Some(origin) = tree.index(self.process_tree.focus.as_ref()) {
                    let mut keys = previous.clone();
                    let first = origin.min(index);
                    let last = origin.max(index);
                    keys.extend(
                        tree.entries[first..=last]
                            .iter()
                            .filter_map(|entry| entry.identity),
                    );
                    keys
                } else {
                    HashSet::from([key])
                }
            }
            (_, Some(key)) => HashSet::from([key]),
        };
        keys.retain(|key| tree.live.contains(key));
        let Some(entry) = tree.entries.get(index) else {
            return false;
        };
        self.process_tree.focus = Some(entry.key.clone());
        self.shell.close_search();
        self.proc_action_feedback = None;
        if let Some(key) = entry.identity
            && keys.contains(&key)
            && self.shell.select_row_anchor(ProcessRowAnchor::new(
                ProcessRowId::Process(key),
                tree.revision,
            ))
        {
            for key in keys {
                self.shell.add_selected_identity(key);
            }
        } else {
            self.shell.clear_process_selection();
        }
        true
    }

    #[must_use]
    pub fn activate_process_row(
        &mut self,
        row: &ProcRow,
        pick: ProcessPick,
        double_click: bool,
    ) -> bool {
        if !self.pick_process_row(row, pick) {
            return false;
        }
        if double_click && pick == ProcessPick::Single {
            if row
                .tree
                .as_ref()
                .is_some_and(|cell| cell.expanded.is_some())
            {
                let _ = self.toggle_process_branch(row);
            } else if row.focused && row.anchor.is_some() {
                self.open_properties();
            }
        }
        true
    }

    #[must_use]
    pub fn toggle_process_branch(&mut self, row: &ProcRow) -> bool {
        if !self.tree_input_allowed() {
            return false;
        }
        let Some(cell) = &row.tree else {
            return false;
        };
        let tree = self.tree_projection();
        if cell.target.index != row.index
            || self.tree_page().start != row.index / MAX_ROWS * MAX_ROWS
            || tree.checked(&cell.target).is_none()
        {
            return false;
        }
        self.toggle_branch_at(&tree, cell.target.index)
    }

    fn toggle_branch_at(&mut self, tree: &Projection, index: usize) -> bool {
        let Some(entry) = tree.entries.get(index) else {
            return false;
        };
        let Some((toggle, expanded)) = &entry.toggle else {
            return false;
        };
        let key = entry.key.clone();
        let state = &mut self.process_tree;
        match toggle {
            Toggle::Group(group) => change(&mut state.expanded, group.clone(), !expanded),
            Toggle::Subtree(process) => change(&mut state.collapsed, *process, *expanded),
            Toggle::LocalApplication(group) => {
                let groups = state
                    .local_groups
                    .get_or_insert((tree.revision, HashSet::new()));
                if groups.0 != tree.revision {
                    *groups = (tree.revision, HashSet::new());
                }
                change(&mut groups.1, group.clone(), !expanded);
            }
        }
        state.cache.get_mut().take();
        let next = self.tree_projection();
        if next.index(self.process_tree.focus.as_ref()).is_none() {
            // A disappearing child must not silently promote an ancestor
            // into a control target. Restore only visual focus to the branch.
            self.shell.clear_process_selection();
            self.process_tree.focus = next
                .index(Some(&key))
                .or_else(|| next.entries.get(index).map(|_| index))
                .and_then(|i| next.entries.get(i))
                .map(|entry| entry.key.clone());
        } else if !self.tree_marks_visible() {
            self.shell.clear_process_selection();
            self.proc_action_feedback = Some(t("feedback.target_changed").to_owned());
        }
        true
    }

    /// Left closes an open branch or chooses its visible parent. Right
    /// opens a closed branch or moves to its first visible child.
    pub fn navigate_process_branch(&mut self, right: bool) {
        if !self.tree_input_allowed() || self.shell.search_active() {
            return;
        }
        let tree = self.tree_projection();
        let Some(index) = tree.index(self.process_tree.focus.as_ref()) else {
            return;
        };
        let Some(entry) = tree.entries.get(index) else {
            return;
        };
        match (right, entry.toggle.as_ref().map(|(_, expanded)| *expanded)) {
            (true, Some(false)) | (false, Some(true)) => {
                let _ = self.toggle_branch_at(&tree, index);
            }
            (true, Some(true))
                if tree
                    .entries
                    .get(index + 1)
                    .is_some_and(|row| row.parent == Some(index)) =>
            {
                let _ = self.move_tree_focus(&tree, index + 1, ProcessPick::Single);
            }
            (false, _) => {
                if let Some(parent) = entry.parent {
                    let _ = self.move_tree_focus(&tree, parent, ProcessPick::Single);
                }
            }
            _ => {}
        }
    }

    pub fn activate_focused_process(&mut self) {
        if self.process_view() == ProcessView::Flat {
            self.open_properties();
            return;
        }
        if !self.tree_input_allowed() || self.shell.search_active() {
            return;
        }
        let tree = self.tree_projection();
        if let Some(index) = tree.index(self.process_tree.focus.as_ref())
            && !self.toggle_branch_at(&tree, index)
        {
            self.open_properties();
        }
    }

    /// One shared visual-order cursor for both hosts. Structural rows
    /// take focus but are never included in a batch.
    pub fn navigate_process_tree(&mut self, key: &str, page_step: usize) {
        if !self.tree_input_allowed() || self.shell.search_active() {
            return;
        }
        let tree = self.tree_projection();
        let Some(last) = tree.entries.len().checked_sub(1) else {
            return;
        };
        let current = tree.index(self.process_tree.focus.as_ref());
        let step = if page_step == 0 { PAGE_STEP } else { page_step };
        let index = match key {
            "Home" => 0,
            "End" => last,
            "ArrowUp" => current.map_or(last, |i| i.saturating_sub(1)),
            "ArrowDown" => current.map_or(0, |i| i.saturating_add(1).min(last)),
            "PageUp" => current.map_or(last, |i| i.saturating_sub(step)),
            "PageDown" => current.map_or(0, |i| i.saturating_add(step).min(last)),
            _ => return,
        };
        let _ = self.move_tree_focus(&tree, index, ProcessPick::Single);
    }

    pub(in crate::bridge) fn extend_tree_selection(&mut self, delta: isize) {
        if !self.tree_input_allowed() || self.shell.search_active() || delta == 0 {
            return;
        }
        let tree = self.tree_projection();
        let Some(last) = tree.entries.len().checked_sub(1) else {
            return;
        };
        let Some(index) = tree.index(self.process_tree.focus.as_ref()) else {
            return;
        };
        let mut target = index.saturating_add_signed(delta).min(last);
        while tree
            .entries
            .get(target)
            .is_none_or(|row| row.identity.is_none())
        {
            target = match delta.is_positive() {
                true if target < last => target + 1,
                false if target > 0 => target - 1,
                _ => return,
            };
        }
        let _ = self.move_tree_focus(&tree, target, ProcessPick::Extend);
    }

    pub(in crate::bridge) fn forget_exited_tree_branches(&mut self) {
        let revision = self.shell.projection().process_projection_generation();
        let state = &mut self.process_tree;
        if state.pruned_revision == Some(revision) {
            return;
        }
        state.pruned_revision = Some(revision);
        let processes = self.shell.projection().processes_slice();
        if !state.collapsed.is_empty() {
            let keys: HashSet<_> = processes
                .iter()
                .filter_map(ProcessLiveKey::from_process)
                .collect();
            state.collapsed.retain(|key| keys.contains(key));
        }
        let mut branches = default_category_expansions();
        if state.expanded.iter().all(|key| branches.contains(key)) {
            // First-entry/default groups cannot expire. Don't allocate
            // an expansion key per process on every accepted refresh.
            return;
        }
        for item in processes {
            if ProcessLiveKey::from_process(item).is_some() {
                branches.insert(app_tree_expansion_key(item));
            }
            if let Some(container) = item.current_container_metadata() {
                branches.insert(container_expansion_key(container));
            }
        }
        state.expanded.retain(|key| branches.contains(key));
    }
}

fn change<T: Eq + Hash>(set: &mut HashSet<T>, key: T, enabled: bool) {
    if enabled {
        set.insert(key);
    } else {
        set.remove(&key);
    }
}
