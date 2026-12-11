//! View-model assembly: the per-tick projection of shell state into
//! the root's [`super::ViewModel`]. Split from `bridge.rs` (which owns
//! the session lifecycle) by responsibility; field privacy keeps this
//! module inside the bridge subtree.

use std::time::SystemTime;

use taskforest_core::core::services::{ServiceLogLevelFilter, ServiceLogTimeFilter};
use taskforest_core::core::time::unix_millis;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::SystemHistoryWindow;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::system_timeline::TimelineStatistic;
use taskmanager_application::{AppPage, ProcessAffinityState};
use taskmanager_shell::presentation::smart::smart_section_visible;
use taskmanager_shell::presentation::system_information::groups;
use taskmanager_shell::presentation::uninterruptible_process_summary;
use taskmanager_shell::saved_views::feedback_text;
use taskmanager_shell::{SearchSlot, SortDir};

use super::overlay::overlay_info;
use super::perf;
use super::projections::sparkline;
use super::projections::{
    about_app_text, affinity_text, alerts_data, diagnostic_text, disk_rows_data, help_text,
    history_data, service_details_text, service_rows,
};
use super::properties::{properties_text, unit_prefs};
use super::service_details::{log_level_label, log_time_label};
use super::{LocalBar, MAX_ROWS, PageKind, ProcRow, Session, SessionStatus, ViewModel};
use super::{
    alert_events, alert_rules, cells, columns, devices, hardware_view, health, projections,
    saved_views, series, startup, system, users,
};
use crate::bridge::captions;

