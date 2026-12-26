//! Saved process views. The shell owns the presets and transfer vocabulary;
//! both hosts render this document and route the same bounded intents.

use std::sync::Arc;

use taskforest_core::config::Config;
use taskmanager_application::i18n::t;
use taskmanager_application::{AppAction, AppPage, ConfigSubmitError};
use taskmanager_shell::saved_views::{
    SavedViewPreset, SavedViewTransferFeedback, default_built_in_presets, export_saved_views_json,
    feedback_text, hidden_tokens, import_saved_views_json, preset_to_config, restore_saved_views,
    review_rows, save_current_view,
};
use taskmanager_shell::{ProcessStatusFilter, SortDir};

use super::columns::effective_sort_column;
use super::process_sort::write_process_sort;
use super::settings_axes::page_token;
use super::{LocalBar, Session};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedViewRowView {
    pub id: u64,
    pub title: String,
    pub detail: String,
    pub hidden_text: String,
    pub built_in: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedViewsDocument {
    pub rows: Vec<SavedViewRowView>,
    pub selected: Option<u64>,
    pub transfer_feedback: Option<String>,
    pub notice: Option<String>,
    importing: Option<SavedViewsLease>,
}

impl SavedViewsDocument {
    #[must_use]
    pub fn awaiting_import(&self) -> bool {
        self.importing.is_some()
    }

    pub(crate) fn import_lease(&self) -> Option<SavedViewsLease> {
        self.importing
    }

    /// Keyboard actions use the same exact preset IDs as rendered buttons.
    #[must_use]
    pub fn action_for_shortcut(&self, key: &str) -> Option<SavedViewsAction> {
        if key == "escape" {
            return Some(SavedViewsAction::Close);
        }
        if self.awaiting_import() {
            // The native input owns Enter, navigation and pasted data.
            return None;
        }
        Some(match key {
            "up" => SavedViewsAction::Move(SavedViewsMove::Previous),
            "down" => SavedViewsAction::Move(SavedViewsMove::Next),
            "home" => SavedViewsAction::Move(SavedViewsMove::First),
            "end" => SavedViewsAction::Move(SavedViewsMove::Last),
            "enter" => SavedViewsAction::Apply(self.selected?),
            "delete" => {
                let id = self.selected?;
                let row = self.rows.iter().find(|row| row.id == id && !row.built_in)?;
                SavedViewsAction::Remove(row.id)
            }
            "f2" => SavedViewsAction::SaveCurrent,
            "f5" => SavedViewsAction::Export,
            "f6" => SavedViewsAction::Import,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedViewsMove {
    Previous,
    Next,
    First,
    Last,
}

/// Established by the session on explicit import/export. A late reply cannot
/// affect a different operation or a reopened panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedViewsLease(u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedViewsAction {
    Move(SavedViewsMove),
    Select(u64),
    Apply(u64),
    Remove(u64),
    SaveCurrent,
    Import,
    ImportText(SavedViewsLease, String),
    Export,
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedViewsHostIntent {
    Import(SavedViewsLease),
    Export(SavedViewsLease, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedViewsCopyOutcome {
    Written,
    Requested,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Transfer {
    Import(SavedViewsLease),
    Export(SavedViewsLease),
}

enum TransferFeedback {
    Shared(SavedViewTransferFeedback),
    ExportRequested,
}

impl TransferFeedback {
    fn text(&self) -> String {
        match self {
            Self::Shared(feedback) => feedback_text(*feedback),
            Self::ExportRequested => t("about.copy_requested").to_owned(),
        }
    }
}

pub(super) struct SavedViewsState {
    presets: Vec<SavedViewPreset>,
    next_id: u64,
    selected: Option<u64>,
    feedback: Option<TransferFeedback>,
    notice: Option<String>,
    pending: Option<Transfer>,
    lease: u64,
}

impl Default for SavedViewsState {
    fn default() -> Self {
        let presets = default_built_in_presets();
        let next_id = presets.iter().map(|preset| preset.id).max().unwrap_or(0) + 1;
        Self {
            presets,
            next_id,
            selected: None,
            feedback: None,
            notice: None,
            pending: None,
            lease: 0,
        }
    }
}

impl SavedViewsState {
    fn document(&self) -> Arc<SavedViewsDocument> {
        Arc::new(SavedViewsDocument {
            rows: review_rows(&self.presets).map(row).collect(),
            selected: self.selected,
            transfer_feedback: self.feedback.as_ref().map(TransferFeedback::text),
            notice: self.notice.clone(),
            importing: self.import_lease(),
        })
    }

    fn import_lease(&self) -> Option<SavedViewsLease> {
        match self.pending {
            Some(Transfer::Import(lease)) => Some(lease),
            _ => None,
        }
    }

    fn new_lease(&mut self) -> Option<SavedViewsLease> {
        self.lease = self.lease.checked_add(1)?;
        self.feedback = None;
        self.notice = None;
        Some(SavedViewsLease(self.lease))
    }

    fn reconcile_selection(&mut self) {
        if !self
            .presets
            .iter()
            .any(|preset| Some(preset.id) == self.selected)
        {
            self.selected = review_rows(&self.presets).next().map(|preset| preset.id);
        }
    }

    fn move_selection(&mut self, motion: SavedViewsMove) {
        let rows = || review_rows(&self.presets);
        let len = self.presets.len();
        let current = rows()
            .position(|row| Some(row.id) == self.selected)
            .unwrap_or(0);
        let target = match motion {
            SavedViewsMove::Previous => current.saturating_sub(1),
            SavedViewsMove::Next => current.saturating_add(1).min(len.saturating_sub(1)),
            SavedViewsMove::First => 0,
            SavedViewsMove::Last => len.saturating_sub(1),
        };
        self.selected = rows().nth(target).map(|row| row.id);
    }

    fn transfer_feedback(&mut self, feedback: SavedViewTransferFeedback) {
        self.feedback = Some(TransferFeedback::Shared(feedback));
    }

    fn note_submit_error(&mut self, error: ConfigSubmitError) {
        self.notice = Some(t("settings.config_not_queued").replace("{error}", &error.to_string()));
    }
}

fn status_filter_label(filter: ProcessStatusFilter) -> &'static str {
    match filter {
        ProcessStatusFilter::All => t("common.all"),
        ProcessStatusFilter::Running => t("saved_views.running"),
        ProcessStatusFilter::Sleeping => t("saved_views.sleeping"),
        ProcessStatusFilter::Stopped => t("saved_views.stopped"),
        ProcessStatusFilter::Zombie => t("saved_views.zombie"),
        ProcessStatusFilter::Other => t("saved_views.other"),
    }
}

fn row(preset: &SavedViewPreset) -> SavedViewRowView {
    SavedViewRowView {
        id: preset.id,
        title: preset.display_name(),
        detail: format!(
            "{} · {} {}",
            status_filter_label(preset.filter),
            preset.sort_col.label(),
            if preset.sort_asc { "↑" } else { "↓" }
        ),
        hidden_text: t("saved_views.hidden_columns")
            .replace("{count}", &preset.hidden_cols.len().to_string()),
        built_in: preset.built_in,
    }
}

impl Session {
    pub(super) fn saved_views_document(&self) -> Option<Arc<SavedViewsDocument>> {
        (self.local_bar == LocalBar::SavedViews).then(|| self.saved_views.document())
    }

    pub(super) fn restore_saved_views_from(&mut self, config: &Config) {
        let state = &mut self.saved_views;
        if let Err(error) = restore_saved_views(
            &mut state.presets,
            &mut state.next_id,
            &config.saved_process_views,
        ) {
            state.notice =
                Some(t("settings.config_not_saved").replace("{kind}", &error.to_string()));
        }
        state.reconcile_selection();
    }

    pub(super) fn note_saved_views_rollback(&mut self, canonical: &Config, notice: &str) {
        if self.config_snapshot.saved_process_views != canonical.saved_process_views {
            self.saved_views.feedback = None;
            self.saved_views.notice = Some(notice.to_owned());
        }
    }

    pub fn open_saved_views(&mut self) {
        if self.local_bar != LocalBar::SavedViews && self.show_bar(LocalBar::SavedViews) {
            self.saved_views.selected = None;
            self.saved_views.reconcile_selection();
        }
    }

    pub fn close_saved_views(&mut self) {
        if self.local_bar == LocalBar::SavedViews && !self.confirmation_active() {
            self.saved_views.pending = None;
            self.close_bar(LocalBar::SavedViews);
        }
    }

    fn saved_views_owns_input(&self) -> bool {
        self.local_bar == LocalBar::SavedViews && !self.confirmation_active()
    }

    pub fn saved_views_action(&mut self, action: SavedViewsAction) -> Option<SavedViewsHostIntent> {
        if !self.saved_views_owns_input()
            || self.saved_views.import_lease().is_some()
                && !matches!(
                    action,
                    SavedViewsAction::Close | SavedViewsAction::ImportText(..)
                )
        {
            return None;
        }
        match action {
            SavedViewsAction::Close => self.close_saved_views(),
            SavedViewsAction::Move(motion) => self.saved_views.move_selection(motion),
            SavedViewsAction::Select(id) => {
                if self
                    .saved_views
                    .presets
                    .iter()
                    .any(|preset| preset.id == id)
                {
                    self.saved_views.selected = Some(id);
                }
            }
            SavedViewsAction::Apply(id) => self.apply_saved_view(id),
            SavedViewsAction::Remove(id) => self.remove_saved_view(id),
            SavedViewsAction::SaveCurrent => self.save_current_saved_view(),
            SavedViewsAction::ImportText(lease, text) => {
                self.finish_saved_views_import(lease, Some(&text));
            }
            SavedViewsAction::Import => {
                let lease = self.saved_views.new_lease()?;
                self.saved_views.pending = Some(Transfer::Import(lease));
                return Some(SavedViewsHostIntent::Import(lease));
            }
            SavedViewsAction::Export => {
                let lease = self.saved_views.new_lease()?;
                self.saved_views.pending = None;
                match export_saved_views_json(&self.saved_views.presets) {
                    Ok(text) => {
                        self.saved_views.pending = Some(Transfer::Export(lease));
                        return Some(SavedViewsHostIntent::Export(lease, text));
                    }
                    Err(_) => self
                        .saved_views
                        .transfer_feedback(SavedViewTransferFeedback::ExportFailed),
                }
            }
        }
        None
    }

    pub fn finish_saved_views_export(
        &mut self,
        lease: SavedViewsLease,
        outcome: SavedViewsCopyOutcome,
    ) {
        if !self.saved_views_owns_input()
            || self.saved_views.pending != Some(Transfer::Export(lease))
        {
            return;
        }
        self.saved_views.pending = None;
        match outcome {
            SavedViewsCopyOutcome::Written => {
                self.saved_views
                    .transfer_feedback(SavedViewTransferFeedback::ExportCopied);
            }
            SavedViewsCopyOutcome::Requested => {
                self.saved_views.feedback = Some(TransferFeedback::ExportRequested);
            }
            SavedViewsCopyOutcome::Failed => {
                self.saved_views
                    .transfer_feedback(SavedViewTransferFeedback::ExportFailed);
            }
        }
    }

    pub fn finish_saved_views_import(&mut self, lease: SavedViewsLease, text: Option<&str>) {
        if !self.saved_views_owns_input()
            || self.saved_views.pending != Some(Transfer::Import(lease))
        {
            return;
        }
        self.saved_views.pending = None;
        let Some(text) = text.filter(|text| !text.trim().is_empty()) else {
            self.saved_views
                .transfer_feedback(SavedViewTransferFeedback::ClipboardEmpty);
            return;
        };
        let mut candidate = self.saved_views.presets.clone();
        let mut next_id = self.saved_views.next_id;
        match import_saved_views_json(&mut candidate, &mut next_id, text) {
            Ok(summary) => {
                if self.commit_saved_views(candidate, next_id) {
                    self.saved_views
                        .transfer_feedback(SavedViewTransferFeedback::Imported(summary));
                }
            }
            Err(_) => self
                .saved_views
                .transfer_feedback(SavedViewTransferFeedback::ImportInvalid),
        }
    }

    fn apply_saved_view(&mut self, id: u64) {
        let Some(preset) = self
            .saved_views
            .presets
            .iter()
            .find(|preset| preset.id == id)
        else {
            return;
        };
        let (filter, column) = (preset.filter, preset.sort_col);
        let direction = if preset.sort_asc {
            SortDir::Asc
        } else {
            SortDir::Desc
        };
        let sort = (column, direction);
        let tokens = hidden_tokens(&preset.hidden_cols);
        let page = AppPage::Applications;
        // Commit all persisted axes together before changing an in-memory
        // filter or clearing an exact process selection. No partial apply on
        // NotReady/Backpressure, and the current query remains untouched.
        if let Err(error) = self.try_mutate_config(|config| {
            write_process_sort(config, sort);
            config.process_hidden_columns = tokens;
            config.process_hidden_columns_configured = true;
            config.last_page = page_token(page).to_owned();
        }) {
            self.saved_views.note_submit_error(error);
            return;
        }
        self.shell.set_process_status_filter(filter);
        // Like the old desktop's effective sort, a hidden preference is
        // still saved intact but the current table sorts by a visible field.
        // Apply the same rule now and on the eventual owner publication.
        let visible = effective_sort_column(
            &self.config_snapshot,
            self.shell.projection().snapshot.as_ref(),
            column,
        );
        self.apply_process_sort((visible, direction));
        self.close_saved_views();
        let effect = self.shell.apply_action(AppAction::SelectPage(page));
        self.reset_list_cursor();
        self.clear_process_preferences_target();
        self.queue(effect);
    }

    fn remove_saved_view(&mut self, id: u64) {
        let state = &self.saved_views;
        if !state
            .presets
            .iter()
            .any(|preset| preset.id == id && preset.is_user_saved())
        {
            return;
        }
        let mut candidate = state.presets.clone();
        candidate.retain(|preset| preset.id != id);
        self.commit_saved_views(candidate, state.next_id);
    }

    fn save_current_saved_view(&mut self) {
        let mut candidate = self.saved_views.presets.clone();
        let mut next_id = self.saved_views.next_id;
        let preset = SavedViewPreset::restored(
            t("saved_views.custom_name").replace("{index}", &next_id.saturating_sub(3).to_string()),
            self.shell.process_status_filter,
            self.shell.process_sort.0,
            self.shell.process_sort.1 == SortDir::Asc,
            self.current_hidden_columns(),
        );
        match save_current_view(&mut candidate, &mut next_id, preset) {
            Ok(id) => {
                if self.commit_saved_views(candidate, next_id) {
                    self.saved_views.selected = Some(id);
                }
            }
            Err(error) => {
                self.saved_views.notice =
                    Some(t("settings.config_not_saved").replace("{kind}", &error.to_string()));
            }
        }
    }

    fn commit_saved_views(&mut self, candidate: Vec<SavedViewPreset>, next_id: u64) -> bool {
        let configs = candidate.iter().filter_map(preset_to_config).collect();
        self.saved_views.notice = None;
        if let Err(error) = self.try_mutate_config(|config| config.saved_process_views = configs) {
            self.saved_views.note_submit_error(error);
            return false;
        }
        self.saved_views.presets = candidate;
        self.saved_views.next_id = next_id;
        self.saved_views.reconcile_selection();
        true
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_saved_views_tests.rs"]
mod tests;
