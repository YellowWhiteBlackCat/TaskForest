//! Pure projection builders for the NSH bridge view model.
//!
//! Each builder folds one owner projection (history replay, active
//! alerts, disk inventory) into root-bound rows; no shell state writes.

use taskforest_core::core::alerts::Alert;
use taskforest_core::core::metrics::{DiskMetrics, SystemSnapshot};
use taskforest_core::core::smart::SmartSelfTestKind;
use taskmanager_app_host::HistoryFrontendRuntime;
use taskmanager_application::ApplicationHistoryStatus;
use taskmanager_application::ProcessAffinityReady;
use taskmanager_application::diagnostics::DiagnosticBundleUiState;
use taskmanager_application::first_run::{FirstRunPhase, FirstRunUiState};
use taskmanager_application::i18n::{current_language, t};

use taskmanager_assets::product::{LICENSE_SPDX, NAME, NSH_NAME, REPOSITORY_URL};
use taskmanager_shell::ShellApp;
use taskmanager_shell::command_help;
use taskmanager_shell::presentation::diagnostics::{
    diagnostic_failure_message, diagnostic_redaction_summary,
};
use taskmanager_shell::presentation::first_run::first_run_failure_key;
use taskmanager_shell::presentation::observed_precise_percentage;
use taskmanager_shell::presentation::privilege_center::PrivilegeCenterInputs;
use taskmanager_shell::presentation::smart::self_test_supported;
use zhuge_ui_core::value::interval_fraction;

use taskmanager_theme::tokens::{RowDensity, UiSize};

use super::columns::{table_width, visible_columns};
pub(super) use super::service_details::{service_details_text, service_rows};
use super::{ListRow, MAX_ROWS};

/// Unicode block sparkline of the last samples, scaled to their own max.
/// Empty history yields an empty string; all-zero yields a flat line.
#[must_use]
pub fn sparkline(samples: &[f32]) -> String {
    const RAMP: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let window = if samples.len() > 12 {
        &samples[samples.len() - 12..]
    } else {
        samples
    };
    let mut peak = 0.0_f32;
    for &sample in window {
        peak = peak.max(sample);
    }
    if peak <= 0.0 {
        return RAMP[0].to_string().repeat(window.len());
    }
    window
        .iter()
        .map(|sample| {
            let scaled = sample * 7.0 / peak;
            let level = interval_fraction(scaled, 0.0, 7.0, 0.0);
            RAMP[(level * 7.0).round() as usize]
        })
        .collect()
}

