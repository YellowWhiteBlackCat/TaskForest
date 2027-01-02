//! Typed custom-dashboard page, section, card, grid and metric-reference
//! model (OPS-0913).
//!
//! Every page carries locale-neutral stable tokens only (`id` + `title_key`),
//! never translated copy. Layouts are bounded rectangles on an explicit grid;
//! card metric references use a closed metric/unit/aggregation/range/scale
//! vocabulary and never carry arbitrary code or OS queries.

use serde::{Deserialize, Serialize};

/// Stable identifier written into custom-dashboard transfer documents.
pub const DASHBOARD_SCHEMA_ID: &str = "taskforest.custom-dashboard";
/// Current custom-dashboard transfer schema version.
pub const DASHBOARD_SCHEMA_VERSION: u32 = 2;
/// Legacy v1 schema version accepted and migrated on import.
pub const DASHBOARD_SCHEMA_VERSION_V1: u32 = 1;
/// Schema versions this build can import (1 via migration, 2 current).
pub const SUPPORTED_DASHBOARD_SCHEMA_VERSIONS: [u32; 2] =
    [DASHBOARD_SCHEMA_VERSION_V1, DASHBOARD_SCHEMA_VERSION];

/// Maximum encoded custom-dashboard document size in bytes.
pub const MAX_DASHBOARD_DOCUMENT_BYTES: usize = 256 * 1024;
/// Maximum pages in one dashboard document.
pub const MAX_DASHBOARD_PAGES: usize = 16;
/// Maximum page grid rows.
pub const MAX_DASHBOARD_GRID_ROWS: u16 = 24;
/// Maximum page grid columns.
pub const MAX_DASHBOARD_GRID_COLUMNS: u16 = 12;
/// Maximum sections on one page.
pub const MAX_DASHBOARD_SECTIONS_PER_PAGE: usize = 8;
/// Maximum cards in one section.
pub const MAX_DASHBOARD_CARDS_PER_SECTION: usize = 16;
/// Maximum cards on one page across every section.
pub const MAX_DASHBOARD_CARDS_PER_PAGE: usize = 48;
/// Maximum characters in a stable id token.
pub const MAX_DASHBOARD_ID_CHARS: usize = 64;
/// Maximum characters in a locale-key title token.
pub const MAX_DASHBOARD_TITLE_KEY_CHARS: usize = 128;
/// Maximum characters in an optional community preset label.
pub const MAX_DASHBOARD_PRESET_LABEL_CHARS: usize = 80;
/// Maximum decimal precision accepted by a card number format.
pub const MAX_DASHBOARD_FORMAT_PRECISION: u8 = 4;
/// Maximum absolute magnitude for an explicit card range bound.
pub const MAX_DASHBOARD_RANGE_MAGNITUDE: f64 = 1.0e15;
/// Maximum series points retained for one bound panel.
pub const MAX_DASHBOARD_PANEL_SERIES_POINTS: usize = 512;

/// Bounded visual card kinds a custom dashboard page can declare.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashboardCardKind {
    Grid,
    Line,
    Gauge,
    Bar,
    Table,
}

impl DashboardCardKind {
    /// Every card kind, in canonical order.
    pub const ALL: [Self; 5] = [Self::Grid, Self::Line, Self::Gauge, Self::Bar, Self::Table];

    /// Stable machine-readable token used in exports and gates.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Line => "line",
            Self::Gauge => "gauge",
            Self::Bar => "bar",
            Self::Table => "table",
        }
    }
}

/// Closed metric vocabulary a dashboard card can bind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashboardMetric {
    CpuUsagePercent,
    CpuTemperatureCelsius,
    MemoryUsedPercent,
    MemoryUsedBytes,
    SwapUsedPercent,
    DiskReadBytesPerSecond,
    DiskWriteBytesPerSecond,
    DiskUsedPercent,
    NetworkRxBytesPerSecond,
    NetworkTxBytesPerSecond,
    GpuUsagePercent,
    GpuMemoryUsedBytes,
    GpuTemperatureCelsius,
    BatteryPercent,
    BatteryPowerWatts,
    ProcessCount,
    ThreadCount,
    ProcessCpuUsagePercent,
    ProcessMemoryBytes,
}

impl DashboardMetric {
    /// Every metric, in canonical order.
    pub const ALL: [Self; 19] = [
        Self::CpuUsagePercent,
        Self::CpuTemperatureCelsius,
        Self::MemoryUsedPercent,
        Self::MemoryUsedBytes,
        Self::SwapUsedPercent,
        Self::DiskReadBytesPerSecond,
        Self::DiskWriteBytesPerSecond,
        Self::DiskUsedPercent,
        Self::NetworkRxBytesPerSecond,
        Self::NetworkTxBytesPerSecond,
        Self::GpuUsagePercent,
        Self::GpuMemoryUsedBytes,
        Self::GpuTemperatureCelsius,
        Self::BatteryPercent,
        Self::BatteryPowerWatts,
        Self::ProcessCount,
        Self::ThreadCount,
        Self::ProcessCpuUsagePercent,
        Self::ProcessMemoryBytes,
    ];

