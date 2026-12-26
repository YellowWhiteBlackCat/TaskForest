//! Per-process custom label presentation shared by every frontend.
//!
//! The core resolver owns exact live-identity matching and validation; this
//! module only folds a resolved label into the visible alias and badge copy.

use taskforest_core::core::process::custom_label::{ProcessCustomLabel, ProcessCustomLabelError};
use taskmanager_application::i18n::{process_custom_label_error_label, t};

/// Display the alias tag when configured, otherwise the original row name.
#[must_use]
pub fn process_custom_label_name(original: &str, label: Option<&ProcessCustomLabel>) -> String {
    label
        .and_then(|label| label.alias.as_deref())
        .unwrap_or(original)
        .to_owned()
}

/// Render the category badge, with the shared highlighted marker when set.
#[must_use]
pub fn process_custom_label_badge(label: &ProcessCustomLabel) -> Option<String> {
    let category = label.category.as_deref()?;
    if label.highlight {
        Some(t("proc.custom_label_highlight_badge").replace("{label}", category))
    } else {
        Some(category.to_owned())
    }
}

/// Render one process row's visible identity with its optional badge.
#[must_use]
pub fn process_custom_label_row_text(original: &str, label: Option<&ProcessCustomLabel>) -> String {
    let name = process_custom_label_name(original, label);
    match label.and_then(process_custom_label_badge) {
        Some(badge) => format!("{name} · {badge}"),
        None => name,
    }
}

/// Resolve one typed custom-label validation failure to localized copy.
#[must_use]
pub fn process_custom_label_error_text(error: ProcessCustomLabelError) -> String {
    process_custom_label_error_label(error).to_owned()
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/process_label_tests.rs"]
mod tests;
