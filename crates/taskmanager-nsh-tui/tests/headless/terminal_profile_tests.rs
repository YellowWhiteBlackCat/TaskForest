//! The terminal profile this host paints under, and the receipt it writes.

use taskmanager_application::i18n::Language;

use crate::profile::{
    ColorMode, GlyphMode, MouseMode, TerminalProfile, ascii_cell_symbol, mouse_mode_from_signals,
};

#[test]
fn profile_resolves_the_runner_signal_matrix() {
    let cases = [
        (
            Some("dumb"),
            None,
            false,
            None,
            Some("zh_CN.UTF-8"),
            Language::Zh,
            GlyphMode::Ascii,
            ColorMode::Monochrome,
        ),
        (
            Some("xterm-256color"),
            None,
            false,
            Some("ascii"),
            Some("zh_CN.UTF-8"),
            Language::Zh,
            GlyphMode::Ascii,
            ColorMode::Ansi256,
        ),
        (
            Some("xterm-256color"),
            None,
            false,
            None,
            Some("zh_CN"),
            Language::Zh,
            GlyphMode::Unicode,
            ColorMode::Ansi256,
        ),
        (
            Some("xterm"),
            None,
            false,
            None,
            Some("en_US.UTF-8"),
            Language::En,
            GlyphMode::Unicode,
            ColorMode::Ansi16,
        ),
        (
            Some("xterm-256color"),
            Some("truecolor"),
            false,
            None,
            Some("en_US.UTF-8"),
            Language::En,
            GlyphMode::Unicode,
            ColorMode::TrueColor,
        ),
        (
            Some("xterm-256color"),
            None,
            true,
            None,
            Some("en_US.UTF-8"),
            Language::En,
            GlyphMode::Unicode,
            ColorMode::Monochrome,
        ),
    ];
    for (term, color_term, no_color, glyph, locale, language, glyphs, color) in cases {
        let profile =
            TerminalProfile::from_signals(term, color_term, no_color, glyph, locale, language);
        assert_eq!(profile.glyphs, glyphs, "{term:?}");
        assert_eq!(profile.color, color, "{term:?}");
    }
}

#[test]
fn the_receipt_describes_the_profile_the_run_painted_under() {
    let profile = TerminalProfile::from_signals(
        Some("xterm-256color"),
        None,
        false,
        None,
        Some("en_US.UTF-8"),
        Language::En,
    );
    assert_eq!(
        profile.marker(),
        "TUI_CAPTURE_MARKER event=terminal_profile language=en glyphs=unicode color=ansi256\n"
    );
}

#[test]
fn mouse_capture_is_optional_from_startup_signals() {
    assert_eq!(mouse_mode_from_signals(None), MouseMode::On);
    assert_eq!(mouse_mode_from_signals(Some("on")), MouseMode::On);
    assert_eq!(mouse_mode_from_signals(Some("off")), MouseMode::Off);
    assert_eq!(mouse_mode_from_signals(Some(" DISABLED ")), MouseMode::Off);
    assert_eq!(mouse_mode_from_signals(Some("0")), MouseMode::Off);
}

#[test]
fn every_non_ascii_cell_substitute_stays_one_cell() {
    for symbol in ["—", "│", "┌", "▁", "█", "…", "✓", "▲", "→", "◇", "▤", "⚙"]
    {
        let replacement = ascii_cell_symbol(symbol);
        assert!(
            replacement.chars().count() == 1 && replacement.is_ascii(),
            "{symbol} -> {replacement}"
        );
    }
}