    /// Stable metric id token used in exports, bindings and gates.
    #[must_use]
    pub const fn stable_id(self) -> &'static str {
        match self {
            Self::CpuUsagePercent => "cpu_usage_percent",
            Self::CpuTemperatureCelsius => "cpu_temperature_celsius",
            Self::MemoryUsedPercent => "memory_used_percent",
            Self::MemoryUsedBytes => "memory_used_bytes",
            Self::SwapUsedPercent => "swap_used_percent",
            Self::DiskReadBytesPerSecond => "disk_read_bytes_per_second",
            Self::DiskWriteBytesPerSecond => "disk_write_bytes_per_second",
            Self::DiskUsedPercent => "disk_used_percent",
            Self::NetworkRxBytesPerSecond => "network_rx_bytes_per_second",
            Self::NetworkTxBytesPerSecond => "network_tx_bytes_per_second",
            Self::GpuUsagePercent => "gpu_usage_percent",
            Self::GpuMemoryUsedBytes => "gpu_memory_used_bytes",
            Self::GpuTemperatureCelsius => "gpu_temperature_celsius",
            Self::BatteryPercent => "battery_percent",
            Self::BatteryPowerWatts => "battery_power_watts",
            Self::ProcessCount => "process_count",
            Self::ThreadCount => "thread_count",
            Self::ProcessCpuUsagePercent => "process_cpu_usage_percent",
            Self::ProcessMemoryBytes => "process_memory_bytes",
        }
    }

    /// Parse a stable metric id token.
    #[must_use]
    pub fn from_stable_id(token: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|metric| metric.stable_id() == token)
    }

    /// Unit family this metric must carry.
    #[must_use]
    pub const fn expected_unit(self) -> DashboardUnit {
        match self {
            Self::CpuUsagePercent
            | Self::MemoryUsedPercent
            | Self::SwapUsedPercent
            | Self::DiskUsedPercent
            | Self::GpuUsagePercent
            | Self::BatteryPercent
            | Self::ProcessCpuUsagePercent => DashboardUnit::Percent,
            Self::MemoryUsedBytes | Self::GpuMemoryUsedBytes | Self::ProcessMemoryBytes => {
                DashboardUnit::Bytes
            }
            Self::DiskReadBytesPerSecond
            | Self::DiskWriteBytesPerSecond
            | Self::NetworkRxBytesPerSecond
            | Self::NetworkTxBytesPerSecond => DashboardUnit::BytesPerSecond,
            Self::CpuTemperatureCelsius | Self::GpuTemperatureCelsius => DashboardUnit::Celsius,
            Self::BatteryPowerWatts => DashboardUnit::Watts,
            Self::ProcessCount | Self::ThreadCount => DashboardUnit::Count,
        }
    }

    /// Whether this metric supports one collection series scope.
    #[must_use]
    pub const fn supports_series(self, series: DashboardSeries) -> bool {
        match series {
            DashboardSeries::Single => true,
            DashboardSeries::PerCore => {
                matches!(self, Self::CpuUsagePercent | Self::CpuTemperatureCelsius)
            }
            DashboardSeries::PerDevice => matches!(
                self,
                Self::DiskReadBytesPerSecond
                    | Self::DiskWriteBytesPerSecond
                    | Self::DiskUsedPercent
                    | Self::NetworkRxBytesPerSecond
                    | Self::NetworkTxBytesPerSecond
                    | Self::GpuUsagePercent
                    | Self::GpuMemoryUsedBytes
                    | Self::GpuTemperatureCelsius
                    | Self::BatteryPercent
                    | Self::BatteryPowerWatts
            ),
            DashboardSeries::PerProcess => matches!(
                self,
                Self::ProcessCpuUsagePercent | Self::ProcessMemoryBytes
            ),
        }
    }
}

/// Unit family of one dashboard metric reference and bound reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashboardUnit {
    Percent,
    Bytes,
    BytesPerSecond,
    Celsius,
    Watts,
    Count,
}

impl DashboardUnit {
    /// Every unit family, in canonical order.
    pub const ALL: [Self; 6] = [
        Self::Percent,
        Self::Bytes,
        Self::BytesPerSecond,
        Self::Celsius,
        Self::Watts,
        Self::Count,
    ];

    /// Stable machine-readable token matching the shared export-unit tokens.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Percent => "percent",
            Self::Bytes => "bytes",
            Self::BytesPerSecond => "bytes_per_second",
            Self::Celsius => "celsius",
            Self::Watts => "watts",
            Self::Count => "count",
        }
    }
}

/// How a bound metric series is aggregated before display.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DashboardAggregation {
    #[default]
    Instant,
    Last,
    Average,
    Minimum,
    Maximum,
    Sum,
    Rate,
}

impl DashboardAggregation {
    /// Every aggregation, in canonical order.
    pub const ALL: [Self; 7] = [
        Self::Instant,
        Self::Last,
        Self::Average,
        Self::Minimum,
        Self::Maximum,
        Self::Sum,
        Self::Rate,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Instant => "instant",
            Self::Last => "last",
            Self::Average => "average",
            Self::Minimum => "minimum",
            Self::Maximum => "maximum",
            Self::Sum => "sum",
            Self::Rate => "rate",
        }
    }
}

