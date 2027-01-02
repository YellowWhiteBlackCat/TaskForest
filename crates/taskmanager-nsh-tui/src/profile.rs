//! The terminal profile this host paints under.
//!
//! A terminal is not a pixel surface: the environment signals decide which
//! colors the terminal can carry and which glyph repertoire it can show.
//! The host resolves that profile once at startup and applies it to the
//! painted frame (color depth on the platform capabilities, an ASCII cell
//! pass on the way to the terminal). The capture receipt reports the same
//! profile, so a receipt never describes a profile the product did not
//! paint under.

use std::env;

use nsh_platform_tui::ColorDepth;
use ratatui::backend::{Backend, ClearType, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};
use taskmanager_application::i18n::{Language, current_language};

const GLYPH_OVERRIDE_ENV: &str = "TM_TUI_GLYPHS";
const MOUSE_OVERRIDE_ENV: &str = "TM_TUI_MOUSE";

/// Whether interactive mouse capture is requested at startup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MouseMode {
    /// Capture and translate pointer events.
    On,
    /// Leave the terminal's native pointer selection untouched.
    Off,
}

/// Resolve the optional mouse-capture switch from an environment value.
#[must_use]
pub(crate) fn mouse_mode_from_signals(value: Option<&str>) -> MouseMode {
    match value.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("off" | "0" | "false" | "disabled" | "none") => MouseMode::Off,
        _ => MouseMode::On,
    }
}

/// The glyph repertoire the terminal can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GlyphMode {
    /// The shared Unicode icon vocabulary and block-graph markers.
    Unicode,
    /// Portable ASCII substitutes for every non-ASCII cell.
    Ascii,
}

impl GlyphMode {
    /// The receipt label for this repertoire.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Unicode => "unicode",
            Self::Ascii => "ascii",
        }
    }
}

/// The color depth the terminal can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColorMode {
    /// 24-bit RGB escape sequences.
    TrueColor,
    /// The xterm 256-color palette.
    Ansi256,
    /// The base/bright ANSI palette.
    Ansi16,
    /// No color: states and marks use reverse video, bold and dim alone.
    Monochrome,
}

impl ColorMode {
    /// The receipt label for this depth.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::TrueColor => "truecolor",
            Self::Ansi256 => "ansi256",
            Self::Ansi16 => "ansi16",
            Self::Monochrome => "monochrome",
        }
    }

    /// The platform depth the frame is painted at.
    pub(crate) const fn depth(self) -> ColorDepth {
        match self {
            Self::TrueColor => ColorDepth::TrueColor,
            Self::Ansi256 => ColorDepth::Ansi256,
            Self::Ansi16 => ColorDepth::Ansi16,
            Self::Monochrome => ColorDepth::Monochrome,
        }
    }
}

/// The resolved terminal profile of this run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TerminalProfile {
    /// The UI language the catalog renders in.
    pub(crate) language: Language,
    /// The glyph repertoire the frame may use.
    pub(crate) glyphs: GlyphMode,
    /// The color depth the platform may paint at.
    pub(crate) color: ColorMode,
    /// Whether the host requested mouse capture.
    pub(crate) mouse: MouseMode,
}

impl TerminalProfile {
    /// Resolve the profile from the terminal signals of this process.
    pub(crate) fn resolve() -> Self {
        let term = env::var("TERM").ok();
        let color_term = env::var("COLORTERM").ok();
        let no_color = env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
        let glyph_override = env::var(GLYPH_OVERRIDE_ENV).ok();
        let locale = env::var("LC_ALL")
            .ok()
            .or_else(|| env::var("LC_CTYPE").ok())
            .or_else(|| env::var("LANG").ok());
        let mouse = mouse_mode_from_signals(env::var(MOUSE_OVERRIDE_ENV).ok().as_deref());
        let mut profile = Self::from_signals(
            term.as_deref(),
            color_term.as_deref(),
            no_color,
            glyph_override.as_deref(),
            locale.as_deref(),
            current_language(),
        );
        profile.mouse = mouse;
        profile
    }

    /// Resolve the profile from already-read signals. Pure: the same signals
    /// always produce the same profile, whatever the process environment
    /// holds later.
    pub(crate) fn from_signals(
        term: Option<&str>,
        color_term: Option<&str>,
        no_color: bool,
        glyph_override: Option<&str>,
        locale: Option<&str>,
        language: Language,
    ) -> Self {
        let dumb = term.is_some_and(|value| value.eq_ignore_ascii_case("dumb"));
        let color = if no_color || dumb {
            ColorMode::Monochrome
        } else if color_term.is_some_and(|value| {
            matches!(
                value.to_ascii_lowercase().as_str(),
                "truecolor" | "24bit" | "direct"
            )
        }) {
            ColorMode::TrueColor
        } else if term.is_some_and(|value| value.to_ascii_lowercase().contains("256color")) {
            ColorMode::Ansi256
        } else {
            ColorMode::Ansi16
        };
        let glyphs = match glyph_override
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("ascii") => GlyphMode::Ascii,
            Some("unicode") => GlyphMode::Unicode,
            _ if dumb => GlyphMode::Ascii,
            _ if language == Language::Zh => GlyphMode::Unicode,
            _ if locale.is_some_and(is_utf8_locale) => GlyphMode::Unicode,
            // For English a missing locale is not evidence that Unicode is
            // safe. The explicit override stays available for terminals whose
            // locale the host launcher does not export.
            _ => GlyphMode::Ascii,
        };
        Self {
            language,
            glyphs,
            color,
            mouse: MouseMode::On,
        }
    }

    /// The receipt line for the profile this run actually painted under.
    pub(crate) fn marker(self) -> String {
        format!(
            "TUI_CAPTURE_MARKER event=terminal_profile language={} glyphs={} color={}\n",
            self.language.code(),
            self.glyphs.name(),
            self.color.name(),
        )
    }
}

