//! Process-table column state for the bridge.
//!
//! The visible column set, widths, and hidden-column decode mirror the
//! GPUI processes table through the shared owners: `PROCESS_COLUMNS`
//! defaults and tokens from `taskmanager-ui-contract`, hidden-column
//! decoding from `taskmanager_shell::saved_views`, drag arithmetic
//! from the shared `ColumnResizePolicy`. Widths resolve from the owner
//! configuration (`process_col_widths`), a live drag preview wins,
//! and the identity (`Name`) column is flexible and non-resizable —
//! never hidden, never persisted — exactly like GPUI.

use std::collections::HashSet;

use taskforest_core::config::{ColumnWidthConfig, Config};
use taskforest_core::core::metrics::SystemSnapshot;
use taskmanager_application::AppPage;
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::swap_column_visible;
use taskmanager_shell::saved_views::{
    hidden_from_tokens, hidden_tokens, sort_from_token, sort_token,
};
use taskmanager_shell::{SortCol, SortDir};
use taskmanager_ui_contract::columns::width_from_drag;
use taskmanager_ui_contract::{ColumnResizePolicy, PROCESS_COLUMNS};

use super::LocalBar;
use super::{ColView, Session};

mod order;

use order::{neighbor, ordered_columns, swap_neighbor};

/// The resizable Applications columns keep stable persisted tokens for
/// the drag handle call sites; every non-Name spec token is resizable.
pub const CPU_TOKEN: &str = "CPU";
pub const NAME_TOKEN: &str = "Name";

/// Header and data rows share one band, including every gap and the
/// optional trend. The sort summary lives outside the scrolling band.
pub const SELECTION_WIDTH: f32 = 18.0;
pub const TREND_WIDTH: f32 = 56.0;
pub const COLUMN_GAP: f32 = 8.0;

impl ColView {
    #[must_use]
    pub fn slot_width(&self) -> f32 {
        if self.token == CPU_TOKEN {
            self.width + COLUMN_GAP + TREND_WIDTH
        } else {
            self.width
        }
    }
}

/// One in-flight pointer drag over a column handle.
pub(super) struct ColDrag {
    token: &'static str,
    start_width: f32,
    anchor: Option<f32>,
}

fn spec_default(token: &str) -> f32 {
    PROCESS_COLUMNS
        .iter()
        .find(|spec| spec.id == token)
        .map_or(100.0, |spec| spec.default_width)
}

fn resolved(config: &Config, token: &str) -> f32 {
    if token == NAME_TOKEN {
        return spec_default(token);
    }
    let policy = ColumnResizePolicy::PROCESS;
    config
        .process_col_widths
        .iter()
        .find(|entry| entry.column == token && entry.width.is_finite() && entry.width >= policy.min)
        .map_or_else(|| spec_default(token), |entry| policy.clamp(entry.width))
}

/// One column-visibility toggle row (GPUI columns-dropdown mirror):
/// owner label, live hidden state, and the GPUI disabled rule
/// (non-hideable identity column, or Swap auto-hidden by policy).
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnToggleView {
    pub token: &'static str,
    pub label: String,
    pub hidden: bool,
    pub disabled: bool,
    pub earlier: Option<&'static str>,
    pub later: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnMove {
    Earlier,
    Later,
}

/// The same desired-state action is emitted by both NSH pickers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnPickerAction {
    SetVisible {
        token: &'static str,
        visible: bool,
    },
    Move {
        token: &'static str,
        direction: ColumnMove,
        neighbor: &'static str,
    },
    Close,
}

/// Toggle rows for one snapshot (swap policy folded inside).
#[must_use]
pub(crate) fn column_toggles_for(
    config: &Config,
    snapshot: Option<&SystemSnapshot>,
) -> Vec<ColumnToggleView> {
    column_toggles(config, !swap_column_visible(snapshot))
}

/// Every contract column in the stored band order with its toggle state.
/// `swap_auto_hidden` is the caller's policy fold (GPUI page metrics).
#[must_use]
pub(crate) fn column_toggles(config: &Config, swap_auto_hidden: bool) -> Vec<ColumnToggleView> {
    let hidden = hidden_columns(config);
    let columns = ordered_columns(&config.process_column_order);
    columns
        .iter()
        .map(|spec| {
            let column = sort_from_token(spec.id);
            let auto_hidden = column == Some(SortCol::Swap) && swap_auto_hidden;
            ColumnToggleView {
                token: spec.id,
                label: t(label_key(spec.id)).to_owned(),
                hidden: auto_hidden || column.is_some_and(|col| hidden.contains(&col)),
                disabled: !spec.hideable || auto_hidden,
                earlier: neighbor(&columns, spec.id, ColumnMove::Earlier),
                later: neighbor(&columns, spec.id, ColumnMove::Later),
            }
        })
        .collect()
}

