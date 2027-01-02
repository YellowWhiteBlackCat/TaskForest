//! Typed configuration, consent state, validation and persistence for the
//! shared resident monitor (OPS-0912).
//!
//! Nothing here reads a clock or performs I/O: consent decisions and audit
//! timestamps are supplied explicitly by the caller, and persistence is
//! limited to versioned JSON strings.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::budget::{ResidentMonitorBudgetEstimate, estimate_resident_monitor_budget};
use super::{
    DEFAULT_RESIDENT_REFRESH_MS, MAX_RESIDENT_REFRESH_MS, MAX_RESIDENT_WINDOW_HEIGHT,
    MAX_RESIDENT_WINDOW_OPACITY_PERCENT, MAX_RESIDENT_WINDOW_POSITION_ABS,
    MAX_RESIDENT_WINDOW_WIDTH, MIN_RESIDENT_REFRESH_MS, MIN_RESIDENT_WINDOW_HEIGHT,
    MIN_RESIDENT_WINDOW_OPACITY_PERCENT, MIN_RESIDENT_WINDOW_WIDTH,
    RESIDENT_MONITOR_CONFIG_SCHEMA_VERSION,
};

/// Normalize a requested refresh cadence into the supported bounds.
///
/// Zero and values below [`MIN_RESIDENT_REFRESH_MS`] clamp to the minimum;
/// values above [`MAX_RESIDENT_REFRESH_MS`] clamp to the maximum. Core does not
/// read a clock here; callers apply normalization explicitly before validation
/// or tolerant restore.
#[must_use]
pub const fn normalize_resident_refresh_ms(requested_ms: u64) -> u64 {
    if requested_ms < MIN_RESIDENT_REFRESH_MS {
        MIN_RESIDENT_REFRESH_MS
    } else if requested_ms > MAX_RESIDENT_REFRESH_MS {
        MAX_RESIDENT_REFRESH_MS
    } else {
        requested_ms
    }
}

/// Host surfaces that can present the shared resident projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidentMonitorSurface {
    Tray,
    MenuBar,
    Taskbar,
    Desktop,
    Dock,
}

impl ResidentMonitorSurface {
    /// Every surface, in canonical projection order.
    pub const ALL: [Self; 5] = [
        Self::Tray,
        Self::MenuBar,
        Self::Taskbar,
        Self::Desktop,
        Self::Dock,
    ];

    /// Stable machine-readable token used by exports and gates.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Tray => "tray",
            Self::MenuBar => "menu_bar",
            Self::Taskbar => "taskbar",
            Self::Desktop => "desktop",
            Self::Dock => "dock",
        }
    }
}

/// Metrics that can be projected by the shared resident monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidentMetric {
    Cpu,
    Memory,
    Gpu,
    Npu,
    Disk,
    Network,
    Battery,
    Temperature,
}

impl ResidentMetric {
    /// Every metric, in canonical projection order.
    pub const ALL: [Self; 8] = [
        Self::Cpu,
        Self::Memory,
        Self::Gpu,
        Self::Npu,
        Self::Disk,
        Self::Network,
        Self::Battery,
        Self::Temperature,
    ];

    /// Stable machine-readable token used by exports and gates.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Gpu => "gpu",
            Self::Npu => "npu",
            Self::Disk => "disk",
            Self::Network => "network",
            Self::Battery => "battery",
            Self::Temperature => "temperature",
        }
    }

    /// Canonical short label used in compact projection text and tooltips.
    ///
    /// These labels are technical metric names, not localized prose; frontends
    /// may replace them through the i18n owner when rendering.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
            Self::Gpu => "GPU",
            Self::Npu => "NPU",
            Self::Disk => "Disk",
            Self::Network => "Network",
            Self::Battery => "Battery",
            Self::Temperature => "Temperature",
        }
    }

    /// Unit family used by this metric's projected reading.
    #[must_use]
    pub const fn unit(self) -> ResidentMetricUnit {
        match self {
            Self::Network => ResidentMetricUnit::BytesPerSecond,
            Self::Temperature => ResidentMetricUnit::Celsius,
            Self::Cpu | Self::Memory | Self::Gpu | Self::Npu | Self::Disk | Self::Battery => {
                ResidentMetricUnit::Percent
            }
        }
    }
}

