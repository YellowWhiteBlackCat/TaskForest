//! Typed state machine for detaching one Performance chart into its own window.
//!
//! This module owns the *decision* and lifecycle of a detached chart request,
//! not the window adapter itself. The adapter lives in
//! `crate::gpui_app::detached_chart` and is the only caller allowed to grant
//! a session: it opens a real GPUI window through `App::open_window` and hands
//! the resulting handle to [`DetachedChartWindowState::grant`]. A UI caller can
//! never mark a chart detached without that handle, so the state can never
//! claim a window that does not exist.
//!
//! The capability is build-scoped, not host-scoped: GPUI 0.3.15 exposes
//! multi-window primitives on every supported platform, so the adapter is
//! compiled in and reports [`ChartWindowCapability::Available`].

use std::fmt;

use gpui::WindowId;

/// A frozen Performance chart identity for one detach session.
///
/// The device identity remains the authority for the chart's facts; this key
/// only names which declaration the user asked to detach. It carries no
/// samples, renderer state, or OS window handle.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DetachedChartKey {
    device: String,
    chart: String,
}

impl DetachedChartKey {
    /// Freeze one chart declaration. Empty identities are rejected so an
    /// unavailable request can never be reported as a detached chart.
    pub fn new(
        device: impl Into<String>,
        chart: impl Into<String>,
    ) -> Result<Self, DetachedChartKeyError> {
        let device = device.into();
        let chart = chart.into();
        if device.trim().is_empty() || chart.trim().is_empty() {
            return Err(DetachedChartKeyError::EmptyIdentity);
        }
        Ok(Self { device, chart })
    }

    /// The frozen device identity.
    #[must_use]
    pub fn device(&self) -> &str {
        &self.device
    }

    /// The frozen chart identity within the device.
    #[must_use]
    pub fn chart(&self) -> &str {
        &self.chart
    }
}

/// Why a detached chart request was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetachedChartWindowError {
    /// No real second-window adapter exists in this product build.
    CapabilityUnavailable,
    /// The close did not name the chart that owns the active detach session.
    NotDetached,
    /// The window that closed does not own the active detach session.
    ForeignWindow,
    /// The capability's simultaneous-window budget is already spent.
    WindowLimitReached,
    /// A detach request reached the state machine without a real window; the
    /// adapter must open one and call [`DetachedChartWindowState::grant`].
    AdapterRequired,
}

impl fmt::Display for DetachedChartWindowError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CapabilityUnavailable => {
                formatter.write_str("detached chart windows are unavailable on this host")
            }
            Self::NotDetached => formatter.write_str("that chart is not detached"),
            Self::ForeignWindow => {
                formatter.write_str("that window does not own the detached chart")
            }
            Self::WindowLimitReached => {
                formatter.write_str("the detached chart window limit is already reached")
            }
            Self::AdapterRequired => {
                formatter.write_str("detaching a chart requires the window adapter")
            }
        }
    }
}

impl std::error::Error for DetachedChartWindowError {}

/// Why a [`DetachedChartKey`] could not be constructed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetachedChartKeyError {
    /// One identity was empty or whitespace only.
    EmptyIdentity,
}

impl fmt::Display for DetachedChartKeyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyIdentity => formatter.write_str("chart identity cannot be empty"),
        }
    }
}

impl std::error::Error for DetachedChartKeyError {}

/// How the product may host a chart outside the main Performance viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartWindowDetachMode {
    /// The chart stays in the main Performance page.
    #[default]
    Embedded,
    /// The chart is requested as a separate normal desktop window.
    SeparateWindow,
    /// The chart is requested as a Wayland layer-shell surface.
    ///
    /// This is only a typed request. No layer-shell capability discovery is
    /// performed by this module, and the current product build reports the
    /// mode unavailable rather than pretending the protocol was negotiated.
    LayerShellSurface,
}

impl ChartWindowDetachMode {
    /// Whether this mode requests a surface outside the main window.
    #[must_use]
    pub const fn is_detached(self) -> bool {
        !matches!(self, Self::Embedded)
    }
}

/// Honest, build-scoped capability of the detached-chart-window adapter.
///
/// `Available` is reported only because the adapter in
/// `gpui_app::detached_chart` is compiled in and opens a real second window.
/// `Unavailable` remains for builds that deliberately omit the adapter; every
/// detach attempt then fails closed without changing state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartWindowCapability {
    /// No second-window adapter is wired in this build.
    Unavailable { reason: &'static str },
    /// A real second-window adapter is wired in; at most `max_windows`
    /// detached chart windows may exist at once.
    Available { max_windows: u8 },
}

impl ChartWindowCapability {
    /// The build-scoped capability fact. Never inferred from environment
    /// variables, host snapshots, or a simulated success.
    #[must_use]
    pub const fn current() -> Self {
        Self::Available { max_windows: 1 }
    }

    /// Whether this build can open a detached chart window.
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Available { .. })
    }

    /// The maximum number of simultaneous detached windows.
    #[must_use]
    pub const fn max_windows(self) -> u8 {
        match self {
            Self::Available { max_windows } => max_windows,
            Self::Unavailable { .. } => 0,
        }
    }

    /// A human-readable reason for the unavailable state.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Unavailable { reason } => reason,
            Self::Available { .. } => "detached chart windows are available",
        }
    }
}

