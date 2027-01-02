//! Typed custom dashboards and preset pages (OPS-0913).
//!
//! This module owns the bounded, platform-neutral model for custom dashboard
//! pages: locale-neutral title tokens, grid-placed sections and cards, a
//! closed metric/unit/aggregation/range/scale/format reference vocabulary,
//! typed panel bindings that keep unavailable metrics honest, versioned JSON
//! import/export with v1 migration, community presets as inert data, and the
//! deterministic built-in preset pages (overview, gaming, compilation, server,
//! battery). No OS access, clock reads, scripts, URLs or arbitrary code exist
//! here; frontends bind these projections to the i18n and unit owners.

mod binding;
mod presets;
mod schema;
mod types;
mod validate;

pub use binding::{
    DashboardCardBinding, DashboardDataError, DashboardDataState, DashboardMetricValue,
    DashboardPanelData, DashboardSeriesPoint, bind_dashboard_metric,
};
pub use presets::{BuiltinDashboardPreset, builtin_dashboard_pages, builtin_dashboard_presets};
pub use schema::{
    DashboardDocument, DashboardImport, DashboardPresetMetadata, DashboardTransferError,
    export_dashboard_json, import_dashboard_json, parse_dashboard_document,
};
pub use types::{
    DASHBOARD_SCHEMA_ID, DASHBOARD_SCHEMA_VERSION, DASHBOARD_SCHEMA_VERSION_V1,
    DashboardAggregation, DashboardCard, DashboardCardKind, DashboardFormat, DashboardGrid,
    DashboardMetric, DashboardMetricRef, DashboardPage, DashboardPlacement, DashboardRange,
    DashboardScale, DashboardSection, DashboardSeries, DashboardUnit, MAX_DASHBOARD_CARDS_PER_PAGE,
    MAX_DASHBOARD_CARDS_PER_SECTION, MAX_DASHBOARD_DOCUMENT_BYTES, MAX_DASHBOARD_FORMAT_PRECISION,
    MAX_DASHBOARD_GRID_COLUMNS, MAX_DASHBOARD_GRID_ROWS, MAX_DASHBOARD_ID_CHARS,
    MAX_DASHBOARD_PAGES, MAX_DASHBOARD_PANEL_SERIES_POINTS, MAX_DASHBOARD_PRESET_LABEL_CHARS,
    MAX_DASHBOARD_RANGE_MAGNITUDE, MAX_DASHBOARD_SECTIONS_PER_PAGE, MAX_DASHBOARD_TITLE_KEY_CHARS,
    SUPPORTED_DASHBOARD_SCHEMA_VERSIONS,
};
pub use validate::DashboardValidationError;

#[cfg(test)]
#[path = "../../tests/headless/core_core_custom_dashboard_tests.rs"]
mod tests;
