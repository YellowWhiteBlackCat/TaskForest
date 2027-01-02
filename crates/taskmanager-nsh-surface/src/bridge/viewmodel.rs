//! View-model assembly: the per-tick projection of shell state into
//! the root's [`super::ViewModel`]. Split from `bridge.rs` (which owns
//! the session lifecycle) by responsibility; field privacy keeps this
//! module inside the bridge subtree.

use std::time::SystemTime;

use taskforest_core::core::config::DeviceVisibilityPreferences;
use taskforest_core::core::time::unix_millis;
use taskmanager_application::AppPage;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::SystemHistoryWindow;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::system_timeline::TimelineStatistic;
use taskmanager_shell::presentation::system_information::groups;
use taskmanager_shell::presentation::trend::{self, TrendSeries};
use taskmanager_shell::presentation::{latest_samples, uninterruptible_process_summary};

use crate::theme_binding::AppearanceBinding;
use crate::ui::toast::ToastReceipt;

use super::SmartLease;
use super::overlay::overlay_info;
use super::perf;
use super::projections::sparkline;
use super::projections::{alerts_data, diagnostic_text, disk_rows_data, service_rows};
use super::properties::unit_prefs;
use super::service_details::catalog;
use super::{LocalBar, MAX_ROWS, PageKind, Session, SessionStatus, ViewModel};
use super::{
    alert_rules, cells, columns, devices, hardware_view, health, projections, series, startup,
    system, users,
};
use crate::bridge::captions;