/// Unit family of one projected resident metric reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidentMetricUnit {
    Percent,
    BytesPerSecond,
    Celsius,
}

impl ResidentMetricUnit {
    /// Canonical symbol appended to formatted values.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Percent => "%",
            Self::BytesPerSecond => "B/s",
            Self::Celsius => "°C",
        }
    }
}

/// How the resident surface renders the selected metric rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidentMonitorDisplayStyle {
    #[default]
    NumberOnly,
    MiniChart,
    TwoLineChart,
}

impl ResidentMonitorDisplayStyle {
    /// Whether this style requests bounded chart series points.
    #[must_use]
    pub const fn is_chart(self) -> bool {
        !matches!(self, Self::NumberOnly)
    }

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::NumberOnly => "number_only",
            Self::MiniChart => "mini_chart",
            Self::TwoLineChart => "two_line_chart",
        }
    }
}

/// Platform axis used for the pure metric availability matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidentHostPlatform {
    #[default]
    Linux,
    Windows,
    MacOs,
}

impl ResidentHostPlatform {
    /// Every platform axis value, in canonical order.
    pub const ALL: [Self; 3] = [Self::Linux, Self::Windows, Self::MacOs];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::MacOs => "macos",
        }
    }
}

/// First-run consent state for resident monitoring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ResidentMonitorConsentState {
    /// First-run question has not been answered yet; enabling is refused.
    #[default]
    NotRequested,
    /// Explicit consent granted at a caller-supplied timestamp.
    Granted { decided_at_ms: u64 },
    /// Consent declined at a caller-supplied timestamp; monitoring stays off.
    Declined { decided_at_ms: u64 },
}

impl ResidentMonitorConsentState {
    /// Whether the user explicitly granted consent.
    #[must_use]
    pub const fn is_granted(self) -> bool {
        matches!(self, Self::Granted { .. })
    }

    /// Whether the user explicitly declined consent.
    #[must_use]
    pub const fn is_declined(self) -> bool {
        matches!(self, Self::Declined { .. })
    }

    /// Caller-supplied decision timestamp, if a decision was recorded.
    pub const fn decided_at_ms(self) -> Option<u64> {
        match self {
            Self::NotRequested => None,
            Self::Granted { decided_at_ms } | Self::Declined { decided_at_ms } => {
                Some(decided_at_ms)
            }
        }
    }

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::NotRequested => "not_requested",
            Self::Granted { .. } => "granted",
            Self::Declined { .. } => "declined",
        }
    }
}

/// Auditable configuration transition emitted by consent/enable/disable calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ResidentMonitorConfigEvent {
    ConsentGranted { decided_at_ms: u64 },
    ConsentDeclined { decided_at_ms: u64 },
    Enabled { at_ms: u64 },
    Disabled { at_ms: u64 },
}

impl ResidentMonitorConfigEvent {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::ConsentGranted { .. } => "consent_granted",
            Self::ConsentDeclined { .. } => "consent_declined",
            Self::Enabled { .. } => "enabled",
            Self::Disabled { .. } => "disabled",
        }
    }
}

/// Position of the optional pinned/floating desktop overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentWindowPosition {
    pub x: i32,
    pub y: i32,
}

/// Optional pinned/floating desktop overlay configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentWindowConfig {
    pub width: u32,
    pub height: u32,
    pub opacity_percent: u8,
    pub position: Option<ResidentWindowPosition>,
    pub always_on_top: bool,
}

impl Default for ResidentWindowConfig {
    fn default() -> Self {
        Self {
            width: 240,
            height: 72,
            opacity_percent: 90,
            position: None,
            always_on_top: true,
        }
    }
}