/// One typed command submitted by a UI caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetachedChartWindowCommand {
    /// Request a chart to enter a detach mode.
    Detach {
        /// The frozen chart declaration.
        key: DetachedChartKey,
        /// The requested host mode.
        mode: ChartWindowDetachMode,
    },
    /// Close the current detach session and return the chart to the page.
    Reattach {
        /// The chart whose session should close.
        key: DetachedChartKey,
    },
}

/// Pure, window-local authority for detached chart requests.
///
/// `None` means the chart is embedded. `Some` records a *granted* request with
/// the real window that hosts it; only the adapter's
/// [`Self::grant`] can produce that pair, so a caller cannot fabricate a
/// detached state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DetachedChartWindowState {
    detached: Option<DetachedChartSession>,
}

/// One granted detach session: the chart, its host mode, and the real window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetachedChartSession {
    key: DetachedChartKey,
    mode: ChartWindowDetachMode,
    window: WindowId,
}

impl DetachedChartSession {
    /// The chart this session detached.
    #[must_use]
    pub fn key(&self) -> &DetachedChartKey {
        &self.key
    }

    /// The host mode the adapter granted.
    #[must_use]
    pub fn mode(&self) -> ChartWindowDetachMode {
        self.mode
    }

    /// The real window hosting the detached chart.
    #[must_use]
    pub fn window(&self) -> WindowId {
        self.window
    }
}

impl DetachedChartWindowState {
    /// Construct the embedded default.
    #[must_use]
    pub const fn new() -> Self {
        Self { detached: None }
    }

    /// The adapter capability for this build.
    #[must_use]
    pub fn capability(&self) -> ChartWindowCapability {
        ChartWindowCapability::current()
    }

    /// The currently detached chart, if a real adapter granted one.
    #[must_use]
    pub fn detached(&self) -> Option<(&DetachedChartKey, ChartWindowDetachMode)> {
        self.detached
            .as_ref()
            .map(|session| (&session.key, session.mode))
    }

    /// The granted session, including its real window identity.
    #[must_use]
    pub fn session(&self) -> Option<&DetachedChartSession> {
        self.detached.as_ref()
    }

    /// Whether one chart owns an active detach session.
    #[must_use]
    pub const fn is_detached(&self) -> bool {
        self.detached.is_some()
    }

    /// Grant a session after the adapter has opened a real window.
    ///
    /// Only the adapter calls this; it is the single transition that lets the
    /// state leave `None` for a detach mode.
    pub fn grant(
        &mut self,
        key: DetachedChartKey,
        mode: ChartWindowDetachMode,
        window: WindowId,
    ) -> Result<(), DetachedChartWindowError> {
        if !self.capability().is_available() {
            return Err(DetachedChartWindowError::CapabilityUnavailable);
        }
        if mode == ChartWindowDetachMode::Embedded {
            return Err(DetachedChartWindowError::NotDetached);
        }
        if self.detached.is_some() {
            return Err(DetachedChartWindowError::WindowLimitReached);
        }
        self.detached = Some(DetachedChartSession { key, mode, window });
        Ok(())
    }

    /// Release the session owned by `window`, returning the chart to the page.
    ///
    /// A window that does not own the session is a typed refusal, so closing
    /// an unrelated window cannot silently reattach the chart.
    pub fn release_window(
        &mut self,
        window: WindowId,
    ) -> Result<ChartWindowDetachMode, DetachedChartWindowError> {
        let Some(session) = self.detached.as_ref() else {
            return Err(DetachedChartWindowError::NotDetached);
        };
        if session.window != window {
            return Err(DetachedChartWindowError::ForeignWindow);
        }
        self.detached = None;
        Ok(ChartWindowDetachMode::Embedded)
    }

    /// Apply one typed command that does not carry a window.
    ///
    /// A `Detach` command can only be *requested* here; it never mutates state
    /// because only the adapter's [`Self::grant`] may produce a session. A
    /// `Reattach` releases the named chart when it owns the session.
    pub fn apply(
        &mut self,
        command: DetachedChartWindowCommand,
    ) -> Result<ChartWindowDetachMode, DetachedChartWindowError> {
        match command {
            DetachedChartWindowCommand::Detach { key, mode } => {
                if mode == ChartWindowDetachMode::Embedded {
                    return self.reattach(&key);
                }
                if !self.capability().is_available() {
                    return Err(DetachedChartWindowError::CapabilityUnavailable);
                }
                if self.detached.is_some() {
                    return self.reattach(&key);
                }
                // The adapter owns window creation; a bare command cannot grant
                // a session without the real window handle.
                Err(DetachedChartWindowError::AdapterRequired)
            }
            DetachedChartWindowCommand::Reattach { key } => self.reattach(&key),
        }
    }

    fn reattach(
        &mut self,
        key: &DetachedChartKey,
    ) -> Result<ChartWindowDetachMode, DetachedChartWindowError> {
        let Some(session) = self.detached.as_ref() else {
            return Err(DetachedChartWindowError::NotDetached);
        };
        if session.key != *key {
            return Err(DetachedChartWindowError::NotDetached);
        }
        self.detached = None;
        Ok(ChartWindowDetachMode::Embedded)
    }
}

#[cfg(test)]
#[path = "../tests/headless/detached_chart_window_tests.rs"]
mod tests;
