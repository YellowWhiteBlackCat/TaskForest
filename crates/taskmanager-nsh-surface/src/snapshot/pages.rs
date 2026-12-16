//! List, device and System viewports over the bridge's folded text.

use taskmanager_application::i18n::t;
use taskmanager_shell::StartupStatusFilter;
use taskmanager_shell::presentation::MISSING_VALUE;
use unicode_width::UnicodeWidthStr;
use zhuge_ui_core::row_page::page_count;

use super::cells::{one_line, padded, wrap};
use super::{Frame, viewport};
use crate::bridge::chart_cards::{ChartId, ChartRow, Lane, PerformanceCharts};
use crate::bridge::{
    PageKind, SYSTEM_SECTIONS, SessionStatus, ViewModel, section_label_key, section_token,
};

impl Frame {
    pub(super) fn list(&mut self, model: &ViewModel) {
        let (rows, empty) = match model.page {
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

        let headline = ChartRow::main(ChartId::Headline);
        let Some(detail) = &model.perf_detail else {
            self.chart_line(model, headline);
            return;
        };
        self.line(format!("{}  {}", detail.title, detail.subtitle));
        self.chart_line(model, headline);
        if let Some(vital) = &detail.vital {
            self.line(vital);
        }
        if let Some(footer) = &detail.footer {
            self.line(footer);
        }
        let mut facts = String::new();
        use std::fmt::Write;
        for stat in &detail.stats {
            let _ = writeln!(
                facts,
                "{}: {}",
                stat.label(),
                stat.value().unwrap_or(MISSING_VALUE)
            );
        }
        for line in model
            .disk_partition_lines
            .iter()
            .chain(&model.disk_usage_lines)
        {
            let _ = writeln!(facts, "{line}");
        }

        let charts = PerformanceCharts::new(model);
        let width = self.width;
        let directions = [Lane::Primary, Lane::Secondary]
            .into_iter()
            .filter_map(|lane| {
                charts
                    .card(ChartId::Headline)
                    .filter(|card| card.is_dual())?;
                Some(ChartRow {
                    card: ChartId::Headline,
                    lane: Some(lane),
                })
            });
        let supporting = charts
            .ids()
            .into_iter()
            .filter(|id| *id != ChartId::Headline)
            .map(ChartRow::main);
        let chart_lines = directions
            .chain(supporting)
            .map(|row| (row.resolve(model, width).text(), Some(row)));
        self.document_lines(
            chart_lines.chain(
                facts
                    .lines()
                    .flat_map(|line| wrap(line, width))
                    .map(|line| (line, None)),
            ),
            offset,
        );
    }
}
