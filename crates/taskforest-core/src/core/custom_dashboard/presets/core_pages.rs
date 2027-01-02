//! Built-in overview and gaming dashboard preset pages (OPS-0913).
//!
//! Pure typed page builders; titles are locale-neutral stable tokens.

use super::super::types::{DashboardCardKind, DashboardMetric, DashboardPage};
use super::{
    BuiltinDashboardPreset, average_ref, card, metric_ref, page, per_process_ref, range_ref,
    section,
};

pub(super) fn overview_page() -> DashboardPage {
    let compute = section(
        "overview.compute",
        "dashboard.preset.overview.section.compute",
        0,
        0,
        6,
        12,
        vec![
            card(
                "overview.cpu_usage",
                "dashboard.card.cpu_usage",
                DashboardCardKind::Gauge,
                range_ref(DashboardMetric::CpuUsagePercent),
                (0, 0, 3, 4),
            ),
            card(
                "overview.memory_usage",
                "dashboard.card.memory_usage",
                DashboardCardKind::Grid,
                range_ref(DashboardMetric::MemoryUsedPercent),
                (0, 4, 3, 4),
            ),
            card(
                "overview.cpu_temp",
                "dashboard.card.cpu_temperature",
                DashboardCardKind::Gauge,
                metric_ref(DashboardMetric::CpuTemperatureCelsius),
                (0, 8, 3, 4),
            ),
            card(
                "overview.gpu_usage",
                "dashboard.card.gpu_usage",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::GpuUsagePercent),
                (3, 0, 3, 4),
            ),
            card(
                "overview.process_count",
                "dashboard.card.process_count",
                DashboardCardKind::Grid,
                metric_ref(DashboardMetric::ProcessCount),
                (3, 4, 3, 4),
            ),
            card(
                "overview.gpu_memory",
                "dashboard.card.gpu_memory",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::GpuMemoryUsedBytes),
                (3, 8, 3, 4),
            ),
        ],
    );
    let io = section(
        "overview.io",
        "dashboard.preset.overview.section.io",
        6,
        0,
        6,
        12,
        vec![
            card(
                "overview.network_rx",
                "dashboard.card.network_rx",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::NetworkRxBytesPerSecond),
                (0, 0, 3, 6),
            ),
            card(
                "overview.network_tx",
                "dashboard.card.network_tx",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::NetworkTxBytesPerSecond),
                (0, 6, 3, 6),
            ),
            card(
                "overview.disk_read",
                "dashboard.card.disk_read",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::DiskReadBytesPerSecond),
                (3, 0, 3, 6),
            ),
            card(
                "overview.disk_write",
                "dashboard.card.disk_write",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::DiskWriteBytesPerSecond),
                (3, 6, 3, 6),
            ),
        ],
    );
    page(
        "preset.overview",
        BuiltinDashboardPreset::Overview.title_key(),
        vec![compute, io],
    )
}

pub(super) fn gaming_page() -> DashboardPage {
    let gpu = section(
        "gaming.gpu",
        "dashboard.preset.gaming.section.gpu",
        0,
        0,
        6,
        12,
        vec![
            card(
                "gaming.gpu_usage",
                "dashboard.card.gpu_usage",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::GpuUsagePercent),
                (0, 0, 3, 6),
            ),
            card(
                "gaming.gpu_memory",
                "dashboard.card.gpu_memory",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::GpuMemoryUsedBytes),
                (0, 6, 3, 6),
            ),
            card(
                "gaming.gpu_temp",
                "dashboard.card.gpu_temperature",
                DashboardCardKind::Gauge,
                metric_ref(DashboardMetric::GpuTemperatureCelsius),
                (3, 0, 3, 4),
            ),
            card(
                "gaming.cpu_usage",
                "dashboard.card.cpu_usage",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::CpuUsagePercent),
                (3, 4, 3, 4),
            ),
            card(
                "gaming.cpu_temp",
                "dashboard.card.cpu_temperature",
                DashboardCardKind::Gauge,
                metric_ref(DashboardMetric::CpuTemperatureCelsius),
                (3, 8, 3, 4),
            ),
        ],
    );
    let system = section(
        "gaming.system",
        "dashboard.preset.gaming.section.system",
        6,
        0,
        6,
        12,
        vec![
            card(
                "gaming.memory_usage",
                "dashboard.card.memory_usage",
                DashboardCardKind::Bar,
                range_ref(DashboardMetric::MemoryUsedPercent),
                (0, 0, 3, 4),
            ),
            card(
                "gaming.memory_used",
                "dashboard.card.memory_used",
                DashboardCardKind::Grid,
                metric_ref(DashboardMetric::MemoryUsedBytes),
                (0, 4, 3, 4),
            ),
            card(
                "gaming.process_table",
                "dashboard.card.process_cpu_table",
                DashboardCardKind::Table,
                per_process_ref(DashboardMetric::ProcessCpuUsagePercent),
                (0, 8, 3, 4),
            ),
            card(
                "gaming.disk_read",
                "dashboard.card.disk_read",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::DiskReadBytesPerSecond),
                (3, 0, 3, 6),
            ),
            card(
                "gaming.network_rx",
                "dashboard.card.network_rx",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::NetworkRxBytesPerSecond),
                (3, 6, 3, 6),
            ),
        ],
    );
    page(
        "preset.gaming",
        BuiltinDashboardPreset::Gaming.title_key(),
        vec![gpu, system],
    )
}