pub(super) fn trunc(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// Fold the application-history projection into status copy and peak rows.
pub(super) fn history_data(history: &HistoryFrontendRuntime) -> (Option<String>, Vec<ListRow>) {
    let history_projection = history.application_history_projection();
    let (heading, detail) = history_projection.status.copy_text();
    let history_status = (history_projection.status != ApplicationHistoryStatus::Ready)
        .then(|| format!("{heading}\n{detail}"));
    let history_rows: Vec<ListRow> = history_projection
        .rows
        .iter()
        .take(MAX_ROWS)
        .map(|row| ListRow {
            key: row.display_name().to_owned(),
            title: row.display_name().to_owned(),
            detail: format!(
                "{} {} · {} {}",
                t("history.application.peak_cpu"),
                observed_precise_percentage(row.peak_cpu_usage_pct().map(|value| value as f32)),
                t("history.application.peak_memory"),
                row.peak_memory_bytes().map_or_else(
                    || "—".to_owned(),
                    |bytes| format!("{} MB", (bytes / 1_000_000.0) as u64),
                ),
            ),
            enabled: false,
        })
        .collect();
    (history_status, history_rows)
}

/// Bound one active-alert row per alert-center entry.
pub(super) fn alerts_data(alerts: &[Alert]) -> Vec<ListRow> {
    alerts
        .iter()
        .take(MAX_ROWS)
        .map(|alert| ListRow {
            key: format!("{}-{}", alert.target, alert.active_since_ms),
            title: alert.target.clone(),
            detail: format!(
                "{:?} · {:?} · {} / {}",
                alert.metric,
                alert.severity,
                observed_precise_percentage(Some(alert.value)),
                observed_precise_percentage(Some(alert.threshold)),
            ),
            enabled: false,
        })
        .collect()
}

/// Bound disk inventory rows with SMART short-test support evidence.
pub(super) fn disk_rows_data(disks: &[DiskMetrics]) -> Vec<ListRow> {
    disks
        .iter()
        .take(MAX_ROWS)
        .map(|disk| ListRow {
            key: disk.name.clone(),
            title: if disk.model.is_empty() {
                disk.name.clone()
            } else {
                disk.model.clone()
            },
            detail: format!(
                "{} · {}",
                disk.name,
                if self_test_supported(disk, SmartSelfTestKind::Short) {
                    t("health.kind_short")
                } else {
                    "—"
                },
            ),
            enabled: false,
        })
        .collect()
}

/// Product-about text for the frontend-local About bar.
pub(super) fn about_app_text() -> String {
    format!(
        "{}\n{} ({}) · {} {}\n{}\n{}: {}\n{}: {}",
        t("about.title"),
        NAME,
        NSH_NAME,
        t("about.version"),
        env!("CARGO_PKG_VERSION"),
        t("about.description"),
        t("about.license"),
        LICENSE_SPDX,
        t("about.repository"),
        REPOSITORY_URL,
    )
}

/// Command-help text for the frontend-local Help bar.
pub(super) fn help_text() -> String {
    let mut out = t("settings.keyboard").to_owned();
    for row in command_help() {
        out.push_str(&format!(
            "\n{}  {} — {}",
            row.shortcut, row.label, row.description
        ));
    }
    out
}

/// Settings surface state projected from the owner configuration
/// snapshot (language / skin / refresh cadence / history recording).
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsInfo {
    pub language: String,
    pub skin: String,
    pub refresh_ms: u64,
    pub history_persistence: bool,
    pub ui_font: String,
    pub mono_font: String,
    pub ui_size: String,
    pub density: String,
    pub motion: String,
    pub text_rendering: String,
    pub mode: String,
    pub high_contrast: bool,
    pub window_decorations: String,
    pub startup_page: String,
    pub gray_zero_values: bool,
    pub notify_enabled: bool,
    pub quiet_hours: Option<(u16, u16)>,
    pub show_cpu: bool,
    pub show_memory: bool,
    pub show_disks: bool,
    pub show_network: bool,
    pub show_gpus: bool,
    pub show_network_wired: bool,
    pub show_network_wireless: bool,
    pub show_network_vpn: bool,
    pub show_network_virtual: bool,
    pub show_network_other: bool,
    pub graph_data_points: u32,
    pub sliding_graphs: bool,
    pub network_dynamic_scaling: bool,
    pub mem_use_bytes: bool,
    pub mem_use_base2: bool,
    pub drive_use_bytes: bool,
    pub drive_use_base2: bool,
    pub network_use_bytes: bool,
    pub network_use_base2: bool,
    pub privileges: Vec<PrivilegeRowView>,
}

/// One permission-center row as the settings bar renders it: owner
/// label/state copy keys plus whether an Authorize action is offered.
#[derive(Clone, Debug, PartialEq)]
pub struct PrivilegeRowView {
    pub label_key: &'static str,
    pub state_key: &'static str,
    pub actionable: bool,
}

/// Settings surface projection from the shell + owner config snapshot.
pub(super) fn settings_info(
    shell: &ShellApp,
    config: &taskforest_core::config::Config,
) -> SettingsInfo {
    SettingsInfo {
        language: current_language().code().to_owned(),
        skin: config.skin.clone(),
        refresh_ms: config.refresh_ms,
        history_persistence: config.history_persistence,
        ui_font: config.ui_font.clone(),
        mono_font: config.mono_font.clone(),
        ui_size: config.ui_size.clone(),
        density: config.density.clone(),
        motion: config.motion.clone(),
        text_rendering: config.text_rendering.clone(),
        mode: config.mode.clone(),
        high_contrast: config.hc,
        window_decorations: config.window_decorations.clone(),
        startup_page: config.startup_page.clone(),
        gray_zero_values: config.gray_zero_values,
        notify_enabled: shell.projection().alert_center.policy().enabled,
        quiet_hours: shell
            .projection()
            .alert_center
            .policy()
            .quiet_hours
            .map(|hours| (hours.start_minutes, hours.end_minutes)),
        show_cpu: config.show_cpu,
        show_memory: config.show_memory,
        show_disks: config.show_disks,
        show_network: config.show_network,
        show_gpus: config.show_gpus,
        show_network_wired: config.show_network_wired,
        show_network_wireless: config.show_network_wireless,
        show_network_vpn: config.show_network_vpn,
        show_network_virtual: config.show_network_virtual,
        show_network_other: config.show_network_other,
        graph_data_points: config.graph_data_points,
        sliding_graphs: config.sliding_graphs,
        network_dynamic_scaling: config.network_dynamic_scaling,
        mem_use_bytes: config.memory_use_bytes,
        mem_use_base2: config.memory_use_base2,
        drive_use_bytes: config.drive_use_bytes,
        drive_use_base2: config.drive_use_base2,
        network_use_bytes: config.network_use_bytes,
        network_use_base2: config.network_use_base2,
        privileges: PrivilegeCenterInputs::from_shell(shell)
            .rows()
            .into_iter()
            .map(|row| PrivilegeRowView {
                label_key: row.label_key,
                state_key: row.state.label_key(),
                actionable: row.action.is_some(),
            })
            .collect(),
    }
}

/// Fold the diagnostic-bundle UI state into root bar text.
pub(super) fn diagnostic_text(state: Option<&DiagnosticBundleUiState>) -> String {
    match state {
        Some(DiagnosticBundleUiState::Preview(plan)) => {
            let preview = plan.preview();
            let mut out = format!(
                "{}\n{}",
                t("diagnostics.title"),
                diagnostic_redaction_summary(preview)
            );
            for file in &preview.files {
                out.push_str(&format!("\n{} · {} B", file.name, file.bytes));
            }
            out
        }
        Some(DiagnosticBundleUiState::Writing(preview)) => format!(
            "{}\n{}",
            t("diagnostics.writing"),
            diagnostic_redaction_summary(preview)
        ),
        Some(DiagnosticBundleUiState::Complete(path)) => {
            t("diagnostics.complete").replace("{path}", &path.display().to_string())
        }
        Some(DiagnosticBundleUiState::Failed(error)) => diagnostic_failure_message(error),
        None => t("diagnostics.failed").to_owned(),
    }
}

/// Append the current snapshot's GPU/network samples to the histories
/// (bounded), returning the snapshot stamp they came from.
fn append_perf_sample(
    shell: &ShellApp,
    gpu_history: &mut std::collections::VecDeque<f32>,
    net_history: &mut std::collections::VecDeque<f32>,
    gpu_memory_histories: &mut std::collections::HashMap<String, std::collections::VecDeque<f32>>,
) {
    let Some(snapshot) = shell.projection().snapshot.as_ref() else {
        return;
    };
    if let Some(util) = snapshot
        .gpu
        .first()
        .and_then(|gpu| gpu.current_utilization_pct())
    {
        gpu_history.push_back(util);
        while gpu_history.len() > 120 {
            gpu_history.pop_front();
        }
    }
    let mut total = 0.0_f32;
    let mut any = false;
    for net in &snapshot.networks {
        if let (Some(rx), Some(tx)) = (
            net.current_rx_bytes_per_sec(),
            net.current_tx_bytes_per_sec(),
        ) {
            total += (rx + tx) as f32;
            any = true;
        }
    }
    if any {
        net_history.push_back(total);
        while net_history.len() > 120 {
            net_history.pop_front();
        }
    }
    for gpu in &snapshot.gpu {
        let sample = super::series::gpu_memory_percent(gpu).unwrap_or(f32::NAN);
        let history = gpu_memory_histories
            .entry(gpu.device_id.clone())
            .or_default();
        history.push_back(sample);
        while history.len() > 120 {
            history.pop_front();
        }
    }
}

/// Append one sample per distinct snapshot stamp (drain path).
pub(super) fn record_perf_sample(
    shell: &ShellApp,
    gpu_history: &mut std::collections::VecDeque<f32>,
    net_history: &mut std::collections::VecDeque<f32>,
    gpu_memory_histories: &mut std::collections::HashMap<String, std::collections::VecDeque<f32>>,
    last_stamp: &mut u64,
) {
    let stamp = shell
        .projection()
        .snapshot
        .as_ref()
        .map_or(0, |snapshot| snapshot.timestamp_ms);
    if stamp == 0 || stamp == *last_stamp {
        return;
    }
    *last_stamp = stamp;
    append_perf_sample(shell, gpu_history, net_history, gpu_memory_histories);
}

/// Seed demo histories with one sample from the fixture snapshot.
pub(super) fn demo_perf_histories(
    shell: &ShellApp,
) -> (
    std::collections::VecDeque<f32>,
    std::collections::VecDeque<f32>,
    std::collections::HashMap<String, std::collections::VecDeque<f32>>,
    u64,
) {
    let mut gpu_history = std::collections::VecDeque::new();
    let mut net_history = std::collections::VecDeque::new();
    let mut gpu_memory_histories = std::collections::HashMap::new();
    append_perf_sample(
        shell,
        &mut gpu_history,
        &mut net_history,
        &mut gpu_memory_histories,
    );
    let stamp = shell
        .projection()
        .snapshot
        .as_ref()
        .map_or(0, |snapshot| snapshot.timestamp_ms);
    (gpu_history, net_history, gpu_memory_histories, stamp)
}

/// Fold one ready affinity state into editor text.
pub(super) fn affinity_text(ready: &ProcessAffinityReady) -> String {
    format!(
        "{} (PID {})\n{}: {}",
        ready.target.name,
        ready.target.pid,
        t("proc.affinity_mask"),
        ready
            .cpus
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(","),
    )
}

/// Fold the first-run controller state into bar text.
pub(super) fn first_run_text(state: &FirstRunUiState) -> String {
    let mut out = format!("{}\n{}", t("first_run.title"), t("first_run.description"));
    match state.phase {
        FirstRunPhase::Hidden | FirstRunPhase::Discovering => {
            out.push_str(&format!("\n{}", t("first_run.discovering")));
        }
        FirstRunPhase::Available => {
            if let Some(info) = &state.info {
                out.push_str(&format!(
                    "\n{}: {}\n{}: {}\n{}: {}",
                    t("first_run.location"),
                    info.path.display(),
                    t("first_run.run_command"),
                    info.run_command,
                    t("first_run.revert_command"),
                    info.revert_command,
                ));
            }
        }
        FirstRunPhase::Running => out.push_str(&format!("\n{}", t("first_run.running"))),
        FirstRunPhase::Reverting => out.push_str(&format!("\n{}", t("first_run.reverting"))),
        FirstRunPhase::Restarting => out.push_str(&format!("\n{}", t("first_run.restarting"))),
        FirstRunPhase::RestartRequired => {
            out.push_str(&format!("\n{}", t("first_run.restart_required")));
        }
        FirstRunPhase::Failed(kind) => {
            out.push_str(&format!("\n{}", t(first_run_failure_key(kind))))
        }
    }
    out
}

/// Bound GPU and network device rows for the Performance page.
pub(super) fn device_rows(snapshot: &SystemSnapshot) -> Vec<ListRow> {
    let mut rows: Vec<ListRow> = snapshot
        .gpu
        .iter()
        .take(MAX_ROWS)
        .map(|gpu| ListRow {
            key: gpu.device_id.clone(),
            title: gpu
                .marketing_name
                .clone()
                .unwrap_or_else(|| gpu.brand.clone()),
            detail: format!(
                "{} {} · {}",
                t("common.gpu"),
                observed_precise_percentage(gpu.current_utilization_pct()),
                gpu.current_memory_used_bytes()
                    .map_or_else(|| "—".to_owned(), |used| format!("{} MB", used / 1_000_000)),
            ),
            enabled: false,
        })
        .collect();
    rows.extend(snapshot.networks.iter().take(MAX_ROWS).map(|net| ListRow {
        key: net.device_id.to_string(),
        title: net.interface_name.to_string(),
        detail: format!(
            "{} {} · {} {}",
            t("common.network"),
            observed_precise_percentage(net.current_utilization_pct()),
            net.current_rx_bytes_per_sec().map_or_else(
                || "—".to_owned(),
                |rate| format!("{rate} B/s")
            ),
            net.current_tx_bytes_per_sec().map_or_else(
                || "—".to_owned(),
                |rate| format!("{rate} B/s")
            ),
        ),
        enabled: false,
    }));
    rows
}

/// Which Performance chart a modal dialog presents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartKind {
    Cpu,
    Memory,
    Gpu,
    Network,
    Disk,
}