/// Header label copy key per column token, mirroring GPUI's
/// `header_label` mapping (owner locale catalog, ADR-063).
fn label_key(token: &str) -> &'static str {
    match token {
        "Name" => "common.name",
        "User" => "common.user",
        "PID" => "proc.pid",
        "Threads" => "common.threads",
        "StartTime" => "proc.start",
        "Status" => "common.status",
        "CPU" => "common.cpu",
        "Memory" => "common.memory",
        "Swap" => "proc.swap",
        "MemoryPss" => "proc.pss",
        "DiskRead" => "proc.disk_read",
        "DiskWrite" => "proc.disk_write",
        "Network" => "proc.network",
        "CPUTime" => "proc.cpu_time",
        "FDs" => "proc.fds",
        "Nice" => "proc.nice",
        _ => "common.name",
    }
}

/// The hidden sort columns for one configuration snapshot, decoded
/// through the shell's token boundary with GPUI's load gate: the set
/// applies only when explicitly configured or non-empty; an invalid
/// set (Name listed, duplicate, unknown token) drops wholesale.
fn hidden_columns(config: &Config) -> HashSet<SortCol> {
    match hidden_from_tokens(&config.process_hidden_columns) {
        Some(hidden) if config.process_hidden_columns_configured || !hidden.is_empty() => hidden,
        _ => HashSet::new(),
    }
}

/// A hidden field can stay the saved preference, but cannot order the
/// live table or leave it without a visible sort indicator.
pub(super) fn effective_sort_column(
    config: &Config,
    snapshot: Option<&SystemSnapshot>,
    preferred: SortCol,
) -> SortCol {
    if hidden_columns(config).contains(&preferred)
        || preferred == SortCol::Swap && !swap_column_visible(snapshot)
    {
        SortCol::Name
    } else {
        preferred
    }
}

pub(super) fn sort_text((column, direction): (SortCol, SortDir)) -> String {
    let label = t(label_key(sort_token(column)));
    let arrow = match direction {
        SortDir::Asc => "↑",
        SortDir::Desc => "↓",
    };
    format!("{label} {arrow}")
}