/// Typed validation/persistence failure for resident-monitor configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum ResidentMonitorConfigError {
    EmptyMetrics,
    DuplicateMetric {
        metric: ResidentMetric,
    },
    EmptySurfaces,
    DuplicateSurface {
        surface: ResidentMonitorSurface,
    },
    RefreshIntervalOutOfRange {
        value_ms: u64,
        minimum_ms: u64,
        maximum_ms: u64,
    },
    ConsentRequired,
    ConsentDeclined,
    WindowWidthOutOfRange {
        value: u32,
        minimum: u32,
        maximum: u32,
    },
    WindowHeightOutOfRange {
        value: u32,
        minimum: u32,
        maximum: u32,
    },
    WindowOpacityOutOfRange {
        value_percent: u8,
        minimum_percent: u8,
        maximum_percent: u8,
    },
    WindowPositionOutOfRange {
        x: i32,
        y: i32,
        maximum_abs: i32,
    },
    WindowRequiresDesktopSurface,
    BudgetExceeded {
        estimated_cost_units_per_hour: u64,
        limit_units_per_hour: u64,
    },
    UnsupportedSchemaVersion {
        found: u32,
        supported: u32,
    },
    MalformedDocument,
}

impl fmt::Display for ResidentMonitorConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyMetrics => formatter.write_str("at least one metric must be selected"),
            Self::DuplicateMetric { metric } => {
                write!(
                    formatter,
                    "duplicate resident metric: {}",
                    metric.stable_code()
                )
            }
            Self::EmptySurfaces => {
                formatter.write_str("at least one host surface must be selected")
            }
            Self::DuplicateSurface { surface } => write!(
                formatter,
                "duplicate resident surface: {}",
                surface.stable_code()
            ),
            Self::RefreshIntervalOutOfRange {
                value_ms,
                minimum_ms,
                maximum_ms,
            } => write!(
                formatter,
                "refresh interval {value_ms} ms is outside {minimum_ms}..={maximum_ms} ms"
            ),
            Self::ConsentRequired => formatter.write_str("resident monitor consent is required"),
            Self::ConsentDeclined => formatter.write_str("resident monitor consent was declined"),
            Self::WindowWidthOutOfRange {
                value,
                minimum,
                maximum,
            } => write!(
                formatter,
                "floating window width {value} is outside {minimum}..={maximum}"
            ),
            Self::WindowHeightOutOfRange {
                value,
                minimum,
                maximum,
            } => write!(
                formatter,
                "floating window height {value} is outside {minimum}..={maximum}"
            ),
            Self::WindowOpacityOutOfRange {
                value_percent,
                minimum_percent,
                maximum_percent,
            } => write!(
                formatter,
                "floating window opacity {value_percent}% is outside \
                 {minimum_percent}..={maximum_percent}%"
            ),
            Self::WindowPositionOutOfRange { x, y, maximum_abs } => write!(
                formatter,
                "floating window position ({x}, {y}) exceeds +/-{maximum_abs}"
            ),
            Self::WindowRequiresDesktopSurface => {
                formatter.write_str("floating window configuration requires the desktop surface")
            }
            Self::BudgetExceeded {
                estimated_cost_units_per_hour,
                limit_units_per_hour,
            } => write!(
                formatter,
                "estimated cost {estimated_cost_units_per_hour} exceeds limit \
                 {limit_units_per_hour}"
            ),
            Self::UnsupportedSchemaVersion { found, supported } => {
                write!(
                    formatter,
                    "unsupported schema version {found}; expected {supported}"
                )
            }
            Self::MalformedDocument => formatter.write_str("malformed resident monitor document"),
        }
    }
}

impl std::error::Error for ResidentMonitorConfigError {}

/// Serializable resident-monitor preferences with default-off semantics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResidentMonitorConfig {
    pub enabled: bool,
    pub consent: ResidentMonitorConsentState,
    pub surfaces: Vec<ResidentMonitorSurface>,
    pub metrics: Vec<ResidentMetric>,
    pub refresh_ms: u64,
    pub style: ResidentMonitorDisplayStyle,
    pub window: Option<ResidentWindowConfig>,
}

impl Default for ResidentMonitorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            consent: ResidentMonitorConsentState::NotRequested,
            surfaces: vec![ResidentMonitorSurface::Tray],
            metrics: vec![ResidentMetric::Cpu, ResidentMetric::Memory],
            refresh_ms: DEFAULT_RESIDENT_REFRESH_MS,
            style: ResidentMonitorDisplayStyle::NumberOnly,
            window: None,
        }
    }
}