/// The open chart dialog's bound projection.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartDialogInfo {
    pub kind: ChartKind,
    pub title: String,
    pub series: Vec<f32>,
    pub peak: f32,
}

/// Build the modal chart projection for one open series.
pub(super) fn chart_dialog_info(
    kind: ChartKind,
    cpu: &[f32],
    mem: &[f32],
    gpu: &[f32],
    net: &[f32],
    disk: &[f32],
    disk_peak: f32,
) -> ChartDialogInfo {
    let (title_key, series, peak) = match kind {
        ChartKind::Cpu => ("common.cpu", cpu.to_vec(), 100.0),
        ChartKind::Memory => ("common.memory", mem.to_vec(), 100.0),
        ChartKind::Gpu => ("common.gpu", gpu.to_vec(), 100.0),
        ChartKind::Network => ("common.network", net.to_vec(), 0.0),
        ChartKind::Disk => ("common.disk", disk.to_vec(), disk_peak),
    };
    ChartDialogInfo {
        kind,
        title: t(title_key).to_owned(),
        series,
        peak,
    }
}

/// Combined skin/font/mode/contrast theme key bound by the root
/// token rebind.
pub(super) fn theme_key(config: &taskforest_core::config::Config) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        config.skin,
        config.ui_font,
        config.mono_font,
        config.mode,
        if config.hc { "1" } else { "0" }
    )
}

