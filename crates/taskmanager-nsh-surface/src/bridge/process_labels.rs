//! Per-process custom label editor state and configuration persistence.
//!
//! The properties panel owns one editor per open frozen process target. A
//! draft never changes another process, never survives a closed or replaced
//! panel, and persists only through the shared configuration mutation seam.
//! Resolution and validation stay in `taskforest-core`; this bridge module
//! only maps typed actions, bounded input, and localized notices.

use taskforest_core::core::process::custom_label::{
    MAX_PROCESS_LABEL_ALIAS_CHARS, MAX_PROCESS_LABEL_CATEGORY_CHARS, ProcessCustomLabel,
    ProcessCustomLabelConfig, process_custom_label_for, remove_process_custom_label,
    sanitize_process_custom_label, set_process_custom_label,
};
use taskforest_core::core::process::{ProcessItem, ProcessLiveKey};
use taskmanager_application::i18n::{process_custom_label_error_label, t};
use taskmanager_shell::presentation::{process_custom_label_name, process_custom_label_row_text};

use super::{PropertiesLease, Session};
use crate::text::one_line;

/// View of the per-process custom label editor for the open properties panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessLabelEditorView {
    /// Current alias-tag draft.
    pub alias: String,
    /// Current category-label draft.
    pub category: String,
    /// Whether the category badge is highlighted.
    pub highlight: bool,
    /// Whether a valid persisted label already applies to this process.
    pub has_saved_label: bool,
    /// Whether the current draft can be saved by the core validator.
    pub can_save: bool,
    /// Whether there is saved or draft content the Clear action can remove.
    pub can_clear: bool,
    /// Typed validation or save failure copy, when present.
    pub notice: Option<String>,
}

/// User actions accepted by the label editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcessLabelAction {
    /// Replace the alias tag draft from the text input.
    EditAlias(String),
    /// Replace the category label draft from the text input.
    EditCategory(String),
    /// Toggle the highlight badge emphasis.
    ToggleHighlight,
    /// Validate and persist the draft against the exact frozen target.
    Save,
    /// Remove the saved label and clear the draft.
    Clear,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ProcessLabelEditorState {
    alias: String,
    category: String,
    highlight: bool,
    notice: Option<String>,
}

impl ProcessLabelEditorState {
    pub(super) fn load(item: &ProcessItem, labels: &[ProcessCustomLabelConfig]) -> Self {
        let Some(label) = process_custom_label_for(item, labels) else {
            return Self::default();
        };
        Self {
            alias: label.alias.unwrap_or_default(),
            category: label.category.unwrap_or_default(),
            highlight: label.highlight,
            notice: None,
        }
    }
}

