//! One boot report for both NSH hosts. The owner supplies bounded elapsed
//! windows; only plot scale and glyph quantization are host-specific.

use nsh_base::theme;
use nsh_core::SvgPaint;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_theme::tokens::{SPACE_2, SPACE_8};
use unicode_width::UnicodeWidthStr;

use crate::bridge::{BootSegmentView, ViewModel};
use crate::snapshot::cells::{clip, padded, wrap};
use crate::ui::primitives::{FACT_ROW_HEIGHT, FACT_ROW_TEST_ID};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BootRow {
    Note(String),
    Axis {
        total_ms: u64,
    },
    Timing {
        ordinal: usize,
        total_ms: u64,
        segment: BootSegmentView,
    },
}

impl Default for BootRow {
    fn default() -> Self {
        Self::Note(String::new())
    }
}

impl BootRow {
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Note(note) => format!("note:{note}"),
            Self::Axis { .. } => "axis".to_owned(),
            Self::Timing {
                ordinal, segment, ..
            } => format!("timing:{ordinal}:{}", segment.unit),
        }
    }

    pub(crate) fn plain_text(&self) -> String {
        match self {
            Self::Note(note) => note.clone(),
            Self::Axis { total_ms } => format!("0–{total_ms} ms"),
            Self::Timing { segment, .. } => segment.text(),
        }
    }

    #[must_use]
    pub fn cell_text(&self, columns: usize) -> String {
        let (label, track) = cell_budget(columns);
        match self {
            Self::Note(note) => clip(note, columns).into_owned(),
            Self::Axis { total_ms } => {
                let end = format!("{total_ms} ms");
                if track > end.width() {
                    let pad = " ".repeat(track - end.width() - 1);
                    format!("{}  0{pad}{end}", " ".repeat(label))
                } else {
                    clip(&format!("0–{total_ms} ms"), columns).into_owned()
                }
            }
            Self::Timing {
                total_ms, segment, ..
            } => {
                if track == 0 {
                    return clip(&segment.unit, columns).into_owned();
                }
                let trace = cell_track(segment, *total_ms, track);
                let mut line = format!("{}  {trace}", padded(&segment.unit, label, false));
                let detail = segment.timing_label();
                if detail.width() <= columns.saturating_sub(label + track + 4) {
                    line.push_str("  ");
                    line.push_str(&detail);
                }
                line
            }
        }
    }
}

#[must_use]
pub fn boot_rows(model: &ViewModel) -> Vec<BootRow> {
    let Some(evidence) = &model.startup_evidence else {
        return vec![BootRow::Note(t("startup.evidence_unavailable").to_owned())];
    };
    let mut rows = vec![BootRow::Note(evidence.caption())];
    rows.extend(model.startup_boot_title().map(BootRow::Note));
    if let Some(total_ms) = model.startup_boot_total_ms {
        if total_ms > 0 {
            rows.push(BootRow::Axis { total_ms });
        }
        rows.extend(
            model
                .startup_boot_segments
                .iter()
                .enumerate()
                .map(|(ordinal, segment)| BootRow::Timing {
                    ordinal,
                    total_ms,
                    segment: segment.clone(),
                }),
        );
        if model
            .startup_boot_segments
            .iter()
            .all(|segment| segment.comparison.is_none())
        {
            rows.push(BootRow::Note(t("startup.timeline_no_baseline").to_owned()));
        }
    }
    rows.extend(model.startup_boot_lines.iter().cloned().map(BootRow::Note));
    rows
}

