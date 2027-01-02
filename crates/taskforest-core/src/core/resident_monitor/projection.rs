//! Pure resident-monitor projection: typed observations in, bounded rows and
//! surface projections out (OPS-0912).
//!
//! The builder consumes caller-supplied observations and explicit timestamps.
//! Missing, denied, unsupported or externally blocked values stay typed and
//! never become zero. Tooltip text is assembled exclusively from canonical
//! metric labels, formatted numeric values and typed state/reason tokens, so
//! host-specific paths, usernames, network addresses and process arguments can
//! never enter it.

use serde::{Deserialize, Serialize};

use super::budget::ResidentMonitorBudgetEstimate;
use super::config::{
    ResidentHostPlatform, ResidentMetric, ResidentMetricUnit, ResidentMonitorConfig,
    ResidentMonitorConfigError, ResidentMonitorDisplayStyle, ResidentMonitorSurface,
};
use super::{MAX_RESIDENT_COMPACT_CHARS, MAX_RESIDENT_SERIES_POINTS, MAX_RESIDENT_TOOLTIP_CHARS};
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::percent::precise_percent_text;

/// Typed numeric reading for one metric. The variant must match the metric's
/// unit family; mismatches are projected as typed missing observations.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ResidentMetricReading {
    Percent(f32),
    BytesPerSecond(u64),
    Celsius(f32),
}

impl ResidentMetricReading {
    /// Unit family of this reading.
    #[must_use]
    pub const fn unit(self) -> ResidentMetricUnit {
        match self {
            Self::Percent(_) => ResidentMetricUnit::Percent,
            Self::BytesPerSecond(_) => ResidentMetricUnit::BytesPerSecond,
            Self::Celsius(_) => ResidentMetricUnit::Celsius,
        }
    }
}

/// Typed reason accompanying a non-observed resident row or surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidentUnavailableReason {
    NoObservation,
    InvalidReading,
    PlatformUnsupported,
    PermissionRequired,
    ExternalProviderBlocked,
    HostSurfaceUnsupported,
}

impl ResidentUnavailableReason {
    /// Stable machine-readable token used in projected tooltips.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::NoObservation => "no_observation",
            Self::InvalidReading => "invalid_reading",
            Self::PlatformUnsupported => "platform_unsupported",
            Self::PermissionRequired => "permission_required",
            Self::ExternalProviderBlocked => "external_provider_blocked",
            Self::HostSurfaceUnsupported => "host_surface_unsupported",
        }
    }
}

/// One bounded chart series point retained for a metric row.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResidentSeriesPoint {
    pub observed_at_ms: u64,
    pub reading: ResidentMetricReading,
}

/// Per-metric observation supplied by an adapter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResidentMetricObservation {
    pub state: DiagnosticEvidenceState,
    #[serde(default)]
    pub reading: Option<ResidentMetricReading>,
    #[serde(default)]
    pub reason: Option<ResidentUnavailableReason>,
    #[serde(default)]
    pub series: Vec<ResidentSeriesPoint>,
}

impl Default for ResidentMetricObservation {
    fn default() -> Self {
        Self {
            state: DiagnosticEvidenceState::MissingObservation,
            reading: None,
            reason: None,
            series: Vec::new(),
        }
    }
}

impl ResidentMetricObservation {
    /// Construct an observed metric reading.
    #[must_use]
    pub fn observed(reading: ResidentMetricReading) -> Self {
        Self {
            state: DiagnosticEvidenceState::Observed,
            reading: Some(reading),
            reason: None,
            series: Vec::new(),
        }
    }

    /// Construct a typed unavailable observation without fabricating a value.
    #[must_use]
    pub fn unavailable(
        state: DiagnosticEvidenceState,
        reason: Option<ResidentUnavailableReason>,
    ) -> Self {
        Self {
            state,
            reading: None,
            reason,
            series: Vec::new(),
        }
    }

    /// Attach caller-supplied series points for chart styles.
    #[must_use]
    pub fn with_series(mut self, series: Vec<ResidentSeriesPoint>) -> Self {
        self.series = series;
        self
    }