fn is_utf8_locale(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    value.contains("utf-8") || value.contains("utf8")
}

/// Replace one painted non-ASCII cell with a single ASCII cell.
///
/// The replacement is deliberately cell-local: a multi-cell string would make
/// the terminal buffer overlap after the frame geometry is already committed.
/// An unknown symbol becomes `?`, never a silent blank.
pub(crate) fn ascii_cell_symbol(symbol: &str) -> &'static str {
    match symbol {
        "—" | "–" | "─" | "━" | "╼" | "╾" => "-",
        "│" | "┃" | "╽" | "╿" => "|",
        "┌" | "┐" | "└" | "┘" | "├" | "┤" | "┬" | "┴" | "┼" | "╭" | "╮" | "╰" | "╯" | "╴" | "╵"
        | "╶" | "╷" => "+",
        "·" | "•" | "∙" | "⋅" | "░" | "▒" | "▁" | "▂" | "▃" | "▄" | "▅" | "▆" | "▇" => {
            "."
        }
        "█" | "▓" | "▉" | "▊" | "▋" | "▌" | "▍" | "▎" | "▏" => "#",
        "…" => ".",
        "×" | "✗" | "✕" | "✖" => "x",
        "✓" | "✔" => "v",
        "△" | "⚡" => "!",
        "↑" | "⇧" | "▴" | "▲" => "^",
        "↓" | "⇩" | "▾" | "▼" => "v",
        "←" | "⇦" | "◀" | "◁" => "<",
        "→" | "⇨" | "▶" | "▷" | "▸" | "›" => ">",
        "↔" | "⇄" => "=",
        "◇" | "○" | "◎" | "◌" => "o",
        "▤" | "▥" | "▦" | "▱" | "▣" | "▮" | "▭" | "◧" | "☷" | "≡" | "⌁" | "⌛" | "⌕" => {
            "="
        }
        "⚙" | "↗" | "↻" | "♡" | "⇥" | "⌘" | "Ⅱ" => "*",
        _ => "?",
    }
}

/// A terminal backend that repaints every non-ASCII cell as ASCII.
///
/// The pass runs at the terminal boundary, after the frame geometry is
/// committed: one painted cell becomes exactly one ASCII cell, so the
/// terminal never sees a wider or narrower glyph than the frame planned.
/// A Unicode terminal keeps the painted cells untouched.
pub(crate) struct AsciiBackend<B> {
    inner: B,
    ascii: bool,
}

impl<B> AsciiBackend<B> {
    pub(crate) fn new(inner: B, ascii: bool) -> Self {
        Self { inner, ascii }
    }

    pub(crate) fn inner(&self) -> &B {
        &self.inner
    }
}

impl<B: Backend> Backend for AsciiBackend<B> {
    type Error = B::Error;

    fn draw<'a, I>(&mut self, content: I) -> Result<(), Self::Error>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        if !self.ascii {
            return self.inner.draw(content);
        }
        let cells = content
            .map(|(x, y, cell)| {
                let mut cell = cell.clone();
                if !cell.symbol().is_ascii() {
                    cell.set_symbol(ascii_cell_symbol(cell.symbol()));
                }
                (x, y, cell)
            })
            .collect::<Vec<_>>();
        self.inner
            .draw(cells.iter().map(|(x, y, cell)| (*x, *y, cell)))
    }

    fn hide_cursor(&mut self) -> Result<(), Self::Error> {
        self.inner.hide_cursor()
    }

    fn show_cursor(&mut self) -> Result<(), Self::Error> {
        self.inner.show_cursor()
    }

    fn get_cursor_position(&mut self) -> Result<Position, Self::Error> {
        self.inner.get_cursor_position()
    }

    fn set_cursor_position<P>(&mut self, position: P) -> Result<(), Self::Error>
    where
        P: Into<Position>,
    {
        self.inner.set_cursor_position(position)
    }

    fn clear(&mut self) -> Result<(), Self::Error> {
        self.inner.clear()
    }

    fn clear_region(&mut self, clear_type: ClearType) -> Result<(), Self::Error> {
        self.inner.clear_region(clear_type)
    }

    fn size(&self) -> Result<Size, Self::Error> {
        self.inner().size()
    }

    fn window_size(&mut self) -> Result<WindowSize, Self::Error> {
        self.inner.window_size()
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        self.inner.flush()
    }
}

#[cfg(test)]
#[path = "../tests/headless/terminal_profile_tests.rs"]
mod tests;
