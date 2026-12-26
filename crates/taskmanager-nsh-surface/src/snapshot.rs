//! Text viewport shared by the interactive NSH terminal and both products'
//! headless demo snapshots. Rows and pointer targets are planned together
//! from one projection. Neither path starts a collector or a window.

pub(crate) mod cells;
mod inventory;
mod pages;
mod processes;
mod replay;
mod resource_limits;
mod service_inspector;
mod services;
mod smart;

use taskmanager_application::i18n::{process_details_section_label, t};
use taskmanager_assets::product::NAME;
use unicode_width::UnicodeWidthStr;
use zhuge_ui_core::row_page::RowPage;

use crate::bridge::chart_cards::ChartRow;
use crate::bridge::{
    AlertEventRow, PageKind, Session, SessionStatus, SystemRow, ViewModel, lifecycle_trace_text,
};
use crate::ui::app_history::record_text;
use crate::ui::performance::directory_usage::DirectoryUsageRow;
use crate::ui::performance::gpu_composition::GpuVramRow;
use crate::ui::performance::replay::ReplayCell;
use crate::ui::performance::smart::SmartRow;
use crate::ui::service_inspector::ServiceInspectorRow;
use crate::ui::startup_boot::{BootRow, cell_boot_rows};

use crate::ui::{navigation::caption, review::cell_review, search::search_label, status::notice};
use cells::{clip, wrap};

/// One painted line. A target is a *local* index into the same frame's
/// rows, services, startup, sessions or sidebar_devices.
/// It is not a process identity or a durable control target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameRow {
    pub text: String,
    pub target: Option<usize>,
    /// Scrollable visual line, not a pinned heading, control or row.
    pub document: bool,
    /// A chart from the shared UI at this exact document position. Plain
    /// snapshots still consume its text; NSH mounts the card node instead.
    pub chart: Option<ChartRow>,
    /// Shared System fact/control/plot occupying this visual line.
    pub system: Option<SystemRow>,
    /// A control, fact or chart from the read-only Performance scene.
    pub replay: Option<ReplayCell>,
    /// Measured startup evidence at this document position.
    pub boot: Option<BootRow>,
    /// A read-only service fact, source notice, or log entry.
    pub service: Option<ServiceInspectorRow>,
    /// One shared read-only SMART control or evidence row.
    pub smart: Option<SmartRow>,
    /// A row of the shared GPU VRAM composition card.
    pub gpu_vram: Option<GpuVramRow>,
    /// One actionable shared directory-usage control row.
    pub directory: Option<DirectoryUsageRow>,
}

/// Headless CLI renderer. A fresh fixture prevents navigation or live
/// host state from leaking into the evidence.
#[must_use]
pub fn snapshot_text(width: u16, height: u16) -> String {
    frame_text(&Session::demo().view_model(), width, height)
}