    /// Attach a typed unavailable reason.
    #[must_use]
    pub fn with_reason(mut self, reason: ResidentUnavailableReason) -> Self {
        self.reason = Some(reason);
        self
    }
}

/// Explicit host environment used to decide surface availability.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentHostEnvironment {
    pub platform: ResidentHostPlatform,
    pub wayland: bool,
    pub tray_available: bool,
    pub menu_bar_available: bool,
    pub taskbar_available: bool,
    pub desktop_available: bool,
    pub dock_available: bool,
}

impl ResidentHostEnvironment {
    /// Build the conventional surface set for a platform with all flags
    /// explicitly listed for that platform; Linux defaults are X11-style and
    /// not Wayland.
    #[must_use]
    pub const fn for_platform(platform: ResidentHostPlatform) -> Self {
        match platform {
            ResidentHostPlatform::Linux => Self {
                platform,
                wayland: false,
                tray_available: true,
                menu_bar_available: false,
                taskbar_available: false,
                desktop_available: true,
                dock_available: false,
            },
            ResidentHostPlatform::Windows => Self {
                platform,
                wayland: false,
                tray_available: true,
                menu_bar_available: false,
                taskbar_available: true,
                desktop_available: false,
                dock_available: false,
            },
            ResidentHostPlatform::MacOs => Self {
                platform,
                wayland: false,
                tray_available: false,
                menu_bar_available: true,
                taskbar_available: false,
                desktop_available: false,
                dock_available: true,
            },
        }
    }

    /// Typed availability of one host surface in this environment.
    ///
    /// Linux Wayland sessions report the tray as typed `Unsupported` even when
    /// an adapter flag claims a tray, matching the host-dependent contract.
    #[must_use]
    pub const fn surface_state(&self, surface: ResidentMonitorSurface) -> DiagnosticEvidenceState {
        let available = match surface {
            ResidentMonitorSurface::Tray => {
                self.tray_available
                    && !(matches!(self.platform, ResidentHostPlatform::Linux) && self.wayland)
            }
            ResidentMonitorSurface::MenuBar => self.menu_bar_available,
            ResidentMonitorSurface::Taskbar => self.taskbar_available,
            ResidentMonitorSurface::Desktop => self.desktop_available,
            ResidentMonitorSurface::Dock => self.dock_available,
        };
        if available {
            DiagnosticEvidenceState::Observed
        } else {
            DiagnosticEvidenceState::Unsupported
        }
    }
}

/// Typed snapshot input consumed by the projection builder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResidentSnapshotInput {
    pub captured_at_ms: u64,
    #[serde(default)]
    pub environment: ResidentHostEnvironment,
    #[serde(default)]
    pub cpu: ResidentMetricObservation,
    #[serde(default)]
    pub memory: ResidentMetricObservation,
    #[serde(default)]
    pub gpu: ResidentMetricObservation,
    #[serde(default)]
    pub npu: ResidentMetricObservation,
    #[serde(default)]
    pub disk: ResidentMetricObservation,
    #[serde(default)]
    pub network: ResidentMetricObservation,
    #[serde(default)]
    pub battery: ResidentMetricObservation,
    #[serde(default)]
    pub temperature: ResidentMetricObservation,
}

impl ResidentSnapshotInput {
    /// Read the observation slot for one metric.
    #[must_use]
    pub const fn metric(&self, metric: ResidentMetric) -> &ResidentMetricObservation {
        match metric {
            ResidentMetric::Cpu => &self.cpu,
            ResidentMetric::Memory => &self.memory,
            ResidentMetric::Gpu => &self.gpu,
            ResidentMetric::Npu => &self.npu,
            ResidentMetric::Disk => &self.disk,
            ResidentMetric::Network => &self.network,
            ResidentMetric::Battery => &self.battery,
            ResidentMetric::Temperature => &self.temperature,
        }
    }