/// Optional collection scope for a card's metric series.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DashboardSeries {
    #[default]
    Single,
    PerCore,
    PerDevice,
    PerProcess,
}

impl DashboardSeries {
    /// Every series scope, in canonical order.
    pub const ALL: [Self; 4] = [
        Self::Single,
        Self::PerCore,
        Self::PerDevice,
        Self::PerProcess,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::PerCore => "per_core",
            Self::PerDevice => "per_device",
            Self::PerProcess => "per_process",
        }
    }
}

/// Explicit numeric display range. Both bounds absent means auto range.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardRange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

impl DashboardRange {
    /// Automatic range selected by the renderer from real samples.
    #[must_use]
    pub const fn auto() -> Self {
        Self {
            min: None,
            max: None,
        }
    }

    /// Fixed numeric range.
    #[must_use]
    pub const fn fixed(min: f64, max: f64) -> Self {
        Self {
            min: Some(min),
            max: Some(max),
        }
    }

    /// Whether this range delegates bounds to observed samples.
    #[must_use]
    pub const fn is_auto(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }
}

/// Axis scale for a dashboard card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashboardScale {
    #[default]
    Linear,
    Logarithmic,
}

impl DashboardScale {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Logarithmic => "logarithmic",
        }
    }
}

/// Bounded numeric formatting options for a card value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardFormat {
    pub precision: u8,
    pub compact: bool,
}

impl Default for DashboardFormat {
    fn default() -> Self {
        Self {
            precision: 1,
            compact: false,
        }
    }
}

/// Typed metric reference carried by one card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardMetricRef {
    pub metric: DashboardMetric,
    pub unit: DashboardUnit,
    #[serde(default)]
    pub aggregation: DashboardAggregation,
    #[serde(default)]
    pub range: DashboardRange,
    #[serde(default)]
    pub scale: DashboardScale,
    #[serde(default)]
    pub format: DashboardFormat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series: Option<DashboardSeries>,
}

impl DashboardMetricRef {
    /// Build the default typed reference for one metric.
    #[must_use]
    pub fn new(metric: DashboardMetric) -> Self {
        Self {
            metric,
            unit: metric.expected_unit(),
            aggregation: DashboardAggregation::Instant,
            range: DashboardRange::auto(),
            scale: DashboardScale::Linear,
            format: DashboardFormat::default(),
            series: None,
        }
    }

    /// Set the aggregation.
    #[must_use]
    pub const fn with_aggregation(mut self, aggregation: DashboardAggregation) -> Self {
        self.aggregation = aggregation;
        self
    }

    /// Set the display range.
    #[must_use]
    pub fn with_range(mut self, range: DashboardRange) -> Self {
        self.range = range;
        self
    }

    /// Set the series scope.
    #[must_use]
    pub const fn with_series(mut self, series: DashboardSeries) -> Self {
        self.series = Some(series);
        self
    }

    /// Stable metric id token of this reference.
    #[must_use]
    pub const fn metric_id(&self) -> &'static str {
        self.metric.stable_id()
    }
}

/// Bounded page grid dimensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardGrid {
    pub rows: u16,
    pub columns: u16,
}

impl DashboardGrid {
    /// Construct a grid; validation checks the caps.
    #[must_use]
    pub const fn new(rows: u16, columns: u16) -> Self {
        Self { rows, columns }
    }
}

/// Rectangle placed on a grid. Section placements use page coordinates;
/// card placements use coordinates local to their section's rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardPlacement {
    pub row: u16,
    pub column: u16,
    pub row_span: u16,
    pub column_span: u16,
}

impl DashboardPlacement {
    /// Construct a placement; validation checks span and bounds.
    #[must_use]
    pub const fn new(row: u16, column: u16, row_span: u16, column_span: u16) -> Self {
        Self {
            row,
            column,
            row_span,
            column_span,
        }
    }

    /// Whether two positive-area placements overlap.
    #[must_use]
    pub const fn overlaps(&self, other: &Self) -> bool {
        let self_bottom = self.row as u32 + self.row_span as u32;
        let self_right = self.column as u32 + self.column_span as u32;
        let other_bottom = other.row as u32 + other.row_span as u32;
        let other_right = other.column as u32 + other.column_span as u32;
        (self.row as u32) < other_bottom
            && (other.row as u32) < self_bottom
            && (self.column as u32) < other_right
            && (other.column as u32) < self_right
    }
}

/// One typed dashboard card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardCard {
    pub id: String,
    pub title_key: String,
    pub kind: DashboardCardKind,
    pub metric: DashboardMetricRef,
    pub placement: DashboardPlacement,
}

/// One section inside a page. Its placement defines the local grid its cards
/// are placed on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardSection {
    pub id: String,
    pub title_key: String,
    pub placement: DashboardPlacement,
    pub cards: Vec<DashboardCard>,
}

/// One custom dashboard page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardPage {
    pub id: String,
    pub title_key: String,
    pub grid: DashboardGrid,
    pub sections: Vec<DashboardSection>,
}
