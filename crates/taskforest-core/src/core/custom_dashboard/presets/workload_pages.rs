//! Built-in compilation, server and battery dashboard preset pages (OPS-0913).
//!
//! Pure typed page builders; titles are locale-neutral stable tokens.

use super::super::types::{DashboardCardKind, DashboardMetric, DashboardPage};
use super::{
    BuiltinDashboardPreset, average_ref, card, metric_ref, page, per_core_ref, per_process_ref,
    range_ref, section,
};

pub(super) fn compilation_page() -> DashboardPage {
    let compute = section(
        "compilation.compute",
        "dashboard.preset.compilation.section.compute",
        0,
        0,
        6,
        12,
        vec![
            card(
                "compilation.cpu_usage",
                "dashboard.card.cpu_usage",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::CpuUsagePercent),
                (0, 0, 3, 4),
            ),
            card(
                "compilation.cpu_cores",
                "dashboard.card.cpu_core_usage",
                DashboardCardKind::Line,
                per_core_ref(DashboardMetric::CpuUsagePercent),
                (0, 4, 3, 4),
            ),
            card(
                "compilation.cpu_temp",
                "dashboard.card.cpu_temperature",
                DashboardCardKind::Gauge,
                metric_ref(DashboardMetric::CpuTemperatureCelsius),
                (0, 8, 3, 4),
            ),
            card(
                "compilation.memory_used",
                "dashboard.card.memory_used",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::MemoryUsedBytes),
                (3, 0, 3, 4),
            ),
            card(
                "compilation.memory_usage",
                "dashboard.card.memory_usage",
                DashboardCardKind::Gauge,
                range_ref(DashboardMetric::MemoryUsedPercent),
                (3, 4, 3, 4),
            ),
            card(
                "compilation.swap_used",
                "dashboard.card.swap_used",
                DashboardCardKind::Bar,
                range_ref(DashboardMetric::SwapUsedPercent),
                (3, 8, 3, 4),
            ),
        ],
    );
    let storage = section(
        "compilation.storage",
        "dashboard.preset.compilation.section.storage",
        6,
        0,
        6,
        12,
        vec![
            card(
                "compilation.disk_read",
                "dashboard.card.disk_read",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::DiskReadBytesPerSecond),
                (0, 0, 3, 6),
            ),
            card(
                "compilation.disk_write",
                "dashboard.card.disk_write",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::DiskWriteBytesPerSecond),
                (0, 6, 3, 6),
            ),
            card(
                "compilation.process_table",
                "dashboard.card.process_cpu_table",
                DashboardCardKind::Table,
                per_process_ref(DashboardMetric::ProcessCpuUsagePercent),
                (3, 0, 3, 6),
            ),
            card(
                "compilation.process_count",
                "dashboard.card.process_count",
                DashboardCardKind::Grid,
                metric_ref(DashboardMetric::ProcessCount),
                (3, 6, 3, 3),
            ),
            card(
                "compilation.thread_count",
                "dashboard.card.thread_count",
                DashboardCardKind::Grid,
                metric_ref(DashboardMetric::ThreadCount),
                (3, 9, 3, 3),
            ),
        ],
    );
    page(
        "preset.compilation",
        BuiltinDashboardPreset::Compilation.title_key(),
        vec![compute, storage],
    )
}

pub(super) fn server_page() -> DashboardPage {
    let compute = section(
        "server.compute",
        "dashboard.preset.server.section.compute",
        0,
        0,
        6,
        12,
        vec![
            card(
                "server.cpu_usage",
                "dashboard.card.cpu_usage",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::CpuUsagePercent),
                (0, 0, 3, 4),
            ),
            card(
                "server.cpu_temp",
                "dashboard.card.cpu_temperature",
                DashboardCardKind::Gauge,
                metric_ref(DashboardMetric::CpuTemperatureCelsius),
                (0, 4, 3, 4),
            ),
            card(
                "server.process_count",
                "dashboard.card.process_count",
                DashboardCardKind::Grid,
                metric_ref(DashboardMetric::ProcessCount),
                (0, 8, 3, 4),
            ),
            card(
                "server.memory_usage",
                "dashboard.card.memory_usage",
                DashboardCardKind::Gauge,
                range_ref(DashboardMetric::MemoryUsedPercent),
                (3, 0, 3, 4),
            ),
            card(
                "server.memory_used",
                "dashboard.card.memory_used",
                DashboardCardKind::Bar,
                metric_ref(DashboardMetric::MemoryUsedBytes),
                (3, 4, 3, 4),
            ),
            card(
                "server.thread_count",
                "dashboard.card.thread_count",
                DashboardCardKind::Grid,
                metric_ref(DashboardMetric::ThreadCount),
                (3, 8, 3, 4),
            ),
        ],
    );
    let io = section(
        "server.io",
        "dashboard.preset.server.section.io",
        6,
        0,
        6,
        12,
        vec![
            card(
                "server.network_rx",
                "dashboard.card.network_rx",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::NetworkRxBytesPerSecond),
                (0, 0, 3, 6),
            ),
            card(
                "server.network_tx",
                "dashboard.card.network_tx",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::NetworkTxBytesPerSecond),
                (0, 6, 3, 6),
            ),
            card(
                "server.disk_read",
                "dashboard.card.disk_read",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::DiskReadBytesPerSecond),
                (3, 0, 3, 3),
            ),
            card(
                "server.disk_write",
                "dashboard.card.disk_write",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::DiskWriteBytesPerSecond),
                (3, 3, 3, 3),
            ),
            card(
                "server.disk_usage",
                "dashboard.card.disk_usage",
                DashboardCardKind::Gauge,
                range_ref(DashboardMetric::DiskUsedPercent),
                (3, 6, 3, 3),
            ),
            card(
                "server.process_table",
                "dashboard.card.process_cpu_table",
                DashboardCardKind::Table,
                per_process_ref(DashboardMetric::ProcessCpuUsagePercent),
                (3, 9, 3, 3),
            ),
        ],
    );
    page(
        "preset.server",
        BuiltinDashboardPreset::Server.title_key(),
        vec![compute, io],
    )
}

pub(super) fn battery_page() -> DashboardPage {
    let power = section(
        "battery.power",
        "dashboard.preset.battery.section.power",
        0,
        0,
        12,
        12,
        vec![
            card(
                "battery.charge",
                "dashboard.card.battery_charge",
                DashboardCardKind::Gauge,
                range_ref(DashboardMetric::BatteryPercent),
                (0, 0, 6, 4),
            ),
            card(
                "battery.power",
                "dashboard.card.battery_power",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::BatteryPowerWatts),
                (0, 4, 6, 4),
            ),
            card(
                "battery.cpu_usage",
                "dashboard.card.cpu_usage",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::CpuUsagePercent),
                (0, 8, 6, 4),
            ),
            card(
                "battery.cpu_temp",
                "dashboard.card.cpu_temperature",
                DashboardCardKind::Gauge,
                metric_ref(DashboardMetric::CpuTemperatureCelsius),
                (6, 0, 6, 4),
            ),
            card(
                "battery.memory_usage",
                "dashboard.card.memory_usage",
                DashboardCardKind::Bar,
                range_ref(DashboardMetric::MemoryUsedPercent),
                (6, 4, 6, 4),
            ),
            card(
                "battery.gpu_usage",
                "dashboard.card.gpu_usage",
                DashboardCardKind::Line,
                average_ref(DashboardMetric::GpuUsagePercent),
                (6, 8, 6, 4),
            ),
        ],
    );
    page(
        "preset.battery",
        BuiltinDashboardPreset::Battery.title_key(),
        vec![power],
    )
}