    /// Replace the observation slot for one metric.
    pub fn set_metric(&mut self, metric: ResidentMetric, observation: ResidentMetricObservation) {
        match metric {
            ResidentMetric::Cpu => self.cpu = observation,
            ResidentMetric::Memory => self.memory = observation,
            ResidentMetric::Gpu => self.gpu = observation,
            ResidentMetric::Npu => self.npu = observation,
            ResidentMetric::Disk => self.disk = observation,
            ResidentMetric::Network => self.network = observation,
            ResidentMetric::Battery => self.battery = observation,
            ResidentMetric::Temperature => self.temperature = observation,
        }
    }
}

/// One projected metric row with bounded text and optional chart series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResidentMetricRow {
    pub metric: ResidentMetric,
    pub label: String,
    pub availability: DiagnosticEvidenceState,
    pub reason: Option<ResidentUnavailableReason>,
    pub reading: Option<ResidentMetricReading>,
    pub unit: ResidentMetricUnit,
    pub value_text: Option<String>,
    pub compact_text: String,
    pub tooltip_text: String,
    pub series: Vec<ResidentSeriesPoint>,
}

/// Projection of one selected host surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResidentSurfaceProjection {
    pub surface: ResidentMonitorSurface,
    pub availability: DiagnosticEvidenceState,
    pub reason: Option<ResidentUnavailableReason>,
    pub compact_text: String,
    pub tooltip_text: String,
}

/// Complete bounded projection for one resident-monitor configuration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResidentMonitorProjection {
    pub enabled: bool,
    pub captured_at_ms: u64,
    pub style: ResidentMonitorDisplayStyle,
    pub surfaces: Vec<ResidentSurfaceProjection>,
    pub rows: Vec<ResidentMetricRow>,
    pub display_lines: Vec<String>,
    pub compact_text: String,
    pub tooltip_text: String,
    pub budget: ResidentMonitorBudgetEstimate,
}

/// Pure per-platform metric availability contract.
///
/// `Observed` means the platform can supply the metric when the adapter
/// observes it; runtime gaps still stay typed in the snapshot. Windows
/// temperature depends on the optional-sensor ADR boundary and macOS net for
/// NPU/temperature reads depends on powermetrics-style permission.
#[must_use]
pub const fn resident_metric_platform_availability(
    platform: ResidentHostPlatform,
    metric: ResidentMetric,
) -> DiagnosticEvidenceState {
    match (platform, metric) {
        (ResidentHostPlatform::Windows, ResidentMetric::Temperature) => {
            DiagnosticEvidenceState::ExternalBlocked
        }
        (ResidentHostPlatform::MacOs, ResidentMetric::Npu | ResidentMetric::Temperature) => {
            DiagnosticEvidenceState::PermissionDenied
        }
        _ => DiagnosticEvidenceState::Observed,
    }
}

fn default_reason_for_state(state: DiagnosticEvidenceState) -> Option<ResidentUnavailableReason> {
    match state {
        DiagnosticEvidenceState::Observed => None,
        DiagnosticEvidenceState::MissingObservation => {
            Some(ResidentUnavailableReason::NoObservation)
        }
        DiagnosticEvidenceState::PermissionDenied => {
            Some(ResidentUnavailableReason::PermissionRequired)
        }
        DiagnosticEvidenceState::Unsupported => {
            Some(ResidentUnavailableReason::PlatformUnsupported)
        }
        DiagnosticEvidenceState::ExternalBlocked => {
            Some(ResidentUnavailableReason::ExternalProviderBlocked)
        }
    }
}

fn metric_accepts_reading(metric: ResidentMetric, reading: ResidentMetricReading) -> bool {
    if metric.unit() != reading.unit() {
        return false;
    }
    match reading {
        ResidentMetricReading::Percent(value) => {
            value.is_finite() && (0.0..=100.0).contains(&value)
        }
        ResidentMetricReading::BytesPerSecond(_) => true,
        ResidentMetricReading::Celsius(value) => {
            value.is_finite() && (-273.15..=1_000.0).contains(&value)
        }
    }
}

fn format_reading(reading: ResidentMetricReading) -> String {
    match reading {
        ResidentMetricReading::Percent(value) => precise_percent_text(f64::from(value)),
        ResidentMetricReading::BytesPerSecond(bytes) => format_bytes_per_second(bytes),
        ResidentMetricReading::Celsius(value) => format!("{value:.1}°C"),
    }
}

