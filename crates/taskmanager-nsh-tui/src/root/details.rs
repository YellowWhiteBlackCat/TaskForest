//! Process-detail sidebar contents folded from the shared view model.
//!
//! The sidebar never reads OS sources and never invents a value. Row facts
//! come from the shared process projection; facets whose full projection is
//! only attached while the properties inspector is open stay explicitly
//! unavailable here, and environment values are never printed.

use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{ProcRow, ViewModel};
use taskmanager_shell::presentation::MISSING_VALUE;
use unicode_width::UnicodeWidthStr;

/// Fixed outer sidebar width bounds in terminal cells.
const MIN_COLUMNS: u16 = 24;
const MAX_COLUMNS: u16 = 36;

/// The sidebar width in cells for a wide-enough viewport.
#[must_use]
pub(super) fn sidebar_width(total_width: u16) -> u16 {
    (total_width / 4).clamp(MIN_COLUMNS, MAX_COLUMNS)
}

/// Clip a cell string to one line of at most `width` display cells.
#[must_use]
pub(super) fn clip(text: &str, width: u16) -> String {
    let limit = usize::from(width);
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        if ch == '\n' || ch == '\r' {
            break;
        }
        let cell = ch.to_string();
        let cell_width = UnicodeWidthStr::width(cell.as_str());
        if used + cell_width > limit {
            break;
        }
        out.push(ch);
        used += cell_width;
    }
    out
}

/// Pad a cell string to at least `width` display cells without clipping it.
#[must_use]
pub(super) fn pad_to(text: &str, width: u16) -> String {
    let used = UnicodeWidthStr::width(text);
    let target = usize::from(width);
    if used >= target {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + target - used);
    out.push_str(text);
    out.push_str(&" ".repeat(target - used));
    out
}

fn cell<'a>(row: &'a ProcRow, token: &str) -> &'a str {
    row.cells
        .iter()
        .find(|(key, _)| *key == token)
        .map_or(MISSING_VALUE, |(_, value)| value.as_str())
}

/// Sidebar lines for the focused row, already clipped to `width`.
#[must_use]
pub(super) fn sidebar_lines(model: &ViewModel, width: u16) -> Vec<String> {
    let mut out = vec![clip(t("common.details"), width)];
    let Some(row) = model.rows.iter().find(|row| row.focused) else {
        out.push(clip(
            &format!("{} {}", t("hint.selected"), t("proc.unknown_process")),
            width,
        ));
        return out;
    };
    let unavailable = t("proc_insights.unavailable");
    let lines = [
        format!("{} · {}", row.name, row.pid),
        format!("{}: {}", t("proc.pid"), row.pid),
        format!("{}: {}", t("common.status"), cell(row, "Status")),
        format!("{}: {}", t("common.user"), cell(row, "User")),
        format!("{}: {}", t("common.cpu"), cell(row, "CPU")),
        format!("{}: {}", t("common.memory"), cell(row, "Memory")),
        format!("{}: {}", t("proc_insights.threads"), cell(row, "Threads")),
        format!("{}: {}", t("proc.fds"), cell(row, "FDs")),
        format!("{}: {unavailable}", t("system.memory_module")),
        format!("{}: {unavailable}", t("prop.environment")),
        format!("{}: {unavailable}", t("proc_insights.memory_maps")),
    ];
    for line in lines {
        out.push(clip(&line, width));
    }
    if let Some(detail) = &model.selected_detail {
        for line in detail.lines().skip(1) {
            let clipped = clip(line.trim(), width);
            if !clipped.is_empty() && !out.contains(&clipped) {
                out.push(clipped);
            }
        }
    }
    out
}

/// Fold the selected-process detail sidebar into the planned frame rows.
pub(super) fn fold_sidebar(
    lines: &mut Vec<super::Line>,
    model: &ViewModel,
    body_width: u16,
    detail_width: u16,
    body_height: u16,
) {
    let sidebar = sidebar_lines(model, detail_width);
    let height = usize::from(body_height);
    let count = lines.len().max(sidebar.len().min(height));
    for (index, line) in lines.iter_mut().enumerate().take(count) {
        let left = pad_to(&clip(&line.text, body_width), body_width);
        let right = sidebar.get(index).map_or("", String::as_str);
        line.text = format!("{left}│{}", clip(right, detail_width));
    }
    for index in lines.len()..count {
        let left = pad_to("", body_width);
        let right = sidebar.get(index).map_or("", String::as_str);
        lines.push(super::Line {
            index,
            text: format!("{left}│{}", clip(right, detail_width)),
            hit: None,
            chart: None,
            system: None,
            replay: None,
            boot: None,
            service: None,
            smart: None,
            gpu_vram: None,
            directory: None,
            selected: false,
        });
    }
}