impl ResidentMonitorConfig {
    /// Return this configuration with its cadence clamped into the bounds.
    #[must_use]
    pub fn with_normalized_cadence(mut self) -> Self {
        self.refresh_ms = normalize_resident_refresh_ms(self.refresh_ms);
        self
    }

    /// Clamp the stored cadence into the supported bounds in place.
    pub fn normalize_cadence(&mut self) {
        self.refresh_ms = normalize_resident_refresh_ms(self.refresh_ms);
    }

    /// Pure validation of the complete configuration.
    pub fn validate(&self) -> Result<(), ResidentMonitorConfigError> {
        if self.metrics.is_empty() {
            return Err(ResidentMonitorConfigError::EmptyMetrics);
        }
        let mut metrics = BTreeSet::new();
        for metric in &self.metrics {
            if !metrics.insert(*metric) {
                return Err(ResidentMonitorConfigError::DuplicateMetric { metric: *metric });
            }
        }
        if self.surfaces.is_empty() {
            return Err(ResidentMonitorConfigError::EmptySurfaces);
        }
        let mut surfaces = BTreeSet::new();
        for surface in &self.surfaces {
            if !surfaces.insert(*surface) {
                return Err(ResidentMonitorConfigError::DuplicateSurface { surface: *surface });
            }
        }
        if !(MIN_RESIDENT_REFRESH_MS..=MAX_RESIDENT_REFRESH_MS).contains(&self.refresh_ms) {
            return Err(ResidentMonitorConfigError::RefreshIntervalOutOfRange {
                value_ms: self.refresh_ms,
                minimum_ms: MIN_RESIDENT_REFRESH_MS,
                maximum_ms: MAX_RESIDENT_REFRESH_MS,
            });
        }
        if let Some(window) = &self.window {
            if !(MIN_RESIDENT_WINDOW_WIDTH..=MAX_RESIDENT_WINDOW_WIDTH).contains(&window.width) {
                return Err(ResidentMonitorConfigError::WindowWidthOutOfRange {
                    value: window.width,
                    minimum: MIN_RESIDENT_WINDOW_WIDTH,
                    maximum: MAX_RESIDENT_WINDOW_WIDTH,
                });
            }
            if !(MIN_RESIDENT_WINDOW_HEIGHT..=MAX_RESIDENT_WINDOW_HEIGHT).contains(&window.height) {
                return Err(ResidentMonitorConfigError::WindowHeightOutOfRange {
                    value: window.height,
                    minimum: MIN_RESIDENT_WINDOW_HEIGHT,
                    maximum: MAX_RESIDENT_WINDOW_HEIGHT,
                });
            }
            if !(MIN_RESIDENT_WINDOW_OPACITY_PERCENT..=MAX_RESIDENT_WINDOW_OPACITY_PERCENT)
                .contains(&window.opacity_percent)
            {
                return Err(ResidentMonitorConfigError::WindowOpacityOutOfRange {
                    value_percent: window.opacity_percent,
                    minimum_percent: MIN_RESIDENT_WINDOW_OPACITY_PERCENT,
                    maximum_percent: MAX_RESIDENT_WINDOW_OPACITY_PERCENT,
                });
            }
            if let Some(position) = window.position
                && (position.x.unsigned_abs() > MAX_RESIDENT_WINDOW_POSITION_ABS.unsigned_abs()
                    || position.y.unsigned_abs() > MAX_RESIDENT_WINDOW_POSITION_ABS.unsigned_abs())
            {
                return Err(ResidentMonitorConfigError::WindowPositionOutOfRange {
                    x: position.x,
                    y: position.y,
                    maximum_abs: MAX_RESIDENT_WINDOW_POSITION_ABS,
                });
            }
            if !self.surfaces.contains(&ResidentMonitorSurface::Desktop) {
                return Err(ResidentMonitorConfigError::WindowRequiresDesktopSurface);
            }
        }
        if self.enabled {
            match self.consent {
                ResidentMonitorConsentState::Granted { .. } => {}
                ResidentMonitorConsentState::NotRequested => {
                    return Err(ResidentMonitorConfigError::ConsentRequired);
                }
                ResidentMonitorConsentState::Declined { .. } => {
                    return Err(ResidentMonitorConfigError::ConsentDeclined);
                }
            }
        }
        let budget = self.budget_estimate();
        if !budget.within_limits() {
            return Err(ResidentMonitorConfigError::BudgetExceeded {
                estimated_cost_units_per_hour: budget.estimated_cost_units_per_hour,
                limit_units_per_hour: budget.cost_limit_units_per_hour,
            });
        }
        Ok(())
    }

