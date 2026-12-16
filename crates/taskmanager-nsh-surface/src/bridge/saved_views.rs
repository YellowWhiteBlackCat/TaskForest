//! Saved process views (GPUI dashboard SavedViews panel parity):
//! review rows over the shell-owned preset vocabulary plus the
//! apply/save/remove/transfer intents. Persistence rides the config
//! snapshot through the owner config projection; hidden columns live
//! in the config snapshot (the NSH column authority) and apply
//! through the same tokens GPUI persists.

use taskforest_core::config::{Config, SavedViewTransferError};
use taskmanager_application::AppAction;
use taskmanager_application::AppPage;
use taskmanager_application::i18n::t;
use taskmanager_shell::saved_views::{
    SavedViewPreset, SavedViewTransferFeedback, export_saved_views_json, hidden_tokens,
    import_saved_views_json, preset_to_config, restore_saved_views, review_rows, save_current_view,
};
use taskmanager_shell::{ProcessStatusFilter, SortDir};

use super::LocalBar;
use super::Session;
use super::process_sort::write_process_sort;
use super::settings_axes::page_token;

/// One saved-view review row (GPUI card text folded to lines).
#[derive(Clone, Debug, PartialEq)]
pub struct SavedViewRowView {
    pub id: u64,
    pub title: String,
    pub detail: String,
    pub hidden_text: String,
    pub built_in: bool,
}

/// GPUI panels status wording for one preset filter.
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

/// Review rows in GPUI order (user views first, then built-ins).
pub(super) fn saved_view_rows(presets: &[SavedViewPreset]) -> Vec<SavedViewRowView> {
    review_rows(presets)
        .map(|preset| SavedViewRowView {
            id: preset.id,
            title: preset.display_name(),
            detail: format!(
                "{} · {} · {} {}",
                t("proc.mode_category_tree"),
                status_filter_label(preset.filter),
                preset.sort_col.label(),
                if preset.sort_asc { "↑" } else { "↓" }
            ),
            hidden_text: t("saved_views.hidden_columns")
                .replace("{count}", &preset.hidden_cols.len().to_string()),
            built_in: preset.built_in,
        })
        .collect()
}

impl Session {
    /// Restore user saved views from a config snapshot at the
    /// persistence edge (GPUI `apply_process_config` mirror); live
    /// identities survive republication through the owner fold.
    pub(super) fn restore_saved_views_from(&mut self, config: &Config) {
        let _ = restore_saved_views(
            &mut self.saved_views,
            &mut self.next_saved_view_id,
            &config.saved_process_views,
        );
    }

    /// Open the saved-views bar (GPUI SavedViews panel parity).
    pub fn open_saved_views(&mut self) {
        self.show_bar(LocalBar::SavedViews);
    }

    /// Close the saved-views bar.
    pub fn close_saved_views(&mut self) {
        self.close_bar(LocalBar::SavedViews);
    }

    /// Apply one preset (GPUI `apply_saved_view` mirror): status
    /// filter, absolute sort, hidden columns, dismiss the panel, and
    /// navigate to Applications. The search query stays unchanged.
    pub fn apply_saved_view(&mut self, id: u64) {
        if self.local_bar != LocalBar::SavedViews || self.confirmation_active() {
            return;
        }
        let Some(preset) = self
            .saved_views
            .iter()
            .find(|preset| preset.id == id)
            .cloned()
        else {
            return;
        };
        self.shell.set_process_status_filter(preset.filter);
        let direction = if preset.sort_asc {
            SortDir::Asc
        } else {
            SortDir::Desc
        };
        let sort = (preset.sort_col, direction);
        self.apply_process_sort(sort);
        let tokens = hidden_tokens(&preset.hidden_cols);
        self.close_saved_views();
        let page = AppPage::Applications;
        let effect = self.shell.apply_action(AppAction::SelectPage(page));
        self.reset_list_cursor();
        self.clear_process_preferences_target();
        self.queue(effect);
        // One owner publication for the preset, not separate config
        // revisions for columns, sort or remember-last-page.
        self.mutate_config(|config| {
            write_process_sort(config, sort);
            config.process_hidden_columns = tokens;
            config.process_hidden_columns_configured = true;
            config.last_page = page_token(page).to_owned();
        });
    }

    /// Remove one user view (built-ins are never removable, GPUI
    /// pill-condition mirror) and persist the remaining set.
    pub fn remove_saved_view(&mut self, id: u64) {
        let removable = self
            .saved_views
            .iter()
            .find(|preset| preset.id == id)
            .is_some_and(|preset| !preset.built_in);
        if !removable {
            return;
        }
        self.saved_views.retain(|preset| preset.id != id);
        self.persist_saved_views();
    }

    /// Save the current Applications view (filter/sort/hidden
    /// columns) under the next `Saved view {index}` name (GPUI
    /// save-current mirror); failure surfaces the GPUI notice line.
    pub fn save_current_saved_view(&mut self) {
        self.saved_view_notice = None;
        let preset = SavedViewPreset::restored(
            t("saved_views.custom_name").replace(
                "{index}",
                &self.next_saved_view_id.saturating_sub(3).to_string(),
            ),
            self.shell.process_status_filter,
            self.shell.process_sort.0,
            self.shell.process_sort.1 == SortDir::Asc,
            self.current_hidden_columns(),
        );
        match save_current_view(&mut self.saved_views, &mut self.next_saved_view_id, preset) {
            Ok(_id) => self.persist_saved_views(),
            Err(error) => self.saved_view_notice = Some(format!("View not saved: {error}")),
        }
    }

    /// Export the user views as the canonical transfer document.
    pub fn export_saved_views_text(&self) -> Result<String, SavedViewTransferError> {
        export_saved_views_json(&self.saved_views)
    }

    /// Record the export outcome (clipboard write result) as the
    /// typed transfer feedback (GPUI panel mirror).
    pub fn record_saved_view_export(&mut self, succeeded: bool) {
        self.saved_view_transfer_feedback = Some(if succeeded {
            SavedViewTransferFeedback::ExportCopied
        } else {
            SavedViewTransferFeedback::ExportFailed
        });
    }

    /// Record a transfer feedback directly (empty-clipboard lane).
    pub fn record_saved_view_transfer_feedback(&mut self, feedback: SavedViewTransferFeedback) {
        self.saved_view_transfer_feedback = Some(feedback);
    }

    /// Import a transfer document (GPUI panel mirror): success
    /// persists the widened set, failure records the typed feedback.
    pub fn import_saved_views_text(&mut self, text: &str) {
        self.saved_view_transfer_feedback = Some(
            match import_saved_views_json(&mut self.saved_views, &mut self.next_saved_view_id, text)
            {
                Ok(summary) => {
                    self.persist_saved_views();
                    SavedViewTransferFeedback::Imported(summary)
                }
                Err(_) => SavedViewTransferFeedback::ImportInvalid,
            },
        );
    }

    /// Write the user-view set into the config snapshot projection
    /// (GPUI `saved_views_to_config` mirror).
    fn persist_saved_views(&mut self) {
        let configs: Vec<_> = self
            .saved_views
            .iter()
            .filter_map(preset_to_config)
            .collect();
        self.mutate_config(|config| config.saved_process_views = configs);
    }
}