impl ViewModel {
    /// Full boot facts in logical order, without viewport limits or ink.
    #[must_use]
    pub fn startup_boot_text(&self) -> Option<String> {
        self.startup_evidence.as_ref()?;
        Some(
            boot_rows(self)
                .iter()
                .map(BootRow::plain_text)
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
}

/// Bounded visual document. On narrow layouts a wrapped continuation
/// retains the complete unit and timing/baseline instead of clipping facts.
#[must_use]
pub(crate) fn cell_boot_rows(model: &ViewModel, columns: usize) -> Vec<BootRow> {
    let (label, track) = cell_budget(columns);
    let mut output = Vec::new();
    for row in boot_rows(model) {
        match &row {
            BootRow::Note(note) => output.extend(wrap(note, columns).map(BootRow::Note)),
            BootRow::Timing { segment, .. } => {
                let (unit_width, detail_width) =
                    (segment.unit.width(), segment.timing_label().width());
                let continuation = (track == 0
                    || label < unit_width
                    || detail_width > columns.saturating_sub(label + track + 4))
                .then(|| segment.text());
                output.push(row);
                if let Some(continuation) = continuation {
                    output.extend(wrap(&continuation, columns).map(BootRow::Note));
                }
            }
            BootRow::Axis { .. } => output.push(row),
        }
    }
    output
}

fn cell_budget(columns: usize) -> (usize, usize) {
    if columns < 24 {
        (columns, 0)
    } else {
        ((columns / 3).min(32), (columns / 3).min(40))
    }
}

fn cell_track(segment: &BootSegmentView, total_ms: u64, columns: usize) -> String {
    if columns == 0 {
        return String::new();
    }
    let width = columns as u128;
    let total = u128::from(total_ms.max(1));
    let start =
        ((u128::from(segment.start_ms.min(total_ms)) * width / total) as usize).min(columns - 1);
    let end = ((u128::from(segment.end_ms.min(total_ms)) * width).div_ceil(total) as usize)
        .max(start.saturating_add(1))
        .min(columns);
    (0..columns)
        .map(|index| {
            if index == start && segment.duration_ms.is_none() {
                '?'
            } else if index == start && segment.duration_ms == Some(0) {
                '│'
            } else if (start..end).contains(&index) {
                '━'
            } else {
                '·'
            }
        })
        .collect()
}

fn point_track(segment: &BootSegmentView, total_ms: u64, width: f32) -> Painter {
    if width <= 0.0 || !width.is_finite() {
        return Painter::new();
    }
    let fraction = |ms: u64| ms.min(total_ms) as f32 / total_ms.max(1) as f32;
    let start = width * fraction(segment.start_ms);
    let end = width * fraction(segment.end_ms);
    let mark = SPACE_2.0.min(width);
    let extent = (end - start).max(mark).min(width);
    let x = start.min(width - extent);
    let height = SPACE_8.0;
    let painter = Painter::new().fill_style_from_view(SvgPaint::CurrentColor);
    if segment.duration_ms.is_none() {
        painter.fill_rect(x, (height - SPACE_2.0) / 2.0, extent, SPACE_2.0)
    } else {
        painter.fill_rect(x, 0.0, extent, height)
    }
}

/// The desktop mounts the same logical rows as the terminal, with a
/// responsive lane instead of character cells on the shared time axis.
pub fn desktop_boot_rows(model: Signal<ViewModel>) -> impl IntoElement {
    view()
        .test_id("nsh-startup-waterfall")
        .flex_col()
        .min_w_0()
        .w_full()
        .gap_2()
        .child(each(
            move || model.with(boot_rows),
            BootRow::key,
            |row: ReadSignal<BootRow>, _: ReadSignal<usize>| {
                dynamic(move || Some(desktop_row(row.get())))
            },
        ))
}

fn desktop_row(row: BootRow) -> AnyElement {
    match row {
        BootRow::Note(note) => text(note)
            .text_color(move || theme().muted_foreground)
            .into_element(),
        BootRow::Axis { total_ms } => view()
            .flex_row()
            .w_full()
            .min_w_0()
            .justify_between()
            .child(text("0").text_color(move || theme().muted_foreground))
            .child(text(format!("{total_ms} ms")).text_color(move || theme().muted_foreground))
            .into_element(),
        BootRow::Timing {
            ordinal,
            total_ms,
            segment,
        } => {
            let measured = segment.duration_ms.is_some();
            let readout = segment.timing_label();
            let label = segment.unit.clone();
            let width = signal(0.0f32);
            let plot = canvas(move || point_track(&segment, total_ms, width.get()))
                .test_id(&format!("nsh-boot-track-{ordinal}"))
                .h(px(SPACE_8.0))
                .min_w_0()
                .w_full()
                .bg(move || theme().muted)
                .text_color(move || {
                    if measured {
                        theme().chart_1
                    } else {
                        theme().muted_foreground
                    }
                })
                .on_layout(move |frame: &Bounds<Points>| {
                    let measured = frame.size.width.0;
                    if width.get_untracked() != measured {
                        width.set(measured);
                    }
                });
            view()
                .flex_col()
                .min_w_0()
                .w_full()
                .child(
                    view()
                        .test_id(FACT_ROW_TEST_ID)
                        .h(px(FACT_ROW_HEIGHT))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .min_w_0()
                        .gap_1()
                        .child(
                            text(label)
                                .min_w_0()
                                .truncate()
                                .number_of_lines(1)
                                .selectable(true)
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            text(readout)
                                .min_w_0()
                                .truncate()
                                .number_of_lines(1)
                                .selectable(true)
                                .text_color(move || theme().foreground),
                        ),
                )
                .child(plot)
                .into_element()
        }
    }
}

/// One actual NSH terminal row; the body owns viewport and scrolling.
pub fn terminal_boot_row(
    row: Memo<BootRow>,
    available_columns: impl Fn() -> usize + 'static,
    row_height: Points,
) -> impl IntoElement {
    text(move || row.with(|line| line.cell_text(available_columns())))
        .test_id("nsh-boot-cell")
        .h(row_height)
        .number_of_lines(1u32)
        .min_w_0()
        .text_color(move || {
            row.with(|line| match line {
                BootRow::Timing { .. } => theme().foreground,
                _ => theme().muted_foreground,
            })
        })
}

#[cfg(test)]
#[path = "../../tests/headless/startup_boot_mounted_tests.rs"]
mod tests;
