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
use taskmanager_application::i18n::t;
use taskmanager_shell::SortCol;
use taskmanager_shell::presentation::swap_column_visible;
use taskmanager_shell::saved_views::{hidden_from_tokens, hidden_tokens, sort_from_token};
use taskmanager_ui_contract::columns::width_from_drag;
use taskmanager_ui_contract::{ColumnResizePolicy, PROCESS_COLUMNS};

use super::devices::LocalBar;
use super::{ColView, Session};

/// The resizable Applications columns keep stable persisted tokens for
/// the drag handle call sites; every non-Name spec token is resizable.
pub(crate) const CPU_TOKEN: &str = "CPU";
pub(crate) const NAME_TOKEN: &str = "Name";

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
}

/// Toggle rows for one snapshot (swap policy folded inside).
#[must_use]
pub(crate) fn column_toggles_for(
    config: &Config,
    snapshot: Option<&taskforest_core::core::metrics::SystemSnapshot>,
) -> Vec<ColumnToggleView> {
    column_toggles(config, !swap_column_visible(snapshot))
}

/// Every contract column in canonical order with its toggle state.
/// `swap_auto_hidden` is the caller's policy fold (GPUI page metrics).
#[must_use]
pub(crate) fn column_toggles(config: &Config, swap_auto_hidden: bool) -> Vec<ColumnToggleView> {
    let hidden = hidden_columns(config);
    PROCESS_COLUMNS
        .iter()
        .map(|spec| {
            let column = sort_from_token(spec.id);
            let auto_hidden = column == Some(SortCol::Swap) && swap_auto_hidden;
            ColumnToggleView {
                token: spec.id,
                label: t(label_key(spec.id)).to_owned(),
                hidden: column.is_some_and(|col| hidden.contains(&col)),
                disabled: !spec.hideable || auto_hidden,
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

/// Visible columns in canonical contract order with resolved widths:
/// drag preview > persisted override > contract default.
#[must_use]
pub(crate) fn visible_columns(
    config: &Config,
    preview: Option<(&'static str, f32)>,
) -> Vec<ColView> {
    let hidden = hidden_columns(config);
    PROCESS_COLUMNS
        .iter()
        .filter(|spec| {
            spec.id == NAME_TOKEN
                || sort_from_token(spec.id).is_none_or(|col| !hidden.contains(&col))
        })
        .map(|spec| {
            let width = preview
                .filter(|(token, _)| *token == spec.id)
                .map_or_else(|| resolved(config, spec.id), |(_, width)| width);
            ColView {
                token: spec.id,
                label_key: label_key(spec.id),
                width,
                resizable: spec.id != NAME_TOKEN,
                numeric: spec.numeric,
            }
        })
        .collect()
}

/// Total content width of the table band: marker cell, inter-column
/// gaps, the CPU trend span, and the trailing sort-status text.
#[must_use]
pub(crate) fn table_width(columns: &[ColView]) -> f32 {
    let cells: f32 = columns.iter().map(|column| column.width).sum();
    let gaps = (columns.len() as f32 + 1.0) * 8.0;
    let trend = if columns.iter().any(|column| column.token == CPU_TOKEN) {
        56.0
    } else {
        0.0
    };
    cells + gaps + trend + TRAILING_TEXT_WIDTH
}

const TRAILING_TEXT_WIDTH: f32 = 96.0;

impl Session {
    /// Visible Applications columns with live widths (preview-aware).
    #[must_use]
    pub fn columns(&self) -> Vec<ColView> {
        visible_columns(&self.config_snapshot, self.col_preview)
    }

    /// The currently hidden Applications columns decoded from the
    /// config snapshot (the save-current-view capture source).
    #[must_use]
    pub(super) fn current_hidden_columns(&self) -> HashSet<SortCol> {
        hidden_columns(&self.config_snapshot)
    }

    /// Open the column-visibility bar (GPUI columns dropdown parity).
    pub fn open_columns(&mut self) {
        self.local_bar = LocalBar::Columns;
    }

    /// Close the column-visibility bar.
    pub fn close_columns(&mut self) {
        self.close_bar(LocalBar::Columns);
    }

    /// Toggle one column's visibility through the config snapshot
    /// (GPUI dropdown item mirror): the identity column never hides,
    /// and Swap stays policy-hidden while no swap is configured.
    pub fn toggle_column(&mut self, token: &'static str) {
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
        if !hidden.insert(column) {
            hidden.remove(&column);
        }
        let tokens = hidden_tokens(&hidden);
        self.mutate_config(|config| {
            config.process_hidden_columns = tokens;
            config.process_hidden_columns_configured = true;
        });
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
        if let Some(drag) = self.col_drag.as_mut() {
            let width = ColumnResizePolicy::PROCESS.clamp(width_from_drag(
                drag.start_width,
                &mut drag.anchor,
                page_x,
            ));
            let token = drag.token;
            self.col_preview = Some((token, width));
        }
    }

    /// End the active drag, persisting the preview width through the
    /// configuration client (upsert by token, sorted like GPUI's
    /// save-side map). A press without movement writes nothing.
    pub fn end_col_drag(&mut self) {
        self.col_drag = None;
        let Some((token, width)) = self.col_preview.take() else {
            return;
        };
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