fn format_bytes_per_second(bytes: u64) -> String {
    if bytes < 1_024 {
        format!("{bytes} B/s")
    } else if bytes < 1_048_576 {
        format!("{:.1} KiB/s", bytes as f64 / 1_024.0)
    } else if bytes < 1_073_741_824 {
        format!("{:.1} MiB/s", bytes as f64 / 1_048_576.0)
    } else {
        format!("{:.1} GiB/s", bytes as f64 / 1_073_741_824.0)
    }
}

fn truncate_chars(text: &str, maximum: usize) -> String {
    text.chars().take(maximum).collect()
}

fn bounded_tooltip(rows: &[ResidentMetricRow]) -> String {
    let mut output = String::new();
    let mut used = 0_usize;
    for row in rows {
        let line = row.tooltip_text.as_str();
        let line_chars = line.chars().count();
        let separator = usize::from(!output.is_empty());
        if used.saturating_add(separator).saturating_add(line_chars) > MAX_RESIDENT_TOOLTIP_CHARS {
            break;
        }
        if separator == 1 {
            output.push('\n');
        }
        output.push_str(line);
        used += separator + line_chars;
    }
    output
}

fn resolve_observation(
    metric: ResidentMetric,
    observation: &ResidentMetricObservation,
    environment: &ResidentHostEnvironment,
) -> (
    DiagnosticEvidenceState,
    Option<ResidentUnavailableReason>,
    Option<ResidentMetricReading>,
) {
    let platform_state = resident_metric_platform_availability(environment.platform, metric);
    if !platform_state.is_observed() {
        return (
            platform_state,
            default_reason_for_state(platform_state),
            None,
        );
    }
    if observation.state.is_observed() {
        return match observation.reading {
            Some(reading) if metric_accepts_reading(metric, reading) => {
                (DiagnosticEvidenceState::Observed, None, Some(reading))
            }
            Some(_) => (
                DiagnosticEvidenceState::MissingObservation,
                Some(ResidentUnavailableReason::InvalidReading),
                None,
            ),
            None => (
                DiagnosticEvidenceState::MissingObservation,
                Some(ResidentUnavailableReason::NoObservation),
                None,
            ),
        };
    }
    let reason = Some(
        observation
            .reason
            .or_else(|| default_reason_for_state(observation.state))
            .unwrap_or(ResidentUnavailableReason::NoObservation),
    );
    (observation.state, reason, None)
}

fn bounded_series(
    metric: ResidentMetric,
    observation: &ResidentMetricObservation,
    style: ResidentMonitorDisplayStyle,
    availability: DiagnosticEvidenceState,
) -> Vec<ResidentSeriesPoint> {
    if !style.is_chart() || !availability.is_observed() {
        return Vec::new();
    }
    let mut points: Vec<ResidentSeriesPoint> = observation
        .series
        .iter()
        .copied()
        .filter(|point| metric_accepts_reading(metric, point.reading))
        .collect();
    points.sort_by_key(|point| point.observed_at_ms);
    if points.len() > MAX_RESIDENT_SERIES_POINTS {
        let discard = points.len() - MAX_RESIDENT_SERIES_POINTS;
        points.drain(..discard);
    }
    points
}

fn project_metric_row(
    metric: ResidentMetric,
    observation: &ResidentMetricObservation,
    environment: &ResidentHostEnvironment,
    style: ResidentMonitorDisplayStyle,
) -> ResidentMetricRow {
    let (availability, reason, reading) = resolve_observation(metric, observation, environment);
    let unit = metric.unit();
    let label = metric.label().to_owned();
    let value_text = reading.map(format_reading);
    let compact_text = match &value_text {
        Some(value) => format!("{label} {value}"),
        None => format!("{label} --"),
    };
    let tooltip_text = match (&value_text, reason) {
        (Some(value), _) => format!("{label}: {value}"),
        (None, Some(reason)) => format!(
            "{label}: {} [{}]",
            availability.stable_code(),
            reason.stable_code()
        ),
        (None, None) => format!("{label}: {}", availability.stable_code()),
    };
    let series = bounded_series(metric, observation, style, availability);
    ResidentMetricRow {
        metric,
        label,
        availability,
        reason,
        reading,
        unit,
        value_text,
        compact_text,
        tooltip_text: truncate_chars(&tooltip_text, MAX_RESIDENT_TOOLTIP_CHARS),
        series,
    }
}

