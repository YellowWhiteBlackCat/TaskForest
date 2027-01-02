//! Built-in custom dashboard presets (OPS-0913).
//!
//! Presets are deterministic, typed pages built from the closed dashboard
//! vocabulary. Titles are locale-neutral stable tokens (`dashboard.preset.*`
//! and `dashboard.card.*`); no translated copy or second dictionary lives
//! here.

use super::schema::{DashboardDocument, DashboardPresetMetadata};
use super::types::{
    DashboardAggregation, DashboardCard, DashboardCardKind, DashboardGrid, DashboardMetric,
    DashboardMetricRef, DashboardPage, DashboardPlacement, DashboardRange, DashboardSection,
    DashboardSeries,
};

mod core_pages;
mod workload_pages;

use core_pages::{gaming_page, overview_page};
use workload_pages::{battery_page, compilation_page, server_page};

/// Built-in preset pages, in canonical product order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BuiltinDashboardPreset {
    Overview,
    Gaming,
    Compilation,
    Server,
    Battery,
}

impl BuiltinDashboardPreset {
    /// Every built-in preset, in deterministic order.
    pub const ALL: [Self; 5] = [
        Self::Overview,
        Self::Gaming,
        Self::Compilation,
        Self::Server,
        Self::Battery,
    ];

    /// Stable preset id token.
    #[must_use]
    pub const fn stable_id(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Gaming => "gaming",
            Self::Compilation => "compilation",
            Self::Server => "server",
            Self::Battery => "battery",
        }
    }

    /// Stable locale-neutral preset title key.
    #[must_use]
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Overview => "dashboard.preset.overview.title",
            Self::Gaming => "dashboard.preset.gaming.title",
            Self::Compilation => "dashboard.preset.compilation.title",
            Self::Server => "dashboard.preset.server.title",
            Self::Battery => "dashboard.preset.battery.title",
        }
    }

    /// Resolve a preset from its stable id token.
    #[must_use]
    pub fn from_stable_id(token: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preset| preset.stable_id() == token)
    }

    /// Build this preset's typed page.
    #[must_use]
    pub fn page(self) -> DashboardPage {
        match self {
            Self::Overview => overview_page(),
            Self::Gaming => gaming_page(),
            Self::Compilation => compilation_page(),
            Self::Server => server_page(),
            Self::Battery => battery_page(),
        }
    }

    /// Build this preset as a validated-shape document with preset metadata.
    #[must_use]
    pub fn document(self) -> DashboardDocument {
        DashboardDocument::with_preset(
            DashboardPresetMetadata::new(self.stable_id(), self.title_key()),
            vec![self.page()],
        )
    }
}

/// All built-in preset documents in deterministic order.
#[must_use]
pub fn builtin_dashboard_presets() -> Vec<DashboardDocument> {
    BuiltinDashboardPreset::ALL
        .into_iter()
        .map(BuiltinDashboardPreset::document)
        .collect()
}

/// All built-in preset pages in deterministic order.
#[must_use]
pub fn builtin_dashboard_pages() -> Vec<DashboardPage> {
    BuiltinDashboardPreset::ALL
        .into_iter()
        .map(BuiltinDashboardPreset::page)
        .collect()
}

fn metric_ref(metric: DashboardMetric) -> DashboardMetricRef {
    DashboardMetricRef::new(metric)
}

fn average_ref(metric: DashboardMetric) -> DashboardMetricRef {
    DashboardMetricRef::new(metric).with_aggregation(DashboardAggregation::Average)
}

fn range_ref(metric: DashboardMetric) -> DashboardMetricRef {
    DashboardMetricRef::new(metric).with_range(DashboardRange::fixed(0.0, 100.0))
}

fn per_core_ref(metric: DashboardMetric) -> DashboardMetricRef {
    DashboardMetricRef::new(metric)
        .with_aggregation(DashboardAggregation::Average)
        .with_series(DashboardSeries::PerCore)
}

fn per_process_ref(metric: DashboardMetric) -> DashboardMetricRef {
    DashboardMetricRef::new(metric).with_series(DashboardSeries::PerProcess)
}

pub(super) fn card(
    id: &str,
    title_key: &str,
    kind: DashboardCardKind,
    metric: DashboardMetricRef,
    rect: (u16, u16, u16, u16),
) -> DashboardCard {
    let (row, column, row_span, column_span) = rect;
    DashboardCard {
        id: id.to_owned(),
        title_key: title_key.to_owned(),
        kind,
        metric,
        placement: DashboardPlacement::new(row, column, row_span, column_span),
    }
}

pub(super) fn section(
    id: &str,
    title_key: &str,
    row: u16,
    column: u16,
    row_span: u16,
    column_span: u16,
    cards: Vec<DashboardCard>,
) -> DashboardSection {
    DashboardSection {
        id: id.to_owned(),
        title_key: title_key.to_owned(),
        placement: DashboardPlacement::new(row, column, row_span, column_span),
        cards,
    }
}

pub(super) fn page(id: &str, title_key: &str, sections: Vec<DashboardSection>) -> DashboardPage {
    DashboardPage {
        id: id.to_owned(),
        title_key: title_key.to_owned(),
        grid: DashboardGrid::new(12, 12),
        sections,
    }
}
