//! Text viewport shared by the interactive NSH terminal and both products'
//! headless demo snapshots. Rows and pointer targets are planned together
//! from one projection. Neither path starts a collector or a window.

mod cells;
mod pages;
mod processes;

use taskmanager_application::i18n::t;
use taskmanager_assets::product::NAME;
use unicode_width::UnicodeWidthStr;
use zhuge_ui_core::row_page::RowPage;

use crate::bridge::{PageKind, Session, SessionStatus, ViewModel};

use cells::{clip, one_line, wrap};

/// One painted line. A target is a *local* index into the same frame's
/// rows, services, startup, sessions, history_rows or sidebar_devices.
/// It is not a process identity or a durable control target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameRow {
    pub text: String,
    pub target: Option<usize>,
    /// Scrollable visual line, not a pinned heading, control or row.
    pub document: bool,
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
    render(model, width, height, 0, true)
        .0
        .into_iter()
        .map(|row| row.text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// First viewport of the interactive body, excluding host chrome.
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
    render(model, width, height, line_offset, false)
}

/// The terminal may accept an explicit confirmation only when the
/// complete frozen prompt and both action labels fit the body it paints.
#[must_use]
pub fn confirmation_fits(model: &ViewModel, width: u16, height: u16) -> bool {
    confirmation(model, width.into(), height.into()).is_some()
}

fn confirmation(model: &ViewModel, width: usize, height: usize) -> Option<Vec<FrameRow>> {
    let prompt = model.overlay.as_ref()?;
    let actions = format!(
        "[{}]  [{}]",
        one_line(&prompt.confirm_label),
        t("common.cancel")
    );
    if actions.width() > width || height < 3 {
        return None;
    }
    let mut rows = Vec::new();
    for value in [&prompt.title, &prompt.body] {
        for line in value.split('\n').flat_map(|line| wrap(line, width)) {
            if rows.len() >= height - 1 {
                return None;
            }
            rows.push(FrameRow {
                text: line,
                target: None,
                document: false,
            });
        }
    }
    rows.push(FrameRow {
        text: actions,
        target: None,
        document: false,
    });
    Some(rows)
}

fn render(
    model: &ViewModel,
    width: u16,
    height: u16,
    offset: usize,
    standalone: bool,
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
        frame.title(model);
        if let Some(properties) = &model.properties {
            frame.document(&properties.text(), offset);
        } else if let Some(text) = model.service_details.as_deref() {
            frame.document(text, offset);
        } else {
            if standalone && (model.search_active || !model.search_query.is_empty()) {
                let label = match model.page {
                    PageKind::Applications => Some(t("search.processes")),
                    PageKind::Services => Some(t("search.services")),
                    PageKind::Startup => Some(t("search.startup")),
                    _ => None,
                };
                if let Some(label) = label {
                    frame.line(format!("{label} {}", model.search_query));
                }
            }
            match model.page {
                PageKind::Applications => frame.processes(model),
                PageKind::Performance => frame.performance(model, offset),
                PageKind::System => frame.system(model, offset),
                PageKind::Services | PageKind::Startup | PageKind::Users | PageKind::AppHistory => {
                    frame.list(model);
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
            });
        }
    }

    fn title(&mut self, model: &ViewModel) {
        let page = match model.page {
            PageKind::Applications => t("tab.apps"),
            PageKind::Performance => t("tab.performance"),
            PageKind::System => t("tab.system"),
            PageKind::Services => t("tab.services"),
            PageKind::Startup => t("tab.startup"),
            PageKind::Users => t("tab.users"),
            PageKind::AppHistory => t("tab.apphistory"),
            PageKind::Other => "",
        };
        let heading = format!("{NAME} · {page}");
        let note = match model.status {
            SessionStatus::Demo => t("demo.no_host_actions"),
            SessionStatus::Waiting => model.warmup_hint(),
            _ => "",
        };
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
        let slots = self.remaining();
        if slots == 0 {
            return;
        }
        let mut tail = std::collections::VecDeque::new();
        let mut seen = 0usize;
        for line in text
            .lines()
            .flat_map(|line| wrap(line, self.width))
            .take(offset.saturating_add(slots))
        {
            if tail.len() == slots {
                tail.pop_front();
            }
            tail.push_back(line);
            seen += 1;
        }
        self.offset = seen.saturating_sub(slots);
        self.rows.extend(tail.into_iter().map(|line| FrameRow {
            text: line.trim_end().to_owned(),
            target: None,
            document: true,
        }));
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