impl Session {
    /// Project the current shell state into the root's view model.
    #[must_use]
    #[cfg_attr(
        any(unix, windows),
        allow(clippy::too_many_lines, reason = "cross-platform projection boundary")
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
        } else if !self.shell.telemetry_frame_state().is_collecting() {
            SessionStatus::Ready
        } else {
            SessionStatus::Waiting
        };
        let selected = self.focused_process();
        let process_page = self.process_page();
        let timeline = self
            .shell
            .system_timeline_series(SystemHistoryWindow::SixtyMinutes);
        let overlay = self
            .signal_review
            .as_ref()
            .map(super::signal_review::SignalReview::prompt)
            .or_else(|| {
                self.shell.pending_confirmation().map(|pending| {
                    overlay_info(pending, store.services.as_deref().unwrap_or_default())
                })
            })
            .or_else(|| self.clear_history_prompt());
        let alert_events_unread = self.alert_unread_count();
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
        let units = unit_prefs(&self.config_snapshot);
        let properties = self.process_properties(units);
        let columns = self.columns();
        let table_width = columns::table_width(&columns);
        let alerts = (self.local_bar == LocalBar::Alerts)
            .then(|| alerts_data(store.alert_center.active_alerts()));
        let disk_rows = disk_rows_data(snapshot.map_or(&[], |snapshot| &snapshot.disks));
        let device_rows = snapshot.map_or_else(Vec::new, projections::device_rows);
        let diagnostic = (self.local_bar == LocalBar::Diagnostic)
            .then(|| diagnostic_text(self.diag_state.as_ref()));
        let service_details = self.service_details_view(unix_millis(SystemTime::now()) * 1000);
        let affinity = self.affinity_view();
        let resource_limits = self.resource_limits_view();
        let containers = (self.local_bar == LocalBar::Containers)
            .then(|| health::containers_text(store.containers.as_ref(), units));
        let feedback_toast = self
            .shell
            .feedback_presentation()
            .map(|feedback| ToastReceipt {
                text: feedback.text().to_owned(),
                severity: feedback.status_kind(),
            });
        let container_surface = (self.local_bar == LocalBar::Containers)
            .then(|| health::containers_surface(store.containers.as_ref(), units));
        let health_active = self.system_section == SystemPageSection::Health
            || self.local_bar == LocalBar::SystemHealth;
        let system_health = if health_active {
            health::health_groups(&self.shell, units, self.selected_device.as_deref())
        } else {
            Vec::new()
        };
        let health_text =
            (self.local_bar == LocalBar::SystemHealth).then(|| health::health_text(&system_health));
        let dashboard =
            (self.system_section == SystemPageSection::Dashboard).then(|| self.dashboard_view());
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
            SystemPageSection::Health => health::health_text(&system_health),
            SystemPageSection::Dashboard => dashboard
                .as_ref()
                .map_or_else(String::new, system::DashboardView::text),
        };
        let settings = (self.local_bar == LocalBar::Settings).then(|| {
            super::settings_axes::settings_info(
                &self.shell,
                &self.config_snapshot,
                self.first_run.view().info.is_some(),
            )
        });
        let history = &self.shell.history;
        let chart_capacity = history.capacity();
        let lane_tail = |samples: &[f32]| latest_samples(samples, chart_capacity).to_vec();
        let selected_prefix = self
            .selected_device
            .as_deref()
            .and_then(|key| key.split_once(':').map(|(prefix, _)| prefix));
        let is_device = |prefix: &str| selected_prefix == Some(prefix);
        let (gpu_metric, gpu_eff, gpu_memory_series) = self.gpu_charts();
        let net_eff = if is_device("network") {
            lane_tail(
                &devices::selected_device_series(
                    &self.shell,
                    self.selected_device.as_deref(),
                    snapshot,
                )
                .unwrap_or_default(),
            )
        } else {
            trend::window(history, TrendSeries::NetworkBytesPerSec)
        };
        let disk_eff = if is_device("disk") {
            lane_tail(
                &devices::selected_device_series(
                    &self.shell,
                    self.selected_device.as_deref(),
                    snapshot,
                )
                .unwrap_or_default(),
            )
        } else {
            lane_tail(&timeline.disk_mib_per_sec)
        };
        let (lane_primary, lane_secondary) = devices::device_direction_series(
            &self.shell,
            self.selected_device.as_deref(),
            snapshot,
        );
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
        let net_lane_peak = perf::shared_lane_peak(
            &net_rx_series,
            &net_tx_series,
            if is_device("network") { &net_eff } else { &[] },
            net_link_ceiling,
        );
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
        let disk_aggregate_series = if is_device("disk") {
            lane_tail(&series::selected_disk_aggregate_series(
                &self.shell,
                self.selected_device.as_deref(),
                snapshot,
            ))
        } else {
            Vec::new()
        };
        let disk_lane_peak = perf::shared_lane_peak(
            &disk_read_series,
            &disk_write_series,
            &disk_aggregate_series,
            None,
        );
        let selected_disk = self.selected_storage_disk();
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
        let smart_entry = (self.shell.page() == AppPage::Performance
            && !self.replay_is_presented())
        .then(|| selected_disk.and_then(SmartLease::admit))
        .flatten();
        let smart_details = self.smart_details(snapshot);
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
        let (list_page, list_cursor) = self.list_geometry();
        let start = |page| {
            if self.shell.page() == page {
                list_page.start
            } else {
                0
            }
        };
        let services = service_rows(&self.shell, self.service_filter, start(AppPage::Services));
        let startup = startup::startup_rows(&self.shell, &startup_visible, start(AppPage::Startup));
        let sessions = users::session_rows(&self.shell, start(AppPage::Users));
        let session_index = if self.shell.page() == AppPage::Users {
            list_page.start.saturating_add(list_cursor)
        } else {
            usize::MAX
        };
        let inventory_controls =
            self.inventory_controls(startup.get(list_cursor), sessions.get(list_cursor));
        let startup_status_line = startup::startup_status_line(
            &self.shell,
            startup.get(list_cursor),
            &inventory_controls,
        );
        let session_status_line =
            users::session_status_line(&self.shell, session_index, &inventory_controls);
        let inventory_empty = self.inventory_empty_label(&startup, &sessions);
        let services_empty = services.is_empty().then(|| {
            if store.services.is_none() {
                t("status.waiting_for_snapshot")
            } else if self.service_filter != super::ServiceFilter::All
                || !self.shell.services_query.is_empty()
            {
                t("empty.no_services_match_query")
            } else {
                t("empty.no_services_reported")
            }
        });
        let service_controls = if self.shell.page() == AppPage::Services {
            self.service_controls(services.get(list_cursor))
        } else {
            Default::default()
        };
        let device_visibility = DeviceVisibilityPreferences::from_config(&self.config_snapshot);
        ViewModel {
            local_bar: self.local_bar,
            status,
            warmup: self.warmup_phase(),
            error: None,
            feedback_line: self.shell.feedback_text().to_owned(),
            page: match self.shell.page() {
                AppPage::Applications => PageKind::Applications,
                AppPage::Performance => PageKind::Performance,
                AppPage::System => PageKind::System,
                AppPage::Services => PageKind::Services,
                AppPage::Startup => PageKind::Startup,
                AppPage::Users => PageKind::Users,
                AppPage::AppHistory => PageKind::AppHistory,
            },
            services,
            service_filter: self.service_filter.id_str().to_owned(),
            services_source: catalog::source_notice(
                store.services_source.as_deref().unwrap_or_default(),
            ),
            services_empty,
            service_sort: self.shell.services_sort,
            service_controls,
            snapshot_export_notice: self.snapshot_export_notice.clone(),
            startup,
            inventory_controls,
            inventory_sort: self.inventory_sort(),
            startup_status_line,
            inventory_empty,
            startup_filter: self.startup_filter.key().to_owned(),
            startup_source_notice: startup::startup_source_detail(
                store.startup_source.as_deref().unwrap_or(&[]),
            ),
            startup_source_retryable: startup::startup_source_retryable(
                store.startup_source.as_deref().unwrap_or(&[]),
            ),
            startup_evidence: store
                .startup_boot_evidence
                .as_ref()
                .map(startup::startup_evidence),
            startup_boot_lines,
            startup_boot_total_ms,
            startup_boot_segments,
            sessions,
            sessions_source_notice,
            sessions_source_retryable,
            session_status_line,
            system_section: system::section_token(self.system_section).to_owned(),
            system_body,
            system_health,
            hardware_view,
            dashboard_window: self.dashboard_window.id().to_owned(),
            dashboard_coverage: dashboard
                .as_ref()
                .map_or_else(String::new, |dashboard| dashboard.coverage.clone()),
            dashboard,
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
            list_page,
            list_cursor,
            about,
            history: self.application_history(units),
            snapshot_diff: self.snapshot_diff_view(units),
            leaderboard_evolution: self.leaderboard_evolution_view(units),
            performance_replay: self.performance_replay(),
            settings,
            appearance: AppearanceBinding::from_config(&self.config_snapshot, self.appearance),
            ui_font_size: projections::ui_font_size(&self.config_snapshot),
            density_line_height: projections::density_line_height(&self.config_snapshot),
            motion_token: self.config_snapshot.motion.clone(),
            text_rendering: self.config_snapshot.text_rendering.clone(),
            columns,
            column_toggles: (self.local_bar == LocalBar::Columns)
                .then(|| columns::column_toggles_for(&self.config_snapshot, snapshot)),
            table_width,
            gray_zero_values: self.config_snapshot.gray_zero_values,
            show_cpu: device_visibility.cpu,
            show_memory: device_visibility.memory,
            show_disks: device_visibility.disks,
            show_network: device_visibility.network,
            show_gpus: device_visibility.gpus,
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
            chart_capacity,
            chart_units: units,
            headline_clock: if self.shell.page() == AppPage::Performance {
                self.headline_clock()
            } else {
                Default::default()
            },
            feedback_toast,
            containers,
            container_surface,
            health: health_text,
            properties,
            process_menu: self.process_menu(),
            alerts,
            alert_rules: (self.local_bar == LocalBar::AlertRules).then(|| {
                alert_rules::alert_rule_rows(store.alert_center.managed_rules())
                    .into_iter()
                    .take(MAX_ROWS)
                    .collect()
            }),
            alert_transfer_feedback: self.alert_transfer_feedback.clone(),
            event_center: (self.local_bar == LocalBar::Events)
                .then(|| self.event_document(alert_events_unread)),
            alert_events_unread,
            saved_views: self.saved_views_document(),
            disk_rows,
            device_rows,
            sort_text: columns::sort_text(self.shell.process_sort),
            run_task_availability: self.run_task_availability(),
            repository_available: self.repository_available(),
            service_details,
            diagnostic,
            workbench: (self.local_bar == LocalBar::Workbench).then(|| self.workbench_view()),
            file_occupation: (self.local_bar == LocalBar::FileOccupation)
                .then(|| self.file_occupation_view()),
            port_browser: (self.local_bar == LocalBar::PortBrowser)
                .then(|| self.port_browser_view()),
            first_run: (self.local_bar == LocalBar::FirstRun)
                .then(|| projections::first_run_text(self.first_run.view())),
            run_task_active: self.local_bar == LocalBar::RunTask,
            run_draft: self.run_draft.clone(),
            run_error: self.run_error.clone(),
            affinity,
            resource_limits,
            rows: self.process_rows(process_page, selected, units),
            process_page,
            process_view: self.process_view(),
            selected_pid: selected.map(|item| item.pid),
            selected_summary: if self.shell.page() == AppPage::Applications && selected.is_none() {
                None
            } else {
                self.shell
                    .selected_row_summary()
                    .map(|summary| crate::text::one_line(&summary).into_owned())
            },
            search_query: self.page_query().to_owned(),
            search_active: self.shell.search_active(),
            proc_status_filter: self.shell.process_status_filter.key().to_owned(),
            proc_action_feedback: if self.shell.page() == AppPage::Applications {
                self.shell
                    .process_control_notice()
                    .map(|notice| notice.text().to_owned())
                    .or_else(|| self.proc_action_feedback.clone())
            } else {
                None
            },
            selected_detail: selected.map(|item| cells::selected_detail_text(item, units)),
            cpu_spark: sparkline(&timeline.cpu_percent),
            mem_spark: sparkline(&timeline.memory_percent),
            cpu_series: trend::cpu_usage_percent(history),
            mem_series: trend::memory_usage_percent(history),
            chart_dialog: self.chart_dialog(),
            gpu_metric,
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
            smart_entry,
            smart_details,
            perf_detail: perf::perf_detail(
                &self.shell,
                snapshot,
                self.selected_device.as_deref(),
                units,
            ),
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