/// Visible columns in the persisted band order with resolved widths:
/// drag preview > persisted override > contract default.
#[must_use]
pub(crate) fn visible_columns(
    config: &Config,
    preview: Option<(&'static str, f32)>,
    snapshot: Option<&SystemSnapshot>,
    sort: Option<(SortCol, SortDir)>,
) -> Vec<ColView> {
    let mut hidden = hidden_columns(config);
    if !swap_column_visible(snapshot) {
        hidden.insert(SortCol::Swap);
    }
    ordered_columns(&config.process_column_order)
        .into_iter()
        .filter(|spec| {
            spec.id == NAME_TOKEN
                || sort_from_token(spec.id).is_none_or(|col| !hidden.contains(&col))
        })
        .map(|spec| {
            let width = preview
                .filter(|(token, _)| *token == spec.id)
                .map_or_else(|| resolved(config, spec.id), |(_, width)| width);
            let label_key = label_key(spec.id);
            let active = sort.filter(|(column, _)| sort_token(*column) == spec.id);
            ColView {
                token: spec.id,
                label_key,
                heading: active.map_or_else(|| t(label_key).to_owned(), sort_text),
                sorted: active.is_some(),
                width,
                resizable: spec.id != NAME_TOKEN,
                numeric: spec.numeric,
            }
        })
        .collect()
}

/// Total content width of the table band: marker cell, inter-column
/// gaps and (only when CPU is visible) the trend span.
#[must_use]
pub(crate) fn table_width(columns: &[ColView]) -> f32 {
    SELECTION_WIDTH
        + columns
            .iter()
            .map(|column| COLUMN_GAP + column.slot_width())
            .sum::<f32>()
}

impl Session {
    /// Visible Applications columns with live widths (preview-aware).
    #[must_use]
    pub fn columns(&self) -> Vec<ColView> {
        visible_columns(
            &self.config_snapshot,
            self.col_preview,
            self.shell.projection().snapshot.as_ref(),
            Some(self.shell.process_sort),
        )
    }

    /// The currently hidden Applications columns decoded from the
    /// config snapshot (the save-current-view capture source).
    #[must_use]
    pub(super) fn current_hidden_columns(&self) -> HashSet<SortCol> {
        hidden_columns(&self.config_snapshot)
    }

    /// Open the column-visibility bar (GPUI columns dropdown parity).
    pub fn open_columns(&mut self) {
        if self.shell.page() == AppPage::Applications && self.shell.interaction_surface().is_none()
        {
            self.show_bar(LocalBar::Columns);
        }
    }

    pub fn column_picker_action(&mut self, action: ColumnPickerAction) {
        if self.local_bar != LocalBar::Columns
            || self.shell.page() != AppPage::Applications
            || self.confirmation_active()
        {
            return;
        }
        match action {
            ColumnPickerAction::SetVisible { token, visible } => {
                self.change_column_hidden(token, Some(!visible));
            }
            ColumnPickerAction::Move {
                token,
                direction,
                neighbor,
            } => self.move_column(token, direction, neighbor),
            ColumnPickerAction::Close => self.close_columns(),
        }
    }

    fn move_column(&mut self, token: &str, direction: ColumnMove, neighbor: &str) {
        if token == "Swap" && !swap_column_visible(self.shell.projection().snapshot.as_ref()) {
            return;
        }
        if let Some(order) = swap_neighbor(
            &self.config_snapshot.process_column_order,
            token,
            neighbor,
            direction,
        ) {
            self.cancel_col_drag();
            self.mutate_config(|config| config.process_column_order = order);
        }
    }

    /// Close the column-visibility bar.
    pub fn close_columns(&mut self) {
        self.close_bar(LocalBar::Columns);
    }

    /// Toggle one column's visibility through the config snapshot
    /// (GPUI dropdown item mirror): the identity column never hides,
    /// and Swap stays policy-hidden while no swap is configured.
    pub fn toggle_column(&mut self, token: &'static str) {
        self.change_column_hidden(token, None);
    }

    fn change_column_hidden(&mut self, token: &'static str, desired: Option<bool>) {
        let Some(column) = sort_from_token(token) else {
            return;
        };
        if column == SortCol::Name {
            return;
        }
        if column == SortCol::Swap
            && !swap_column_visible(self.shell.projection().snapshot.as_ref())
        {
            return;
        }
        let mut hidden = self.current_hidden_columns();
        let current = hidden.contains(&column);
        let desired = desired.unwrap_or(!current);
        if desired == current {
            return;
        }
        self.cancel_col_drag();
        if desired {
            hidden.insert(column);
        } else {
            hidden.remove(&column);
        }
        let tokens = hidden_tokens(&hidden);
        self.mutate_config(|config| {
            config.process_hidden_columns = tokens;
            config.process_hidden_columns_configured = true;
        });
        let config = self.config_snapshot.clone();
        self.restore_process_sort(&config);
    }

    pub(super) fn discard_replaced_column_drag(&mut self, published: &Config) {
        if self.col_drag.as_ref().is_some_and(|drag| {
            drag.start_width != resolved(published, drag.token)
                || published.process_column_order != self.config_snapshot.process_column_order
                || published.process_hidden_columns != self.config_snapshot.process_hidden_columns
        }) {
            self.cancel_col_drag();
        }
    }

    /// Resolved width of one column token (preview-aware).
    #[must_use]
    pub fn col_width(&self, token: &str) -> f32 {
        self.preview_or(token)
    }

    fn preview_or(&self, token: &str) -> f32 {
        self.col_preview
            .filter(|(preview_token, _)| *preview_token == token)
            .map_or_else(
                || resolved(&self.config_snapshot, token),
                |(_, width)| width,
            )
    }

    /// Begin a drag on a column handle. The anchor is fixed by the
    /// first move (shared drag law), so the press never moves the width.
    pub fn begin_col_drag(&mut self, token: &'static str) {
        self.cancel_col_drag();
        if !self.process_table_active()
            || !self
                .columns()
                .iter()
                .any(|column| column.resizable && column.token == token)
        {
            return;
        }
        let start_width = self.preview_or(token);
        self.col_drag = Some(ColDrag {
            token,
            start_width,
            anchor: None,
        });
    }

    /// Move the active drag to root-view x `page_x`, updating the
    /// preview width through the shared policy. No-op without a drag.
    pub fn drag_col_to(&mut self, page_x: f32) {
        if let Some(drag) = self.col_drag.as_mut()
            && page_x.is_finite()
        {
            let width = ColumnResizePolicy::PROCESS.clamp(width_from_drag(
                drag.start_width,
                &mut drag.anchor,
                page_x,
            ));
            let token = drag.token;
            self.col_preview = (width != drag.start_width).then_some((token, width));
        }
    }

    #[must_use]
    pub const fn column_drag_active(&self) -> bool {
        self.col_drag.is_some()
    }

    /// Losing the pointer, hiding a column or switching pages abandons
    /// the preview without touching the configuration coordinator.
    pub fn cancel_col_drag(&mut self) {
        self.col_drag = None;
        self.col_preview = None;
    }

    /// End the active drag, persisting the preview width through the
    /// configuration client (upsert by token, sorted like GPUI's
    /// save-side map). A press without movement writes nothing.
    pub fn end_col_drag(&mut self) {
        let drag = self.col_drag.take();
        let preview = self.col_preview.take();
        let (Some(drag), Some((token, width))) = (drag, preview) else {
            return;
        };
        if !self.process_table_active()
            || drag.token != token
            || drag.start_width != resolved(&self.config_snapshot, token)
            || !self.columns().iter().any(|column| column.token == token)
        {
            return;
        }
        self.mutate_config(|config| {
            config
                .process_col_widths
                .retain(|entry| entry.column != token);
            config.process_col_widths.push(ColumnWidthConfig {
                column: token.to_owned(),
                width,
            });
            config
                .process_col_widths
                .sort_by(|left, right| left.column.cmp(&right.column));
        });
    }
}

#[cfg(test)]
#[path = "../../tests/headless/columns_picker_tests.rs"]
mod picker_tests;