fn render_display_lines(
    style: ResidentMonitorDisplayStyle,
    rows: &[ResidentMetricRow],
) -> Vec<String> {
    if rows.is_empty() {
        return Vec::new();
    }
    match style {
        ResidentMonitorDisplayStyle::NumberOnly | ResidentMonitorDisplayStyle::MiniChart => {
            let line = rows
                .iter()
                .map(|row| row.compact_text.as_str())
                .collect::<Vec<_>>()
                .join(" | ");
            vec![truncate_chars(&line, MAX_RESIDENT_COMPACT_CHARS)]
        }
        ResidentMonitorDisplayStyle::TwoLineChart => {
            let labels = rows
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>()
                .join(" | ");
            let values = rows
                .iter()
                .map(|row| row.value_text.as_deref().unwrap_or("--"))
                .collect::<Vec<_>>()
                .join(" | ");
            vec![
                truncate_chars(&labels, MAX_RESIDENT_COMPACT_CHARS),
                truncate_chars(&values, MAX_RESIDENT_COMPACT_CHARS),
            ]
        }
    }
}

fn project_surface(
    surface: ResidentMonitorSurface,
    environment: &ResidentHostEnvironment,
    compact_text: &str,
    tooltip_text: &str,
) -> ResidentSurfaceProjection {
    let availability = environment.surface_state(surface);
    if availability.is_observed() {
        ResidentSurfaceProjection {
            surface,
            availability,
            reason: None,
            compact_text: compact_text.to_owned(),
            tooltip_text: tooltip_text.to_owned(),
        }
    } else {
        ResidentSurfaceProjection {
            surface,
            availability: DiagnosticEvidenceState::Unsupported,
            reason: Some(ResidentUnavailableReason::HostSurfaceUnsupported),
            compact_text: String::new(),
            tooltip_text: String::new(),
        }
    }
}

/// Build the bounded, deterministic resident-monitor projection.
///
/// Disabled configurations return an empty projection (no rows, surfaces,
/// text or fabricated values), even when observations are supplied. Invalid
/// configurations are rejected; an enabled configuration with an unavailable
/// host surface keeps its typed `Unsupported` surface entry and empty surface
/// text.
pub fn build_resident_projection(
    config: &ResidentMonitorConfig,
    input: &ResidentSnapshotInput,
) -> Result<ResidentMonitorProjection, ResidentMonitorConfigError> {
    config.validate()?;
    let budget = config.budget_estimate();
    if !config.enabled {
        return Ok(ResidentMonitorProjection {
            enabled: false,
            captured_at_ms: input.captured_at_ms,
            style: config.style,
            surfaces: Vec::new(),
            rows: Vec::new(),
            display_lines: Vec::new(),
            compact_text: String::new(),
            tooltip_text: String::new(),
            budget,
        });
    }
    let rows = ResidentMetric::ALL
        .iter()
        .copied()
        .filter(|metric| config.metrics.contains(metric))
        .map(|metric| {
            project_metric_row(
                metric,
                input.metric(metric),
                &input.environment,
                config.style,
            )
        })
        .collect::<Vec<_>>();
    let display_lines = render_display_lines(config.style, &rows);
    let compact_text = display_lines.join("\n");
    let tooltip_text = bounded_tooltip(&rows);
    let surfaces = ResidentMonitorSurface::ALL
        .iter()
        .copied()
        .filter(|surface| config.surfaces.contains(surface))
        .map(|surface| project_surface(surface, &input.environment, &compact_text, &tooltip_text))
        .collect();
    Ok(ResidentMonitorProjection {
        enabled: true,
        captured_at_ms: input.captured_at_ms,
        style: config.style,
        surfaces,
        rows,
        display_lines,
        compact_text,
        tooltip_text,
        budget,
    })
}