/// Body font size for the persisted UI-size token.
pub(super) fn ui_font_size(config: &taskforest_core::config::Config) -> f32 {
    UiSize::from_config_token(&config.ui_size)
        .body_font_size()
        .0
}

/// Body line height for the persisted row-density token.
pub(super) fn density_line_height(config: &taskforest_core::config::Config) -> f32 {
    RowDensity::from_config_token(&config.density)
        .unwrap_or(RowDensity::Comfortable)
        .line_height()
        .0
}

/// The failed-session view model (typed absence everywhere).
pub(super) fn failed_view_model(error: String) -> super::ViewModel {
    let defaults = taskforest_core::config::Config::default();
    let columns = visible_columns(&defaults, None);
    let table_width = table_width(&columns);
    super::ViewModel {
        status: super::SessionStatus::Failed,
        error: Some(error),
        page: super::PageKind::Applications,
        rows: Vec::new(),
        services: Vec::new(),
        service_filter: "all".to_owned(),
        service_log_level_label: String::new(),
        service_log_time_label: String::new(),
        service_log_paused: false,
        service_log_follow: false,
        service_log_copy_feedback: None,
        service_log_export_notice: None,
        snapshot_export_notice: None,
        startup: Vec::new(),
        startup_filter: "all".to_owned(),
        startup_source_notice: None,
        startup_source_retryable: false,
        startup_boot_lines: Vec::new(),
        startup_boot_total_ms: None,
        startup_boot_segments: Vec::new(),
        sessions: Vec::new(),
        sessions_source_notice: None,
        sessions_source_retryable: false,
        session_status_line: String::new(),
        system_section: "dashboard".to_owned(),
        system_body: String::new(),
        hardware_view: None,
        dashboard_window: "history-15m".to_owned(),
        dashboard_coverage: String::new(),
        dashboard_cpu_series: Vec::new(),
        dashboard_memory_series: Vec::new(),
        dashboard_disk_series: Vec::new(),
        dashboard_network_series: Vec::new(),
        dashboard_visible_metrics: Vec::new(),
        dashboard_can_page_previous: false,
        dashboard_can_page_next: false,
        dashboard_selection_metric: "cpu".to_owned(),
        dashboard_selection_latest: true,
        overlay: None,
        list_cursor: 0,
        about: None,
        history_rows: Vec::new(),
        history_status: None,
        settings: None,
        theme_key: String::new(),
        ui_font_size: 16.0,
        density_line_height: 1.4,
        motion_token: String::new(),
        text_rendering: String::new(),
        columns,
        column_toggles: None,
        table_width,
        gray_zero_values: defaults.gray_zero_values,
        show_cpu: defaults.show_cpu,
        show_memory: defaults.show_memory,
        show_disks: defaults.show_disks,
        show_network: defaults.show_network,
        show_gpus: defaults.show_gpus,
        sidebar_devices: Vec::new(),
        sidebar_width: defaults.sidebar_width,
        selected_device: None,
        sidebar_edit: false,
        chart_hover: None,
        hover_texts: None,
        disk_peak100: false,
        containers: None,
        health: None,
        properties: None,
        alerts: None,
        alert_rules: None,
        alert_transfer_feedback: None,
        alert_events: None,
        alert_events_filter: String::new(),
        alert_events_unread: 0,
        saved_views: None,
        saved_view_transfer_feedback: None,
        saved_view_notice: None,
        disk_rows: Vec::new(),
        device_rows: Vec::new(),
        sort_text: String::new(),
        diagnostic: None,
        first_run: None,
        about_app: None,
        help: None,
        service_details: None,
        run_task_active: false,
        run_draft: String::new(),
        run_error: None,
        affinity: None,
        affinity_draft: String::new(),
        chart_dialog: None,
        gpu_series: Vec::new(),
        gpu_memory_series: Vec::new(),
        net_series: Vec::new(),
        disk_series: Vec::new(),
        disk_read_series: Vec::new(),
        disk_write_series: Vec::new(),
        net_rx_series: Vec::new(),
        net_tx_series: Vec::new(),
        disk_lane_peak: 0.0,
        net_lane_peak: 0.0,
        swap_series: Vec::new(),
        has_swap: false,
        per_core_series: Vec::new(),
        battery_series: Vec::new(),
        battery_power_series: Vec::new(),
        fan_series: Vec::new(),
        fan_temperature_series: Vec::new(),
        fan_peak: 1000.0,
        gpu_engine_series: Vec::new(),
        disk_aggregate_series: Vec::new(),
        disk_partition_lines: Vec::new(),
        disk_usage_lines: Vec::new(),
        disk_usage_mounts: Vec::new(),
        disk_usage_scanning: false,
        disk_usage_entries: Vec::new(),
        smart_details: None,
        smart_visible: false,
        perf_detail: None,
        cpu_spark: String::new(),
        mem_spark: String::new(),
        cpu_series: Vec::new(),
        mem_series: Vec::new(),
        total_processes: None,
        uninterruptible_summary: None,
        cpu_percent: None,
        mem_used_percent: None,
        uptime_secs: None,
        selected_pid: None,
        selected_summary: None,
        selected_detail: None,
        search_query: String::new(),
        search_active: false,
        proc_status_filter: "all".to_owned(),
        proc_action_feedback: None,
    }
}
