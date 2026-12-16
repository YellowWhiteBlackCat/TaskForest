//! List, device and System viewports over the bridge's folded text.

use taskmanager_application::i18n::t;
use taskmanager_shell::StartupStatusFilter;
use taskmanager_shell::presentation::{MISSING_VALUE, observed_precise_percentage};
use unicode_width::UnicodeWidthStr;
use zhuge_ui_core::row_page::page_count;

use super::cells::{one_line, padded};
use super::{Frame, viewport};
use crate::bridge::{
    ChartUnit, PageKind, SYSTEM_SECTIONS, ServiceFilter, SessionStatus, ViewModel,
    section_label_key, section_token,
};

impl Frame {
    pub(super) fn list(&mut self, model: &ViewModel) {
        let (rows, empty) = match model.page {
            PageKind::Services => {
                let filter = ServiceFilter::ALL.into_iter().find(|filter| {
                    *filter != ServiceFilter::All && filter.id_str() == model.service_filter
                });
                if let Some(filter) = filter {
                    self.line(t(filter.label_key()));
                }
                let empty = if filter.is_some() || !model.search_query.is_empty() {
                    t("empty.no_services_match_query")
                } else {
                    t("empty.no_services_reported")
                };
                (&model.services, empty)
            }
            PageKind::Startup => {
                if let Some(notice) = &model.startup_source_notice {
                    self.line(notice);
                }
                if let Some(filter) = StartupStatusFilter::ALL.into_iter().find(|filter| {
                    *filter != StartupStatusFilter::All && filter.key() == model.startup_filter
                }) {
                    self.line(filter.label());
                }
                (&model.startup, t("empty.no_startup_reported"))
            }
            PageKind::Users => {
                if let Some(notice) = &model.sessions_source_notice {
                    self.line(notice);
                }
                if self.remaining() >= 2 {
                    self.line(&model.session_status_line);
                }
                (&model.sessions, t("users.no_sessions"))
            }
            PageKind::AppHistory => {
                if let Some(status) = &model.history_status {
                    self.document(status, 0);
                    if model.history_rows.is_empty() {
                        return;
                    }
                }
                (&model.history_rows, t("empty.unavailable_title"))
            }
            _ => return,
        };
        if rows.is_empty() {
            if model.status == SessionStatus::Waiting {
                self.line(t("status.waiting_for_snapshot"));
            } else if model.page == PageKind::Startup
                && (!model.search_query.is_empty() || model.startup_filter != "all")
            {
                self.line(
                    t("empty.no_match")
                        .replace("{noun}", t("tab.startup"))
                        .replace("{query}", &model.search_query),
                );
            } else {
                self.line(empty);
            }
            return;
        }
        let page = model.list_page;
        if (page.has_previous() || page.has_next()) && self.remaining() > 1 {
            self.line(format!("{}–{}/{}", page.start + 1, page.end(), page.total));
        }
        let title_width = rows
            .iter()
            .map(|row| one_line(&row.title).width())
            .max()
            .unwrap_or_default()
            .min(self.width / 2);
        for index in viewport(rows.len(), Some(model.list_cursor), self.remaining()) {
            let row = &rows[index];
            let marker = if model.list_cursor == index {
                '▸'
            } else {
                ' '
            };
            let title = padded(&row.title, title_width, false);
            self.push(&format!("{marker} {title}  {}", row.detail), Some(index));
        }
        if model.page == PageKind::Startup {
            for line in model.startup_boot_lines.iter().take(self.remaining()) {
                self.line(line);
            }
        }
    }

    pub(super) fn system(&mut self, model: &ViewModel, offset: usize) {
        if let Some(section) = SYSTEM_SECTIONS
            .into_iter()
            .find(|&section| section_token(section) == model.system_section)
        {
            let label = t(section_label_key(section));
            if !model.dashboard_coverage.is_empty() {
                self.line(format!("{label} · {}", model.dashboard_coverage));
            } else {
                self.line(label);
            }
        }
        if let Some(notice) = &model.snapshot_export_notice {
            self.line(notice);
        }
        if model.system_body.is_empty() {
            self.line(t("empty.unavailable_title"));
        } else {
            self.document(&model.system_body, offset);
        }
    }

    pub(super) fn performance(&mut self, model: &ViewModel, offset: usize) {
        let cpu = observed_precise_percentage(model.cpu_percent);
        let mem = observed_precise_percentage(model.mem_used_percent);
        let cpu_label = t("common.cpu");
        let mem_label = t("common.memory");
        let full = format!(
            "{cpu_label} {cpu} {}   {mem_label} {mem} {}",
            model.cpu_spark, model.mem_spark
        );
        if full.width() <= self.width {
            self.line(full);
        } else {
            self.line(format!("{cpu_label} {cpu} · {mem_label} {mem}"));
        }

        let devices = &model.sidebar_devices;
        let selected = model
            .selected_device
            .as_deref()
            .or_else(|| model.perf_detail.as_ref().map(|detail| detail.key.as_str()));
        let active = devices
            .iter()
            .position(|row| Some(row.key.as_str()) == selected);
        // Share the body in device/detail row pairs. An odd last row
        // belongs to navigation so a one-row body still has a hit target.
        let slots = page_count(self.remaining(), 2);
        let title_width = devices
            .iter()
            .map(|row| one_line(&row.title).width())
            .max()
            .unwrap_or_default()
            .min(self.width / 3);
        for index in viewport(devices.len(), active, slots) {
            let device = &devices[index];
            let title = padded(&device.title, title_width, false);
            let marker = if active == Some(index) { '▸' } else { ' ' };
            let (first, second) = if matches!(device.key.as_str(), "cpu" | "memory") {
                (&device.cap2, &device.cap1)
            } else {
                (&device.cap1, &device.cap2)
            };
            self.push(&format!("{marker} {title}  {first}  {second}"), Some(index));
        }

        let Some(detail) = &model.perf_detail else {
            if model.status != SessionStatus::Waiting {
                self.line(t("empty.unavailable_title"));
            }
            return;
        };
        self.line(format!("{}  {}", detail.title, detail.subtitle));
        if let Some(selector) = &model.gpu_metric {
            let metric = selector.selected;
            let value = model.gpu_series.last().map_or_else(
                || MISSING_VALUE.to_owned(),
                |&sample| ChartUnit::gpu(metric).format(sample, model.chart_units),
            );
            self.line(format!("{}: {value}", t(metric.label_key())));
        }
        if let Some(vital) = &detail.vital {
            self.line(vital);
        }
        if let Some(footer) = &detail.footer {
            self.line(footer);
        }
        let mut lines = Vec::new();
        for stat in &detail.stats {
            lines.push(format!(
                "{}: {}",
                stat.label(),
                stat.value().unwrap_or(MISSING_VALUE)
            ));
        }
        for (index, label) in detail.core_labels.iter().enumerate() {
            lines.push(format!("{} {}: {label}", t("common.cores"), index + 1));
        }
        lines.extend(model.disk_partition_lines.iter().cloned());
        lines.extend(model.disk_usage_lines.iter().cloned());
        self.document(&lines.join("\n"), offset);
    }
}