fn clamp_input(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

impl Session {
    pub(super) fn process_label_editor_view(
        &self,
        target: &taskforest_core::core::process::FrozenProcessIdentity,
        item: &ProcessItem,
    ) -> ProcessLabelEditorView {
        let labels = &self.config_snapshot.process_custom_labels;
        let saved = process_custom_label_for(item, labels);
        let draft = &self.details.custom_label;
        let candidate = ProcessCustomLabelConfig {
            pid: target.pid,
            start_token: target.authoritative_start_token().unwrap_or_default(),
            alias: draft.alias.clone(),
            category: draft.category.clone(),
            highlight: draft.highlight,
        };
        ProcessLabelEditorView {
            alias: draft.alias.clone(),
            category: draft.category.clone(),
            highlight: draft.highlight,
            has_saved_label: saved.is_some(),
            can_save: sanitize_process_custom_label(&candidate).is_ok(),
            can_clear: saved.is_some()
                || !draft.alias.trim().is_empty()
                || !draft.category.trim().is_empty()
                || draft.highlight,
            notice: draft.notice.clone(),
        }
    }

    fn valid_process_label_target(&self, lease: PropertiesLease) -> Option<ProcessLiveKey> {
        if self.confirmation_active() {
            return None;
        }
        let (target, _) = self.properties_target()?;
        if self.details.opening != lease.opening {
            return None;
        }
        let key = target.live_key()?;
        (key == lease.target).then_some(key)
    }

    /// Apply one editor action to the exact open properties lease.
    ///
    /// A stale or closed panel cannot edit or persist a label. The mutation
    /// goes through the owner configuration snapshot and client, so a real
    /// session writes the same records that a cold restart observes.
    pub fn apply_process_label_action(
        &mut self,
        lease: PropertiesLease,
        action: ProcessLabelAction,
    ) -> bool {
        let Some(target) = self.valid_process_label_target(lease) else {
            return false;
        };
        match action {
            ProcessLabelAction::EditAlias(text) => {
                self.details.custom_label.alias = clamp_input(&text, MAX_PROCESS_LABEL_ALIAS_CHARS);
                self.details.custom_label.notice = None;
            }
            ProcessLabelAction::EditCategory(text) => {
                self.details.custom_label.category =
                    clamp_input(&text, MAX_PROCESS_LABEL_CATEGORY_CHARS);
                self.details.custom_label.notice = None;
            }
            ProcessLabelAction::ToggleHighlight => {
                self.details.custom_label.highlight = !self.details.custom_label.highlight;
                self.details.custom_label.notice = None;
            }
            ProcessLabelAction::Save => self.save_process_label(target),
            ProcessLabelAction::Clear => self.clear_process_label(target),
        }
        true
    }

    fn save_process_label(&mut self, target: ProcessLiveKey) {
        let draft = &self.details.custom_label;
        let config = ProcessCustomLabelConfig {
            pid: target.pid(),
            start_token: target.start_token(),
            alias: draft.alias.clone(),
            category: draft.category.clone(),
            highlight: draft.highlight,
        };
        let mut labels = self.config_snapshot.process_custom_labels.clone();
        let normalized = match set_process_custom_label(&mut labels, &config) {
            Ok(normalized) => normalized,
            Err(error) => {
                self.details.custom_label.notice =
                    Some(process_custom_label_error_label(error).to_owned());
                return;
            }
        };
        if self
            .try_mutate_config(move |next| next.process_custom_labels = labels)
            .is_err()
        {
            self.details.custom_label.notice = Some(t("proc.custom_label_save_failed").to_owned());
            return;
        }
        self.details.custom_label.alias = normalized.alias;
        self.details.custom_label.category = normalized.category;
        self.details.custom_label.highlight = normalized.highlight;
        self.details.custom_label.notice = None;
    }

    fn clear_process_label(&mut self, target: ProcessLiveKey) {
        let mut labels = self.config_snapshot.process_custom_labels.clone();
        if remove_process_custom_label(&mut labels, target)
            && self
                .try_mutate_config(move |next| next.process_custom_labels = labels)
                .is_err()
        {
            self.details.custom_label.notice = Some(t("proc.custom_label_save_failed").to_owned());
            return;
        }
        self.details.custom_label = ProcessLabelEditorState::default();
    }

    /// Seed one valid custom label for the demo process row used by captures.
    pub fn seed_demo_process_label(&mut self) {
        if !self.demo || self.platform.is_some() {
            return;
        }
        let Some(key) = self
            .shell
            .projection()
            .processes_slice()
            .iter()
            .find(|item| item.pid == 4201)
            .and_then(ProcessLiveKey::from_process)
        else {
            return;
        };
        let config = ProcessCustomLabelConfig {
            pid: key.pid(),
            start_token: key.start_token(),
            alias: "Editor".into(),
            category: "Work".into(),
            highlight: true,
        };
        let mut labels = self.config_snapshot.process_custom_labels.clone();
        if set_process_custom_label(&mut labels, &config).is_err() {
            return;
        }
        self.mutate_config(move |next| next.process_custom_labels = labels);
    }

    /// Resolve a process row's configured custom label for the shared row.
    pub(super) fn process_custom_label(&self, item: &ProcessItem) -> Option<ProcessCustomLabel> {
        process_custom_label_for(item, &self.config_snapshot.process_custom_labels)
    }
}

/// Display title for the properties panel, honoring a configured alias tag.
pub(super) fn properties_title(original: &str, label: Option<&ProcessCustomLabel>) -> String {
    one_line(&process_custom_label_name(original, label)).into_owned()
}

/// Visible row name shared by rows that carry a label.
pub(super) fn process_row_name(original: &str, label: Option<&ProcessCustomLabel>) -> String {
    one_line(&process_custom_label_row_text(original, label)).into_owned()
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_process_labels_tests.rs"]
mod tests;