/// Standalone frame, including the query normally shown by the terminal's
/// own input field. No right/bottom padding, escape codes or trailing LF.
#[must_use]
pub fn frame_text(model: &ViewModel, width: u16, height: u16) -> String {
    render(model, width, height, 0, FrameMode::Snapshot)
        .0
        .into_iter()
        .map(|row| row.text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// First viewport of a complete cell document.
#[must_use]
pub fn frame_rows(model: &ViewModel, width: u16, height: u16) -> Vec<FrameRow> {
    frame_rows_at(model, width, height, 0).0
}

/// Page a detail document in visual lines. Return the clamped offset so
/// that Page Up works immediately after repeated Page Down at the end.
/// Regular lists follow their selection and always return offset zero.
#[must_use]
pub fn frame_rows_at(
    model: &ViewModel,
    width: u16,
    height: u16,
    line_offset: usize,
) -> (Vec<FrameRow>, usize) {
    render(model, width, height, line_offset, FrameMode::Document)
}

/// Rows inside the active page slot. The interactive host mounts the real
/// NSH heading, status, search and confirmation around that slot itself.
#[must_use]
pub fn body_rows_at(
    model: &ViewModel,
    width: u16,
    height: u16,
    line_offset: usize,
) -> (Vec<FrameRow>, usize) {
    render(model, width, height, line_offset, FrameMode::Content)
}

/// The terminal may accept an explicit confirmation only when the
/// complete frozen prompt and both action labels fit the body it paints.
#[must_use]
pub fn confirmation_fits(model: &ViewModel, width: u16, height: u16) -> bool {
    model
        .overlay
        .as_ref()
        .and_then(|prompt| cell_review(prompt, width.into(), height.into()))
        .is_some()
}

fn confirmation(model: &ViewModel, width: usize, height: usize) -> Option<Vec<FrameRow>> {
    let review = cell_review(model.overlay.as_ref()?, width, height)?;
    Some(
        review
            .title
            .into_iter()
            .chain(review.body)
            .chain([format!("{} {}", review.cancel, review.confirm)])
            .map(|text| FrameRow {
                text,
                target: None,
                document: false,
                chart: None,
                system: None,
                replay: None,
                boot: None,
                service: None,
                smart: None,
                gpu_vram: None,
                directory: None,
            })
            .collect(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameMode {
    Snapshot,
    Document,
    Content,
}

fn render(
    model: &ViewModel,
    width: u16,
    height: u16,
    offset: usize,
    mode: FrameMode,
) -> (Vec<FrameRow>, usize) {
    if width == 0 || height == 0 {
        return (Vec::new(), 0);
    }
    let mut frame = Frame {
        width: width.into(),
        height: height.into(),
        rows: Vec::new(),
        offset: 0,
    };
    if model.overlay.is_some() {
        if mode == FrameMode::Content {
            return (Vec::new(), 0);
        }
        // A pending action owns the whole hit map, including on resize.
        if let Some(rows) = confirmation(model, frame.width, frame.height) {
            return (rows, 0);
        }
        frame.line(t("empty.terminal_too_small"));
        frame.line(t("common.cancel"));
    } else if model.status == SessionStatus::Failed {
        frame.document(
            model
                .error
                .as_deref()
                .unwrap_or(t("empty.unavailable_title")),
            0,
        );
    } else {
        if mode != FrameMode::Content && model.resource_limits.is_none() {
            frame.title(model);
        }
        if let Some(properties) = &model.properties {
            // A viewport paints the active section on both hosts. The
            // separate diagnostic text can enumerate every bounded facet,
            // but must never manufacture off-screen rows in a short panel.
            let section = properties.section_selected;
            if frame.remaining() >= 2 {
                frame.line(format!(
                    "{} · {}",
                    properties.title,
                    process_details_section_label(section)
                ));
            }
            frame.document(properties.section(section), offset);
        } else if let Some(limits) = &model.resource_limits {
            frame.resource_limits(limits, offset);
        } else if let Some(events) = &model.event_center {
            // The interactive hosts mount ui::events. Only noninteractive
            // reports consume this textual projection.
            if mode == FrameMode::Content {
                return (Vec::new(), 0);
            }
            frame.line(t("events.title"));
            let mut rows = vec![events.unread_text(), t("events.alert_history").to_owned()];
            if events.alerts.is_empty() {
                rows.push(t("events.empty").to_owned());
            } else {
                rows.extend(events.alerts.iter().map(AlertEventRow::text));
            }
            if !events.trace.is_empty() {
                rows.push(t("events.process_activity").to_owned());
                rows.extend(events.trace.iter().map(lifecycle_trace_text));
            }
            frame.document(&rows.join("\n"), offset);
        } else if let Some(details) = &model.service_details {
            frame.service_inspector(details, offset, mode != FrameMode::Content);
        } else if let Some(details) = &model.smart_details {
            frame.smart_details(details, offset);
        } else if model.startup_boot_open() {
            frame.startup_boot(model, offset);
        } else {
            if mode == FrameMode::Snapshot
                && (model.search_active || !model.search_query.is_empty())
                && let Some(label) = search_label(model.page)
            {
                frame.line(format!("{} {}", t(label), model.search_query));
            }
            match model.page {
                PageKind::Applications => frame.processes(model),
                PageKind::Performance => frame.performance(model, offset),
                PageKind::System => frame.system(model, offset),
                PageKind::Services => frame.services(model),
                PageKind::Startup | PageKind::Users => frame.inventory(model),
                PageKind::AppHistory => {
                    let history = &model.history;
                    if let Some(note) = &history.notice {
                        frame.document(note, 0);
                    }
                    if !history.rows.is_empty() {
                        let rows = history.rows.iter().map(record_text).collect::<Vec<_>>();
                        frame.document(&rows.join("\n"), offset);
                    }
                }
                PageKind::Other => frame.line(t("empty.unavailable_title")),
            }
        }
    }
    (frame.rows, frame.offset)
}

struct Frame {
    width: usize,
    height: usize,
    rows: Vec<FrameRow>,
    offset: usize,
}

impl Frame {
    fn remaining(&self) -> usize {
        self.height.saturating_sub(self.rows.len())
    }

    fn line(&mut self, line: impl AsRef<str>) {
        self.push(line.as_ref(), None);
    }

    fn push(&mut self, line: &str, target: Option<usize>) {
        if self.remaining() != 0 {
            self.rows.push(FrameRow {
                text: clip(line, self.width).trim_end().to_owned(),
                target,
                document: false,
                chart: None,
                system: None,
                replay: None,
                boot: None,
                service: None,
                smart: None,
                gpu_vram: None,
                directory: None,
            });
        }
    }

    fn title(&mut self, model: &ViewModel) {
        let page = caption(model.page);
        let heading = format!("{NAME} · {page}");
        let note = notice(model).map_or_else(String::new, |n| n.text);
        if note.is_empty() {
            self.line(heading);
        } else if heading.width() + note.width() + 3 <= self.width {
            self.line(format!("{heading}   {note}"));
        } else {
            self.line(format!("{page} · {note}"));
        }
    }

    /// Keep only one viewport, even when an offset lands far beyond a
    /// short document after a refresh or width change.
    fn document(&mut self, text: &str, offset: usize) {
        let width = self.width;
        self.document_lines(
            text.lines()
                .flat_map(|line| wrap(line, width))
                .map(|line| (line, None)),
            offset,
        );
    }

    fn chart_line(&mut self, model: &ViewModel, chart: ChartRow) {
        if self.remaining() != 0 {
            self.rows.push(FrameRow {
                text: chart
                    .resolve(model, self.width)
                    .text()
                    .trim_end()
                    .to_owned(),
                target: None,
                document: false,
                chart: Some(chart),
                system: None,
                replay: None,
                boot: None,
                service: None,
                smart: None,
                gpu_vram: None,
                directory: None,
            });
        }
    }

    fn document_lines(
        &mut self,
        lines: impl Iterator<Item = (String, Option<ChartRow>)>,
        offset: usize,
    ) {
        self.document_rows(
            lines.map(|(text, chart)| FrameRow {
                text: text.trim_end().to_owned(),
                target: None,
                document: true,
                chart,
                system: None,
                replay: None,
                boot: None,
                service: None,
                smart: None,
                gpu_vram: None,
                directory: None,
            }),
            offset,
        );
    }

    fn startup_boot(&mut self, model: &ViewModel, offset: usize) {
        let columns = self.width;
        self.document_rows(
            cell_boot_rows(model, columns)
                .into_iter()
                .map(|row| FrameRow {
                    text: row.cell_text(columns).trim_end().to_owned(),
                    target: None,
                    document: true,
                    chart: None,
                    system: None,
                    replay: None,
                    boot: Some(row),
                    service: None,
                    smart: None,
                    gpu_vram: None,
                    directory: None,
                }),
            offset,
        );
    }

    fn document_rows(&mut self, rows: impl Iterator<Item = FrameRow>, offset: usize) {
        let slots = self.remaining();
        if slots == 0 {
            return;
        }
        let mut tail = std::collections::VecDeque::new();
        let mut seen = 0usize;
        for row in rows.take(offset.saturating_add(slots)) {
            if tail.len() == slots {
                tail.pop_front();
            }
            tail.push_back(row);
            seen += 1;
        }
        self.offset = seen.saturating_sub(slots);
        self.rows.extend(tail);
    }
}

/// Follow the selected row without remapping a stale cursor to another item.
fn viewport(len: usize, selected: Option<usize>, slots: usize) -> std::ops::Range<usize> {
    let focus = selected.filter(|&index| index < len).unwrap_or_default();
    RowPage::reveal_centered(len, slots, focus).page().range()
}

#[cfg(test)]
#[path = "../tests/headless/snapshot_tests.rs"]
mod tests;
