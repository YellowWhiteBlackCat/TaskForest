//! The owner's category/application/process tree, with a visual occurrence
//! identity for each row. Container aliases and their category appearances
//! share a process identity but never a widget or expansion target.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;
use std::sync::Arc;

use taskforest_core::core::metrics::ScalarAvailability;
use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::process::aggregate::AggregateMetric;
use taskforest_core::core::process::{ProcessCategory, ProcessItem, ProcessLiveKey};
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::i18n::t;
use taskmanager_application::process_category_projection::default_category_expansions;
use taskmanager_shell::presentation::{cpu_time_compact, missing_value};
use taskmanager_shell::{
    ProcessProjectionGeneration, ProcessRowAggregate, ProcessRowAnchor, ProcessRowId,
    ProcessTreeRow, ShellApp, project_process_tree_rows,
};

use super::{ProcessPage, ProcessPick, proc_cells, sparkline};
use crate::bridge::process_labels::process_row_name;
use crate::bridge::{LocalBar, MAX_ROWS, ProcRow, Session};

mod motion;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProcessView {
    /// Ungrouped view, explicitly chosen for the current session.
    Flat,
    /// The canonical category-first Applications entry point.
    #[default]
    Tree,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Occurrence {
    Group(Arc<str>),
    Process {
        branch: Arc<str>,
        key: ProcessLiveKey,
    },
    FrameLocal {
        epoch: u64,
        index: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProcessTreeTarget {
    key: Occurrence,
    epoch: u64,
    index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ProcessRowTarget {
    Flat(ProcessRowAnchor),
    Tree(ProcessTreeTarget),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessTreeCell {
    pub depth: usize,
    /// No disclosure for a leaf or an unverified process.
    pub expanded: Option<bool>,
    pub member_count: Option<usize>,
    target: ProcessTreeTarget,
}

impl ProcRow {
    /// The event payload, distinct from process-control authority.
    #[must_use]
    pub fn target(&self) -> Option<ProcessRowTarget> {
        self.tree.as_ref().map_or_else(
            || self.anchor.map(ProcessRowTarget::Flat),
            |cell| Some(ProcessRowTarget::Tree(cell.target.clone())),
        )
    }

    /// A stable mount key independent of the sampling generation. Between
    /// samples an action still revalidates its generation/geometry payload.
    #[must_use]
    pub fn mount_key(&self) -> impl Hash + Eq + Clone + use<> {
        (
            self.tree.as_ref().map(|cell| cell.target.key.clone()),
            self.anchor.map(ProcessRowAnchor::id),
            self.pid,
        )
    }
}

#[derive(Clone)]
enum Toggle {
    Group(String),
    LocalApplication(String),
    Subtree(ProcessLiveKey),
}

struct Entry {
    row: ProcessTreeRow,
    key: Occurrence,
    parent: Option<usize>,
    identity: Option<ProcessLiveKey>,
    toggle: Option<(Toggle, bool)>,
}

pub(super) struct Projection {
    revision: ProcessProjectionGeneration,
    visible: Rc<Vec<usize>>,
    epoch: u64,
    entries: Vec<Entry>,
    positions: HashMap<Occurrence, usize>,
    live: HashSet<ProcessLiveKey>,
}

pub(crate) struct ProcessTreeState {
    view: ProcessView,
    focus: Option<Occurrence>,
    expanded: HashSet<String>,
    collapsed: HashSet<ProcessLiveKey>,
    local_groups: Option<(ProcessProjectionGeneration, HashSet<String>)>,
    cache: RefCell<Option<Rc<Projection>>>,
    epoch: Cell<u64>,
    pruned_revision: Option<ProcessProjectionGeneration>,
}

impl Default for ProcessTreeState {
    fn default() -> Self {
        Self {
            view: ProcessView::default(),
            focus: None,
            expanded: default_category_expansions(),
            collapsed: HashSet::new(),
            local_groups: None,
            cache: RefCell::new(None),
            epoch: Cell::new(0),
            pruned_revision: None,
        }
    }
}

impl ProcessTreeState {
    fn projection(&self, shell: &ShellApp) -> Rc<Projection> {
        let visible = shell.visible_process_indices();
        let store = shell.projection();
        let revision = store.process_projection_generation();
        if let Some(cache) = self.cache.borrow().as_ref()
            && cache.revision == revision
            && Rc::ptr_eq(&cache.visible, &visible)
        {
            return cache.clone();
        }
        let epoch = self.epoch.get().saturating_add(1);
        self.epoch.set(epoch);
        let mut expanded = self.expanded.clone();
        if let Some((generation, groups)) = &self.local_groups
            && *generation == revision
        {
            expanded.extend(groups.iter().cloned());
        }
        let processes = store.processes_slice();
        let items: Vec<_> = visible
            .iter()
            .filter_map(|&raw| processes.get(raw))
            .collect();
        // The tree owner relates parent and child PIDs within one accepted
        // snapshot. Duplicate PIDs in a damaged snapshot are display-only.
        let mut pids = HashSet::new();
        let mut ambiguous = HashSet::new();
        for item in processes {
            if !pids.insert(item.pid) {
                ambiguous.insert(item.pid);
            }
        }
        let rows = project_process_tree_rows(
            &items,
            &expanded,
            &self.collapsed,
            shell.process_sort,
            store
                .snapshot
                .as_ref()
                .map_or(0, |snapshot| snapshot.timestamp_ms),
        );
        let projection = Rc::new(Projection::adopt(
            rows, &items, &ambiguous, revision, visible, epoch,
        ));
        self.cache.replace(Some(projection.clone()));
        projection
    }
}

impl Projection {
    fn adopt(
        rows: Vec<ProcessTreeRow>,
        items: &[&ProcessItem],
        ambiguous: &HashSet<u32>,
        revision: ProcessProjectionGeneration,
        visible: Rc<Vec<usize>>,
        epoch: u64,
    ) -> Self {
        let mut entries: Vec<Entry> = Vec::with_capacity(rows.len());
        let mut positions = HashMap::with_capacity(rows.len());
        let mut live = HashSet::new();
        let mut ancestor: Vec<usize> = Vec::new();
        let mut branch: Arc<str> = Arc::from("");
        for row in rows {
            let index = entries.len();
            let depth = row.depth();
            ancestor.truncate(depth);
            let parent = ancestor.last().copied().filter(|&at| {
                ancestor.len() == depth
                    && row.parent_key().is_none_or(|key| match &entries[at].row {
                        ProcessTreeRow::Category { category, .. } => {
                            key == ProcessRowId::Category(*category)
                        }
                        other => other.row_key() == Some(key),
                    })
            });
            if depth == 0
                && let Some(group) = row.expansion_key()
            {
                branch = Arc::from(group);
            }
            let item = row.visible_index().and_then(|i| items.get(i));
            let duplicate_pid = item.is_some_and(|item| ambiguous.contains(&item.pid));
            let exact = item
                .and_then(|item| ProcessLiveKey::from_process(item))
                .filter(|_| !duplicate_pid);
            let identity = match row.row_key() {
                Some(ProcessRowId::Process(key)) if Some(key) == exact => Some(key),
                _ => None,
            };
            let (key, toggle) = match &row {
                ProcessTreeRow::Category {
                    expansion_key,
                    expanded,
                    ..
                }
                | ProcessTreeRow::Container {
                    expansion_key,
                    expanded,
                    ..
                } => (
                    Occurrence::Group(Arc::from(expansion_key.as_str())),
                    Some((Toggle::Group(expansion_key.clone()), *expanded)),
                ),
                ProcessTreeRow::Application {
                    row_key,
                    expansion_key,
                    expanded,
                    ..
                } => {
                    if duplicate_pid {
                        (Occurrence::FrameLocal { epoch, index }, None)
                    } else if row_key
                        .and_then(ProcessRowId::live_key)
                        .is_some_and(|key| Some(key) == exact)
                    {
                        (
                            Occurrence::Group(Arc::from(expansion_key.as_str())),
                            Some((Toggle::Group(expansion_key.clone()), *expanded)),
                        )
                    } else {
                        (
                            Occurrence::FrameLocal { epoch, index },
                            Some((Toggle::LocalApplication(expansion_key.clone()), *expanded)),
                        )
                    }
                }
                ProcessTreeRow::Process {
                    has_children,
                    collapsed,
                    ..
                } => identity.map_or((Occurrence::FrameLocal { epoch, index }, None), |key| {
                    (
                        Occurrence::Process {
                            branch: branch.clone(),
                            key,
                        },
                        has_children.then_some((Toggle::Subtree(key), !collapsed)),
                    )
                }),
            };
            let key = if positions.contains_key(&key) {
                Occurrence::FrameLocal { epoch, index }
            } else {
                key
            };
            positions.insert(key.clone(), index);
            live.extend(identity);
            entries.push(Entry {
                row,
                key,
                parent,
                identity,
                toggle,
            });
            ancestor.push(index);
        }
        Self {
            revision,
            visible,
            epoch,
            entries,
            positions,
            live,
        }
    }

    fn index(&self, key: Option<&Occurrence>) -> Option<usize> {
        key.and_then(|key| self.positions.get(key).copied())
    }

    /// A visual entry point is never the first actionable process by luck.
    fn root_focus(&self) -> Option<Occurrence> {
        self.entries
            .iter()
            .find(|entry| entry.row.is_group() && entry.row.depth() == 0)
            .map(|entry| entry.key.clone())
    }

    fn checked(&self, at: &ProcessTreeTarget) -> Option<&Entry> {
        let entry = self.entries.get(at.index)?;
        (at.epoch == self.epoch && at.key == entry.key).then_some(entry)
    }
}

impl Session {
    #[must_use]
    pub fn process_view(&self) -> ProcessView {
        self.process_tree.view
    }

    fn tree_projection(&self) -> Rc<Projection> {
        self.process_tree.projection(&self.shell)
    }

    pub(super) fn tree_page(&self) -> ProcessPage {
        let tree = self.tree_projection();
        let cursor = tree.index(self.process_tree.focus.as_ref()).unwrap_or(0);
        ProcessPage {
            start: cursor / MAX_ROWS * MAX_ROWS,
            total: tree.entries.len(),
            selected_count: self.shell.selected_identities().len(),
        }
    }

    pub(super) fn tree_shows_focus(&self, key: ProcessLiveKey) -> bool {
        let tree = self.tree_projection();
        tree.index(self.process_tree.focus.as_ref())
            .and_then(|index| tree.entries.get(index))
            .is_some_and(|entry| entry.identity == Some(key))
    }

    pub(super) fn tree_marks_visible(&self) -> bool {
        let tree = self.tree_projection();
        self.shell
            .selected_identities()
            .iter()
            .all(|key| tree.live.contains(key))
    }

    pub(super) fn tree_rows(&self, page: ProcessPage, units: UnitPreferences) -> Vec<ProcRow> {
        let tree = self.tree_projection();
        let items = self.shell.projection().processes_slice();
        let focus = self.process_tree.focus.as_ref();
        (page.start..page.end())
            .filter_map(|index| {
                let entry = tree.entries.get(index)?;
                let item = entry
                    .row
                    .visible_index()
                    .and_then(|i| tree.visible.get(i))
                    .and_then(|&i| items.get(i));
                let (name, count) = match &entry.row {
                    ProcessTreeRow::Container {
                        metadata,
                        member_count,
                        ..
                    } => (
                        metadata.name.as_deref().unwrap_or(&metadata.container_id),
                        Some(*member_count),
                    ),
                    ProcessTreeRow::Category {
                        category,
                        member_count,
                        ..
                    } => (t(category_label(*category)), Some(*member_count)),
                    ProcessTreeRow::Application { member_count, .. } => {
                        let process = item?;
                        (
                            process.current_application_name().unwrap_or(&process.name),
                            Some(*member_count),
                        )
                    }
                    ProcessTreeRow::Process { .. } => (&*item?.name, None),
                };
                let (cells, zero) = match entry.row.aggregate() {
                    Some(aggregate) => aggregate_cells(aggregate, units),
                    None => proc_cells(item?, units, &self.local_time_rules),
                };
                let label = item
                    .filter(|_| !entry.row.is_group())
                    .and_then(|process| self.process_custom_label(process));
                Some(ProcRow {
                    index,
                    anchor: entry.identity.map(|identity| {
                        ProcessRowAnchor::new(ProcessRowId::Process(identity), tree.revision)
                    }),
                    focused: focus == Some(&entry.key),
                    marked: entry
                        .identity
                        .is_some_and(|key| self.shell.selected_identities().contains(&key)),
                    pid: item.filter(|_| !entry.row.is_group()).map_or(0, |p| p.pid),
                    name: process_row_name(name, label.as_ref()),
                    cells,
                    zero,
                    spark: item
                        .filter(|_| !entry.row.is_group())
                        .map_or_else(String::new, |p| sparkline(&p.cpu_history)),
                    tree: Some(ProcessTreeCell {
                        depth: entry.row.depth(),
                        expanded: entry.toggle.as_ref().map(|(_, expanded)| *expanded),
                        member_count: count,
                        target: ProcessTreeTarget {
                            key: entry.key.clone(),
                            epoch: tree.epoch,
                            index,
                        },
                    }),
                })
            })
            .collect()
    }

    pub(super) fn tree_input_allowed(&self) -> bool {
        self.process_view() == ProcessView::Tree
            && self.process_table_active()
            && self.local_bar == LocalBar::None
    }

    pub(super) fn pick_tree_row(&mut self, row: &ProcRow, pick: ProcessPick) -> bool {
        let Some(cell) = &row.tree else {
            return false;
        };
        let tree = self.tree_projection();
        if !self.tree_input_allowed()
            || cell.target.index != row.index
            || self.tree_page().start != row.index / MAX_ROWS * MAX_ROWS
            || tree.checked(&cell.target).is_none()
        {
            return false;
        }
        self.move_tree_focus(&tree, cell.target.index, pick)
    }

    pub(in crate::bridge) fn reset_tree_cursor(&mut self) {
        let tree = self.tree_projection();
        self.shell.clear_process_selection();
        self.process_tree.focus = tree.root_focus();
    }

    pub(super) fn reconcile_tree_cursor(&mut self) {
        let tree = self.tree_projection();
        if tree.index(self.process_tree.focus.as_ref()).is_none() {
            // First usable sample, or a focused entry that disappeared.
            // Only restore structure. Never target the replacement row.
            self.shell.clear_process_selection();
            self.process_tree.focus = tree.root_focus();
        }
    }
}

const fn category_label(category: ProcessCategory) -> &'static str {
    match category {
        ProcessCategory::Application => "proc.category_apps",
        ProcessCategory::Background => "proc.category_background",
        ProcessCategory::Uncategorized => "proc.category_uncategorized",
    }
}

fn aggregate_cells(
    data: &ProcessRowAggregate,
    units: UnitPreferences,
) -> (Vec<(&'static str, String)>, Vec<bool>) {
    let bytes = |value| units.format_quantity(value, QuantityFamily::Memory, false);
    let rate = |value| units.format_quantity(value, QuantityFamily::Drive, true);
    let number = |value: u64| value.to_string();
    [
        aggregate_cell("CPU", data.cpu(), precise_percent_text),
        aggregate_cell("Memory", data.memory(), bytes),
        aggregate_cell("MemoryPss", data.memory_pss(), bytes),
        aggregate_cell("Swap", data.swap(), bytes),
        aggregate_cell("DiskRead", data.disk_read(), rate),
        aggregate_cell("DiskWrite", data.disk_write(), rate),
        aggregate_cell("CPUTime", data.cpu_time(), cpu_time_compact),
        aggregate_cell("Threads", data.threads(), number),
        aggregate_cell("FDs", data.fds(), number),
    ]
    .into_iter()
    .unzip()
}

fn aggregate_cell<T: Copy + Default + PartialEq>(
    token: &'static str,
    metric: &AggregateMetric<T>,
    format_value: impl Fn(T) -> String,
) -> ((&'static str, String), bool) {
    // The shared owner separates current/partial/stale coverage. A partial
    // value is not an exact total, even when the observed contribution is zero.
    let coverage = metric.availability();
    let full_zero =
        coverage == ScalarAvailability::Available && metric.current_value() == Some(&T::default());
    let value = match coverage {
        ScalarAvailability::Available => metric.current_value().copied().map(format_value),
        ScalarAvailability::Partial(_) => metric.current_value().map(|value| {
            format!(
                "{} · {} {}/{}",
                format_value(*value),
                t("disk.usage_partial"),
                metric.current_member_count(),
                metric.member_count(),
            )
        }),
        ScalarAvailability::Stale(_) => metric.last_known_value().map(|value| {
            format!(
                "{} · {} {}/{}",
                format_value(*value),
                t("device.stale"),
                metric.known_member_count(),
                metric.member_count(),
            )
        }),
        ScalarAvailability::Unknown | ScalarAvailability::Unavailable(_) => None,
    };
    ((token, value.unwrap_or_else(missing_value)), full_zero)
}
