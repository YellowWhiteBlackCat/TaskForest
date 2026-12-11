//! Theme-derived values bound into the NSH root view model.

use taskmanager_theme::tokens::{RowDensity, UiSize};

use taskforest_core::config::Config;

/// Combined skin/font/mode/contrast theme key bound by the root token rebind.
pub(crate) fn theme_key(config: &Config) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        config.skin,
        config.ui_font,
        config.mono_font,
        config.mode,
        if config.hc { "1" } else { "0" }
    )
}

/// Body font size for the persisted UI-size token.
pub(crate) fn ui_font_size(config: &Config) -> f32 {
    UiSize::from_config_token(&config.ui_size)
        .body_font_size()
        .0
}

/// Body line height for the persisted row-density token.
pub(crate) fn density_line_height(config: &Config) -> f32 {
    RowDensity::from_config_token(&config.density)
        .unwrap_or(RowDensity::Comfortable)
        .line_height()
        .0
}