    /// Best-effort deterministic cost estimate for this configuration.
    #[must_use]
    pub fn budget_estimate(&self) -> ResidentMonitorBudgetEstimate {
        estimate_resident_monitor_budget(
            self.enabled,
            self.refresh_ms,
            self.metrics.len(),
            self.surfaces.len(),
            self.style.is_chart(),
        )
    }

    /// Record explicit first-run consent. Enabling remains a separate step.
    pub fn grant_consent(&mut self, decided_at_ms: u64) -> ResidentMonitorConfigEvent {
        self.consent = ResidentMonitorConsentState::Granted { decided_at_ms };
        ResidentMonitorConfigEvent::ConsentGranted { decided_at_ms }
    }

    /// Decline consent and keep monitoring disabled.
    pub fn decline_consent(&mut self, decided_at_ms: u64) -> ResidentMonitorConfigEvent {
        self.consent = ResidentMonitorConsentState::Declined { decided_at_ms };
        self.enabled = false;
        ResidentMonitorConfigEvent::ConsentDeclined { decided_at_ms }
    }

    /// Enable monitoring only when consent is granted and validation passes.
    pub fn enable(
        &mut self,
        at_ms: u64,
    ) -> Result<ResidentMonitorConfigEvent, ResidentMonitorConfigError> {
        match self.consent {
            ResidentMonitorConsentState::Granted { .. } => {}
            ResidentMonitorConsentState::NotRequested => {
                return Err(ResidentMonitorConfigError::ConsentRequired);
            }
            ResidentMonitorConsentState::Declined { .. } => {
                return Err(ResidentMonitorConfigError::ConsentDeclined);
            }
        }
        let previous = self.enabled;
        self.enabled = true;
        if let Err(error) = self.validate() {
            self.enabled = previous;
            return Err(error);
        }
        Ok(ResidentMonitorConfigEvent::Enabled { at_ms })
    }

    /// Disable monitoring and stop projection immediately.
    pub fn disable(&mut self, at_ms: u64) -> ResidentMonitorConfigEvent {
        self.enabled = false;
        ResidentMonitorConfigEvent::Disabled { at_ms }
    }

    /// Validate and serialize this configuration into a versioned document.
    pub fn to_persisted_json(&self) -> Result<String, ResidentMonitorConfigError> {
        self.validate()?;
        let document = PersistedResidentMonitorConfig::new(self.clone());
        serde_json::to_string_pretty(&document)
            .map_err(|_| ResidentMonitorConfigError::MalformedDocument)
    }

    /// Parse, version-check, validate and restore a persisted configuration.
    pub fn from_persisted_json(json: &str) -> Result<Self, ResidentMonitorConfigError> {
        let document: PersistedResidentMonitorConfig = serde_json::from_str(json)
            .map_err(|_| ResidentMonitorConfigError::MalformedDocument)?;
        document.restore()
    }
}

/// Persistence-friendly versioned configuration document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersistedResidentMonitorConfig {
    pub schema_version: u32,
    pub config: ResidentMonitorConfig,
}

impl PersistedResidentMonitorConfig {
    /// Wrap a configuration with the current schema version.
    #[must_use]
    pub const fn new(config: ResidentMonitorConfig) -> Self {
        Self {
            schema_version: RESIDENT_MONITOR_CONFIG_SCHEMA_VERSION,
            config,
        }
    }

    /// Restore a configuration after checking schema version and validation.
    pub fn restore(self) -> Result<ResidentMonitorConfig, ResidentMonitorConfigError> {
        if self.schema_version != RESIDENT_MONITOR_CONFIG_SCHEMA_VERSION {
            return Err(ResidentMonitorConfigError::UnsupportedSchemaVersion {
                found: self.schema_version,
                supported: RESIDENT_MONITOR_CONFIG_SCHEMA_VERSION,
            });
        }
        self.config.validate()?;
        Ok(self.config)
    }
}
