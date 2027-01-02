//! Terminal presentation presets and live-frame gating.
//!
//! Layout presets and paused rendering are host presentation state: they
//! never own process facts. Every value painted under a preset still comes
//! from the shared session projection.

use super::details;

/// The host's bounded presentation presets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum LayoutPreset {
    /// Tabs, heading and footer with the full table width.
    #[default]
    Balanced,
    /// Balanced chrome plus the selected-process detail sidebar when the
    /// viewport has room for it.
    Detail,
    /// Minimal chrome: the heading band is omitted to give rows more space.
    Compact,
}

impl LayoutPreset {
    /// The next preset in the fixed cycle.
    #[must_use]
    pub(super) const fn next(self) -> Self {
        match self {
            Self::Balanced => Self::Detail,
            Self::Detail => Self::Compact,
            Self::Compact => Self::Balanced,
        }
    }

    /// Whether the selected-process sidebar is requested.
    #[must_use]
    pub(super) const fn shows_detail_sidebar(self) -> bool {
        matches!(self, Self::Detail)
    }

    /// Whether the compact chrome budget omits the heading.
    #[must_use]
    pub(super) const fn compact_chrome(self) -> bool {
        matches!(self, Self::Compact)
    }

    /// A localized label from the existing public catalog, never new copy.
    #[must_use]
    pub(super) const fn label_key(self) -> &'static str {
        match self {
            Self::Balanced => "settings.density_comfortable",
            Self::Detail => "common.details",
            Self::Compact => "settings.density_compact",
        }
    }
}

/// Sidebar columns reserved from the total terminal width.
///
/// A narrow or short viewport keeps the whole width for the process table
/// as a whole-group drop; the sidebar never half-fits.
#[must_use]
pub(super) fn detail_columns(width: u16, body_height: u16) -> u16 {
    if width < 80 || body_height < 6 {
        return 0;
    }
    details::sidebar_width(width)
}

/// Accept a scheduled live projection unless rendering is paused.
///
/// While paused the newest value is retained as one pending frame; local
/// user actions still publish immediately so interaction never freezes.
pub(super) fn gate_live<T>(paused: bool, fresh: T, pending: &mut Option<T>) -> Option<T> {
    if paused {
        *pending = Some(fresh);
        None
    } else {
        *pending = None;
        Some(fresh)
    }
}

/// Take the newest frame buffered while paused.
pub(super) fn resume_live<T>(pending: &mut Option<T>) -> Option<T> {
    pending.take()
}

#[cfg(test)]
#[path = "../../tests/headless/terminal_interaction_tests.rs"]
mod tests;
