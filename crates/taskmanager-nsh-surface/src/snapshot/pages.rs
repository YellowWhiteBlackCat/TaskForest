//! List, device and System viewports over the bridge's folded text.

use taskmanager_shell::presentation::MISSING_VALUE;
use unicode_width::UnicodeWidthStr;
use zhuge_ui_core::row_page::page_count;

use super::cells::{clip, one_line, padded, wrap};
use super::{Frame, FrameRow, viewport};
use crate::bridge::chart_cards::{ChartId, ChartRow, Lane, PerformanceCharts};
use crate::bridge::{SidebarReadingLine, SystemPlan, SystemRow, SystemTone, ViewModel};
use crate::ui::performance::directory_usage::directory_usage_rows;
use crate::ui::performance::gpu_composition::cell_gpu_vram_rows;
use crate::ui::performance::memory_composition::cell_memory_composition_rows;
use crate::ui::system::{cell_rows, screen_text};

impl Frame {
    pub(super) fn system(&mut self, model: &ViewModel, offset: usize) {
        let plan = SystemPlan::build(model);
        let width = self.width;
        let visual = |row, document| FrameRow {
            text: screen_text(model, &row, width).trim_end().to_owned(),
            target: None,
            document,
            chart: None,
            system: Some(row),
            replay: None,
            boot: None,
            service: None,
            smart: None,
            gpu_vram: None,
            directory: None,
        };
        // Preserve one report row at minimum height. Ordinary section
        // controls remain key-accessible when their cell row is omitted.
        let pinned = self.remaining().saturating_sub(1);
        self.rows.extend(
            cell_rows(&plan.navigation, width)
                .into_iter()
                .take(pinned)
                .map(|row| visual(row, false)),
        );
        let notice = model
            .snapshot_export_notice
            .iter()
            .map(|text| SystemRow::Note {
                text: text.clone(),
                tone: SystemTone::Quiet,
            });
        let contents = plan.groups.into_iter().flat_map(|group| {
            group
                .title
                .into_iter()
                .map(|text| SystemRow::Note {
                    text,
                    tone: SystemTone::Normal,
                })
                .chain(group.rows)
        });
        let rows = notice
            .chain(contents)
            .flat_map(|row| cell_rows(&row, width))
            .map(|row| visual(row, true));
        self.document_rows(rows, offset);
    }

    pub(super) fn performance(&mut self, model: &ViewModel, offset: usize) {
        if self.performance_replay(model, offset) {
            return;
        }
        self.smart_entry(model);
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
            // The owner marks which caption carries the reading, so the
            // terminal puts the measurement FIRST — the same fact the
            // desktop rail paints on the reading line.
            let (first, second) = if device.reading_line == SidebarReadingLine::Second {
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
        // A continuation is a detail line of the fact above it. The terminal
        // has no second value column, so it spends NO extra row: the detail
        // joins its fact's line, and the cell document keeps the row count
        // it had before the desktop split the fact.
        let mut line = String::new();
        for stat in &detail.stats {
            if stat.is_continuation() {
                if !line.is_empty() {
                    line.push_str(" · ");
                }
                line.push_str(stat.value().unwrap_or(MISSING_VALUE));
            } else {
                if !line.is_empty() {
                    let _ = writeln!(facts, "{line}");
                }
                line = format!(
                    "{}: {}",
                    stat.label(),
                    stat.value().unwrap_or(MISSING_VALUE)
                );
            }
        }
        if !line.is_empty() {
            let _ = writeln!(facts, "{line}");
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
        let chart_lines = directions.chain(supporting).map(|row| FrameRow {
            text: row.resolve(model, width).text().trim_end().to_owned(),
            target: None,
            document: true,
            chart: Some(row),
            system: None,
            replay: None,
            boot: None,
            service: None,
            smart: None,
            gpu_vram: None,
            directory: None,
        });
        let vram_rows = cell_gpu_vram_rows(model, width)
            .into_iter()
            .map(|row| FrameRow {
                text: row.text().to_owned(),
                target: None,
                document: true,
                chart: None,
                system: None,
                replay: None,
                boot: None,
                service: None,
                smart: None,
                gpu_vram: Some(row),
                directory: None,
            });
        let memory_rows = cell_memory_composition_rows(model, width)
            .into_iter()
            .map(|row| FrameRow {
                text: row.text().to_owned(),
                target: None,
                document: true,
                chart: None,
                system: None,
                replay: None,
                boot: None,
                service: None,
                smart: None,
                gpu_vram: None,
                directory: None,
            });
        let fact_rows = facts
            .lines()
            .flat_map(|line| wrap(line, width))
            .map(|line| FrameRow {
                text: line,
                target: None,
                document: true,
                chart: None,
                system: None,
                replay: None,
                boot: None,
                service: None,
                smart: None,
                gpu_vram: None,
                directory: None,
            });
        let directory_rows = directory_usage_rows(model).into_iter().map(|row| FrameRow {
            text: clip(&row.text(), width).into_owned(),
            target: None,
            document: true,
            chart: None,
            system: None,
            replay: None,
            boot: None,
            service: None,
            smart: None,
            gpu_vram: None,
            directory: Some(row),
        });
        self.document_rows(
            chart_lines
                .chain(memory_rows)
                .chain(vram_rows)
                .chain(fact_rows)
                .chain(directory_rows),
            offset,
        );
    }
}