impl Session {
    /// Project the current shell state into the root's view model.
    #[must_use]
    #[cfg_attr(
        any(target_os = "linux", target_os = "macos", target_os = "windows"),
        allow(
            clippy::too_many_lines,
            reason = "cross-platform projection boundary assembles the complete ViewModel"
        )
    )]
    pub fn view_model(&self) -> ViewModel {
        if let Some(error) = &self.failed {
            return ViewModel::failed(error.clone());
        }
        let store = self.shell.projection();
        let snapshot = store.snapshot.as_ref();
        let mem_used_percent = match (
            snapshot.and_then(|s| s.memory.current_used_bytes()),
            snapshot.and_then(|s| s.memory.current_total_bytes()),
        ) {
            (Some(used), Some(total)) if total > 0 => Some(used as f32 * 100.0 / total as f32),
            _ => None,
        };
        let status = if self.demo {
            SessionStatus::Demo
        } else if snapshot.is_some() {
            SessionStatus::Ready
        } else {
            SessionStatus::Waiting
        };
        let selected_pid = self
            .shell
            .selected_row_summary()
            .and_then(|summary| summary.split('\t').next().and_then(|pid| pid.parse().ok()));
        let timeline = self
            .shell
            .system_timeline_series(SystemHistoryWindow::SixtyMinutes);
        let overlay = self
            .shell
            .pending_confirmation()
            .map(|pending| overlay_info(pending, store.services.as_deref().unwrap_or_default()));
        let about = if self.local_bar == LocalBar::About {
            Some(match store.hardware.as_ref() {
                Some(hardware) => {
                    let mut out = t("system_about.title").to_owned();
                    for group in groups(hardware, self.appearance) {
                        out.push_str(&format!("\n{}", t(group.title_key)));
                        for row in group.rows {
                            out.push_str(&format!("\n{}: {}", t(row.label_key), row.value));
                        }
                    }
                    out
                }
                None => t("system_about.title").to_owned(),
            })
        } else {
            None
        };
        let (history_status, history_rows) = history_data(&self.history);
        let properties = properties_text(
            self.shell.process_properties_target(),
            store.processes.as_ref(),
            store.process_insights.as_ref(),
            unit_prefs(&self.config_snapshot),
        );
        let units = unit_prefs(&self.config_snapshot);
        let columns = self.columns();
        let table_width = columns::table_width(&columns);
        let alerts = (self.local_bar == LocalBar::Alerts)
            .then(|| alerts_data(store.alert_center.active_alerts()));
        let disk_rows = disk_rows_data(snapshot.map_or(&[], |snapshot| &snapshot.disks));
        let device_rows = snapshot.map_or_else(Vec::new, projections::device_rows);
        let diagnostic = (self.local_bar == LocalBar::Diagnostic)
            .then(|| diagnostic_text(self.diag_state.as_ref()));
        let about_app = (self.local_bar == LocalBar::AboutApp).then(about_app_text);
        let help = (self.local_bar == LocalBar::Help).then(help_text);
        let service_details = (self.local_bar == LocalBar::ServiceDetails).then(|| {
            let mut text = service_details_text(
                &self.shell,
                self.list_cursor,
                unix_millis(SystemTime::now()) * 1000,
            );
            if let Some(feedback) = self.service_log_copy_feedback {
                text.push_str(&format!("\n{}", t(feedback.label_key())));
            }
            if let Some(notice) = &self.service_log_export_notice {
                text.push_str(&format!("\n{notice}"));
            }
            text
        });
        let affinity = (self.local_bar == LocalBar::Affinity).then(|| {
            match self.shell.process_affinity_state() {
                ProcessAffinityState::Closed => t("status.waiting_for_snapshot").to_owned(),
                ProcessAffinityState::Loading { last_good, .. } => last_good.as_ref().map_or_else(
                    || t("status.waiting_for_snapshot").to_owned(),
                    affinity_text,
                ),
                ProcessAffinityState::Ready(ready) => affinity_text(ready),
                ProcessAffinityState::Failed {
                    failure, last_good, ..
                } => last_good.as_ref().map_or_else(
                    || format!("{}: {:?}", t("svc.result"), failure),
                    affinity_text,
                ),
            }
        });
        let containers = (self.local_bar == LocalBar::Containers)
            .then(|| health::containers_text(store.containers.as_ref(), units));
        let health_text = (self.local_bar == LocalBar::SystemHealth).then(|| {
            health::health_text(
                self.shell
                    .projection()
                    .storage_health_projection()
                    .map(|(snapshot, _)| snapshot),
                store.sensors.as_ref(),
                snapshot.map_or(&[], |snap| &snap.disks),
                snapshot.and_then(|snap| snap.pressure.as_ref()),
                units,
            )
        });
        let dashboard_timeline = (self.system_section == SystemPageSection::Dashboard)
            .then(|| self.shell.system_timeline_series(self.dashboard_window));
        let dashboard_window = self.dashboard_metric_window();
        let hardware_view = hardware_view::build_for_shell(
            &self.shell,
            self.appearance,
            snapshot,
            units,
            self.system_section == SystemPageSection::Hardware,
        );
        let system_body = match self.system_section {
            SystemPageSection::Hardware => match &hardware_view {
                Some(view) => hardware_view::flatten_hardware_view(view),
                None => t("empty.unavailable_title").to_owned(),
            },
            SystemPageSection::Health => health::health_text(
                self.shell
                    .projection()
                    .storage_health_projection()
                    .map(|(snapshot, _)| snapshot),
                store.sensors.as_ref(),
                snapshot.map_or(&[], |snap| &snap.disks),
                snapshot.and_then(|snap| snap.pressure.as_ref()),
                units,
            ),
            SystemPageSection::Dashboard => {
                dashboard_timeline
                    .as_ref()
                    .map_or_else(String::new, |series| {
                        system::dashboard_text(
                            series,
                            store.processes.as_ref().map(|rows| rows.len()),
                            store.alert_center.active_alerts().len(),
                            &dashboard_window.metrics().collect::<Vec<_>>(),
                        )
                    })
            }
        };
        let settings = (self.local_bar == LocalBar::Settings)
            .then(|| projections::settings_info(&self.shell, &self.config_snapshot));
        let points = self.config_snapshot.graph_data_points;
        let (cpu_tail, mem_tail, gpu_tail, net_tail, disk_tail) = cells::series_tails(
            &timeline.cpu_percent,
            &timeline.memory_percent,
            &self.gpu_history,
            &self.net_history,
            &timeline.disk_mib_per_sec,
            points,
        );
        let device_series =
            devices::selected_device_series(&self.shell, self.selected_device.as_deref(), snapshot);
        let selected_prefix = self
            .selected_device
            .as_deref()
            .and_then(|key| key.split_once(':').map(|(prefix, _)| prefix));
        let device_tail = device_series
            .as_ref()
            .map(|samples| cells::tail_points(samples, points));
        let is_device = |prefix: &str| device_tail.is_some() && selected_prefix == Some(prefix);
        let gpu_eff = if is_device("gpu") {
            device_tail.clone().unwrap_or_default()
        } else {
            gpu_tail.clone()
        };
        let net_eff = if is_device("network") {
            device_tail.clone().unwrap_or_default()
        } else {
            net_tail.clone()
        };
        let disk_eff = if is_device("disk") {
            device_tail.clone().unwrap_or_default()
        } else {
            disk_tail.clone()
        };
        let (lane_primary, lane_secondary) = devices::device_direction_series(
            &self.shell,
            self.selected_device.as_deref(),
            snapshot,
        );
        let lane_tail = |samples: &[f32]| -> Vec<f32> {
            if samples.is_empty() {
                Vec::new()
            } else {
                cells::tail_points(samples, points)
            }
        };
        let disk_read_series = if is_device("disk") {
            lane_tail(&lane_primary)
        } else {
            Vec::new()
        };
        let disk_write_series = if is_device("disk") {
            lane_tail(&lane_secondary)
        } else {
            Vec::new()
        };
        let net_rx_series = if is_device("network") {
            lane_tail(&lane_primary)
        } else {
            Vec::new()
        };
        let net_tx_series = if is_device("network") {
            lane_tail(&lane_secondary)
        } else {
            Vec::new()
        };
        let disk_lane_peak = perf::shared_lane_peak(&disk_read_series, &disk_write_series, None);
        let net_link_ceiling = if self.config_snapshot.network_dynamic_scaling {
            None
        } else {
            snapshot.and_then(|snap| {
                let key = self.selected_device.as_deref()?;
                let net = snap
                    .networks
                    .iter()
                    .find(|net| format!("network:{}", net.device_id) == key)?;
                perf::network_link_speed_graph_max(net)
            })
        };
        let net_lane_peak =
            perf::shared_lane_peak(&net_rx_series, &net_tx_series, net_link_ceiling);
        let swap_series = lane_tail(&series::swap_series(&self.shell));
        let has_swap = snapshot.is_some_and(|snap| {
            snap.memory
                .current_swap_total_bytes()
                .is_some_and(|total| total > 0)
        });
        let per_core_series = series::per_core_series(&self.shell)
            .iter()
            .map(|series| lane_tail(series))
            .collect::<Vec<Vec<f32>>>();
        let (dynamic_primary, dynamic_companion) =
            series::selected_dynamic_series(&self.shell, self.selected_device.as_deref());
        let selected_is_battery = selected_prefix == Some("battery");
        let battery_series = if selected_is_battery {
            lane_tail(&dynamic_primary)
        } else {
            Vec::new()
        };
        let battery_power_series = if selected_is_battery {
            lane_tail(&dynamic_companion)
        } else {
            Vec::new()
        };
        let fan_series = if selected_prefix == Some("fan") {
            lane_tail(&dynamic_primary)
        } else {
            Vec::new()
        };
        let fan_temperature_series = if selected_prefix == Some("fan") {
            lane_tail(&dynamic_companion)
        } else {
            Vec::new()
        };
        let fan_peak = fan_series
            .iter()
            .copied()
            .filter(|value| value.is_finite())
            .fold(1000.0_f32, f32::max);
        let gpu_engine_series =
            series::gpu_engine_series(&self.shell, self.selected_device.as_deref(), snapshot)
                .into_iter()
                .map(|mut lane| {
                    lane.series = lane_tail(&lane.series);
                    lane
                })
                .collect::<Vec<_>>();
        let gpu_memory_series = if is_device("gpu") {
            let device_id = self
                .selected_device
                .as_deref()
                .and_then(|key| key.strip_prefix("gpu:"))
                .unwrap_or_default();
            self.gpu_memory_histories
                .get(device_id)
                .map_or_else(Vec::new, |history| {
                    lane_tail(&history.iter().copied().collect::<Vec<f32>>())
                })
        } else {
            Vec::new()
        };
        let disk_aggregate_series = if is_device("disk") {
            lane_tail(&series::selected_disk_aggregate_series(
                &self.shell,
                self.selected_device.as_deref(),
                snapshot,
            ))
        } else {
            Vec::new()
        };
        let selected_disk = if is_device("disk") {
            let key = self.selected_device.as_deref().unwrap_or_default();
            snapshot.and_then(|snap| {
                snap.disks
                    .iter()
                    .find(|disk| format!("disk:{}", disk.device_id) == key)
            })
        } else {
            None
        };
        let disk_partition_lines =
            selected_disk.map_or_else(Vec::new, |disk| perf::partition_lines(disk, units));
        let disk_usage_lines = selected_disk.map_or_else(Vec::new, |disk| {
            perf::directory_usage_lines(store.directory_usage.as_ref(), disk, units)
        });
        let (disk_usage_mounts, disk_usage_scanning, disk_usage_entries) = selected_disk
            .map_or_else(
                || (Vec::new(), false, Vec::new()),
                |disk| perf::directory_usage_controls(store.directory_usage.as_ref(), disk),
            );
        let smart_visible = selected_disk.is_some_and(smart_section_visible);
        let smart_details = (self.local_bar == LocalBar::SmartDetails)
            .then(|| selected_disk.and_then(perf::smart_details_text))
            .flatten();
        let startup_visible = startup::filtered_startup_entries(
            &self.shell,
            self.startup_filter,
            &self.startup_query,
        );
        let (startup_boot_lines, startup_boot_total_ms, startup_boot_segments) =
            startup::startup_boot_timeline(
                store.startup_boot_evidence.as_ref(),
                self.startup_boot_baseline.as_ref(),
            );
        let (sessions_source_notice, sessions_source_retryable) =
            users::sessions_source_notice(store.sessions_source.as_deref().unwrap_or(&[]));
        let log_feed = self.shell.service_log.as_ref().map(|open| &open.feed);
        let hover_texts = devices::hover_texts(devices::HoverTextsInput {
            hover: self.chart_hover,
            cpu: &cpu_tail,
            memory: &mem_tail,
            gpu: &gpu_eff,
            network: &net_eff,
            disk: &disk_eff,
            disk_read: &disk_read_series,
            disk_write: &disk_write_series,
            net_rx: &net_rx_series,
            net_tx: &net_tx_series,
            swap: &swap_series,
            battery: &battery_series,
            battery_power: &battery_power_series,
            fan_rpm: &fan_series,
            fan_temp: &fan_temperature_series,
            network_is_device: is_device("network"),
            disk_is_device: is_device("disk"),
            units,
        });
        ViewModel {
            status,
            error: None,
            page: match self.shell.page() {
                AppPage::Applications => PageKind::Applications,
                AppPage::Performance => PageKind::Performance,
                AppPage::System => PageKind::System,
                AppPage::Services => PageKind::Services,
                AppPage::Startup => PageKind::Startup,
                AppPage::Users => PageKind::Users,
                AppPage::AppHistory => PageKind::AppHistory,
            },
            services: service_rows(&self.shell, self.service_filter),
            service_filter: self.service_filter.id_str().to_owned(),
            service_log_level_label: log_level_label(
                log_feed.map_or(ServiceLogLevelFilter::All, |feed| feed.level),
            )
            .to_owned(),
            service_log_time_label: log_time_label(
                log_feed.map_or(ServiceLogTimeFilter::All, |feed| feed.time),
            )
            .to_owned(),
            service_log_paused: log_feed.is_some_and(|feed| feed.paused),
            service_log_follow: log_feed.is_some_and(|feed| feed.follow),
            service_log_copy_feedback: self
                .service_log_copy_feedback
                .map(|feedback| t(feedback.label_key()).to_owned()),
            service_log_export_notice: self.service_log_export_notice.clone(),
            snapshot_export_notice: self.snapshot_export_notice.clone(),
            startup: startup::startup_rows(&startup_visible),
            startup_filter: self.startup_filter.key().to_owned(),
            startup_source_notice: startup::startup_source_detail(
                store.startup_source.as_deref().unwrap_or(&[]),
            ),
            startup_source_retryable: startup::startup_source_retryable(
                store.startup_source.as_deref().unwrap_or(&[]),
            ),
            startup_boot_lines,
            startup_boot_total_ms,
            startup_boot_segments,
            sessions: users::session_rows(&self.shell),
            sessions_source_notice,
            sessions_source_retryable,
            session_status_line: users::session_status_line(&self.shell, self.list_cursor),
            system_section: system::section_token(self.system_section).to_owned(),
            system_body,
            hardware_view,
            dashboard_window: self.dashboard_window.id().to_owned(),
            dashboard_coverage: dashboard_timeline
                .as_ref()
                .map_or_else(String::new, |series| {
                    t("dashboard.coverage").replace(
                        "{minutes}",
                        &format!("{:.1}", series.covered_ms as f64 / 60_000.0),
                    )
                }),
            dashboard_cpu_series: dashboard_timeline
                .as_ref()
                .map_or_else(Vec::new, |series| lane_tail(&series.cpu_percent)),
            dashboard_memory_series: dashboard_timeline
                .as_ref()
                .map_or_else(Vec::new, |series| lane_tail(&series.memory_percent)),
            dashboard_disk_series: dashboard_timeline
                .as_ref()
                .map_or_else(Vec::new, |series| lane_tail(&series.disk_mib_per_sec)),
            dashboard_network_series: dashboard_timeline
                .as_ref()
                .map_or_else(Vec::new, |series| lane_tail(&series.network_mib_per_sec)),
            dashboard_visible_metrics: dashboard_window
                .metrics()
                .map(|metric| metric.id().to_owned())
                .collect(),
            dashboard_can_page_previous: dashboard_window.can_page_previous(),
            dashboard_can_page_next: dashboard_window.can_page_next(),
            dashboard_selection_metric: self.dashboard_selection.metric.id().to_owned(),
            dashboard_selection_latest: self.dashboard_selection.statistic
                == TimelineStatistic::Latest,
            overlay,
            list_cursor: self.list_cursor,
            about,
            history_rows,
            history_status,
            settings,
            theme_key: projections::theme_key(&self.config_snapshot),
            ui_font_size: projections::ui_font_size(&self.config_snapshot),
            density_line_height: projections::density_line_height(&self.config_snapshot),
            motion_token: self.config_snapshot.motion.clone(),
            text_rendering: self.config_snapshot.text_rendering.clone(),
            columns,
            column_toggles: (self.local_bar == LocalBar::Columns)
                .then(|| columns::column_toggles_for(&self.config_snapshot, snapshot)),
            table_width,
            gray_zero_values: self.config_snapshot.gray_zero_values,
            show_cpu: self.config_snapshot.show_cpu,
            show_memory: self.config_snapshot.show_memory,
            show_disks: self.config_snapshot.show_disks,
            show_network: self.config_snapshot.show_network,
            show_gpus: self.config_snapshot.show_gpus,
            sidebar_devices: captions::sidebar_devices(
                snapshot,
                &self.config_snapshot,
                units,
                &self.shell,
                &timeline.cpu_percent,
                &timeline.memory_percent,
                self.sidebar_edit,
            ),
            sidebar_width: self.sidebar_width(),
            selected_device: self.selected_device.clone(),
            sidebar_edit: self.sidebar_edit,
            chart_hover: self.chart_hover,
            containers,
            health: health_text,
            properties,
            alerts,
            alert_rules: (self.local_bar == LocalBar::AlertRules).then(|| {
                alert_rules::alert_rule_rows(store.alert_center.managed_rules())
                    .into_iter()
                    .take(MAX_ROWS)
                    .collect()
            }),
            alert_transfer_feedback: self.alert_transfer_feedback.clone(),
            alert_events: (self.local_bar == LocalBar::Events).then(|| {
                alert_events::event_rows(
                    store.alert_center.event_history(),
                    self.events_filter,
                    &self.shell.process_lifecycle_events(),
                    MAX_ROWS,
                )
            }),
            alert_events_filter: self.events_filter.token().to_owned(),
            alert_events_unread: alert_events::unread_count(
                store.alert_center.event_history(),
                self.events_read_through,
            ),
            saved_views: (self.local_bar == LocalBar::SavedViews)
                .then(|| saved_views::saved_view_rows(&self.saved_views)),
            saved_view_transfer_feedback: self.saved_view_transfer_feedback.map(feedback_text),
            saved_view_notice: self.saved_view_notice.clone(),
            disk_rows,
            device_rows,
            sort_text: {
                let (column, direction) = self.shell.process_sort;
                format!(
                    "{} {}",
                    column.label(),
                    match direction {
                        SortDir::Asc => "↑",
                        SortDir::Desc => "↓",
                    }
                )
            },
            about_app,
            help,
            service_details,
            diagnostic,
            first_run: (self.local_bar == LocalBar::FirstRun)
                .then(|| projections::first_run_text(self.first_run.view())),
            run_task_active: self.local_bar == LocalBar::RunTask,
            run_draft: self.run_draft.clone(),
            run_error: self.run_error.clone(),
            affinity,
            affinity_draft: self.affinity_draft.clone(),
            rows: self
                .shell
                .visible_processes()
                .iter()
                .take(MAX_ROWS)
                .map(|item| {
                    let (cells, zero) = cells::proc_cells(item, units, &self.local_time_rules);
                    ProcRow {
                        pid: item.pid,
                        name: item.name.clone(),
                        cells,
                        zero,
                        spark: sparkline(&item.cpu_history),
                    }
                })
                .collect(),
            selected_pid,
            selected_summary: self.shell.selected_row_summary(),
            search_query: if self.shell.page() == AppPage::Startup {
                self.startup_query.clone()
            } else {
                match self.shell.search_slot() {
                    SearchSlot::Applications => self.shell.query.clone(),
                    SearchSlot::Services => self.shell.services_query.clone(),
                }
            },
            search_active: self.shell.search_active(),
            proc_status_filter: self.shell.process_status_filter.key().to_owned(),
            proc_action_feedback: self.proc_action_feedback.clone(),
            selected_detail: cells::selected_detail_text(
                store.processes.as_ref().map(|rows| rows.as_slice()),
                selected_pid,
            ),
            cpu_spark: sparkline(&timeline.cpu_percent),
            mem_spark: sparkline(&timeline.memory_percent),
            cpu_series: cpu_tail.clone(),
            mem_series: mem_tail.clone(),
            chart_dialog: self.chart.map(|kind| {
                projections::chart_dialog_info(
                    kind,
                    &cpu_tail,
                    &mem_tail,
                    &gpu_eff,
                    &net_eff,
                    &disk_eff,
                    if is_device("disk") { 100.0 } else { 0.0 },
                )
            }),
            gpu_series: gpu_eff,
            gpu_memory_series,
            net_series: net_eff,
            disk_series: disk_eff,
            disk_read_series,
            disk_write_series,
            net_rx_series,
            net_tx_series,
            disk_lane_peak,
            net_lane_peak,
            swap_series,
            has_swap,
            per_core_series,
            battery_series,
            battery_power_series,
            fan_series,
            fan_temperature_series,
            fan_peak,
            gpu_engine_series,
            disk_aggregate_series,
            disk_partition_lines,
            disk_usage_lines,
            disk_usage_mounts,
            disk_usage_scanning,
            disk_usage_entries,
            smart_details,
            smart_visible,
            perf_detail: perf::perf_detail(
                &self.shell,
                snapshot,
                self.selected_device.as_deref(),
                units,
            ),
            hover_texts,
            disk_peak100: is_device("disk"),
            total_processes: store.processes.as_ref().map(|rows| rows.len()),
            uninterruptible_summary: uninterruptible_process_summary(
                store.processes.as_ref().map(|rows| rows.as_slice()),
            ),
            cpu_percent: snapshot.and_then(|s| s.cpu.current_global_usage_pct()),
            mem_used_percent,
            uptime_secs: snapshot.map(|s| s.uptime_secs),
        }
    }
}
