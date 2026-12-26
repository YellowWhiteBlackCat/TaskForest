//! Services' read-only inspector, shared NSH rows and log controls.
//! Hosts own viewport and clipboard transport, never a second action catalog.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::cell_size;
use nsh_core::prelude::*;
use taskforest_core::core::services::ServiceLogLevel;
use taskmanager_application::i18n::t;
use taskmanager_theme::tokens::FONT_WEIGHT_HEADER;
use unicode_width::UnicodeWidthStr;

use crate::bridge::{
    ServiceDetailsLease, ServiceDetailsView, ServiceLogAction, ServiceLogControl, ServiceLogView,
};
use crate::ui::primitives::{FACT_ROW_HEIGHT, FACT_ROW_TEST_ID, font_weight, surface_card};

type Model = Memo<Option<ServiceDetailsView>>;
type Apply = Rc<dyn Fn(ServiceDetailsLease, ServiceLogAction)>;

#[derive(Clone)]
pub enum ServiceLogLayout {
    Flow,
    Cells {
        available_columns: Rc<dyn Fn() -> usize>,
        row_height: Points,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Ink {
    #[default]
    Normal,
    Muted,
    Warning,
    Error,
}

fn ink(tone: Ink) -> AdaptiveColor {
    match tone {
        Ink::Normal => theme().foreground,
        Ink::Muted => theme().muted_foreground,
        Ink::Warning => theme().chart_4,
        Ink::Error => theme().destructive,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum RowRole {
    #[default]
    Body,
    Heading,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ServiceInspectorRow {
    label: Option<String>,
    value: String,
    ink: Ink,
    role: RowRole,
}

impl ServiceInspectorRow {
    fn line(value: impl Into<String>, ink: Ink) -> Self {
        Self {
            label: None,
            value: value.into(),
            ink,
            role: RowRole::Body,
        }
    }

    fn heading(value: impl Into<String>, ink: Ink) -> Self {
        Self {
            role: RowRole::Heading,
            ..Self::line(value, ink)
        }
    }

    fn fact(label: impl Into<String>, value: impl Into<String>, ink: Ink) -> Self {
        Self {
            label: Some(label.into()),
            value: value.into(),
            ink,
            role: RowRole::Body,
        }
    }

    #[must_use]
    pub fn text(&self) -> String {
        self.label.as_ref().map_or_else(
            || self.value.clone(),
            |label| format!("{label}: {}", self.value),
        )
    }

    #[must_use]
    pub fn key(&self) -> String {
        self.text()
    }

    pub(crate) fn wrapped(&self, text: String) -> Self {
        Self {
            label: None,
            value: text,
            ink: self.ink,
            role: self.role,
        }
    }
}

fn facts(details: &ServiceDetailsView) -> Vec<ServiceInspectorRow> {
    let mut rows = vec![
        ServiceInspectorRow::line(details.caption(), Ink::Normal),
        ServiceInspectorRow::line(t("svc.logs_read_only"), Ink::Muted),
    ];
    for section in &details.sections {
        rows.push(ServiceInspectorRow::heading(section.title, Ink::Normal));
        rows.extend(section.facts.iter().map(|(label, value)| {
            ServiceInspectorRow::fact(label.clone(), value.clone(), Ink::Normal)
        }));
        rows.extend(
            section
                .notice
                .iter()
                .map(|text| ServiceInspectorRow::line(text.clone(), Ink::Muted)),
        );
    }
    rows
}

fn log_rows(logs: &ServiceLogView) -> Vec<ServiceInspectorRow> {
    let mut rows = Vec::new();
    rows.extend(logs.sources.iter().map(|source| {
        ServiceInspectorRow::fact(
            source.label,
            source.text(),
            if source.degraded {
                Ink::Warning
            } else {
                Ink::Muted
            },
        )
    }));
    let status = logs.status_line();
    if !status.is_empty() {
        rows.push(ServiceInspectorRow::line(status, Ink::Muted));
    }
    rows.extend(logs.notice.iter().map(|line| {
        ServiceInspectorRow::line(
            line.clone(),
            if logs.caution {
                Ink::Warning
            } else {
                Ink::Muted
            },
        )
    }));
    if logs.retained {
        rows.push(ServiceInspectorRow::line(
            t("svc.logs_retained"),
            Ink::Warning,
        ));
    }
    rows.extend(logs.rows.iter().map(|line| {
        let style = match line.level {
            ServiceLogLevel::Error => Ink::Error,
            ServiceLogLevel::Warning => Ink::Warning,
            ServiceLogLevel::Debug | ServiceLogLevel::Unknown => Ink::Muted,
            ServiceLogLevel::Info => Ink::Normal,
        };
        ServiceInspectorRow::line(line.text.clone(), style)
    }));
    rows.extend(
        logs.copy_feedback
            .into_iter()
            .map(|text| ServiceInspectorRow::line(text, Ink::Muted)),
    );
    rows.extend(
        logs.export_notice
            .iter()
            .map(|text| ServiceInspectorRow::line(text.clone(), Ink::Muted)),
    );
    rows
}

pub(crate) fn document_rows(
    details: &ServiceDetailsView,
    with_controls: bool,
) -> Vec<ServiceInspectorRow> {
    let mut rows = facts(details);
    rows.push(ServiceInspectorRow::heading(
        details.logs.title,
        Ink::Normal,
    ));
    if with_controls {
        let controls: Vec<_> = details
            .logs
            .controls
            .iter()
            .filter(|item| item.enabled)
            .map(|item| item.label.as_str())
            .collect();
        if !controls.is_empty() {
            rows.push(ServiceInspectorRow::line(controls.join(" · "), Ink::Muted));
        }
    }
    rows.extend(log_rows(&details.logs));
    rows
}

impl ServiceDetailsView {
    /// Text snapshots use the same facts, headings, notices and log order.
    #[must_use]
    pub fn text(&self) -> String {
        document_rows(self, true)
            .iter()
            .map(ServiceInspectorRow::text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Clone, PartialEq, Eq)]
struct BoundControl {
    stamp: ServiceDetailsLease,
    control: ServiceLogControl,
    caption: String,
}

fn planned_controls(details: &ServiceDetailsView, layout: &ServiceLogLayout) -> Vec<BoundControl> {
    let width = match layout {
        ServiceLogLayout::Flow => None,
        ServiceLogLayout::Cells {
            available_columns, ..
        } => Some(available_columns()),
    };
    let controls = &details.logs.controls;
    let named_size: usize = controls
        .iter()
        .map(|item| item.action.shortcut().width() + 1 + item.label.width())
        .sum();
    let compact = width.is_some_and(|columns| {
        named_size.saturating_add(controls.len().saturating_sub(1)) > columns
    });
    let mut used: usize = 0;
    let mut rows = Vec::new();
    for control in controls {
        let caption = if compact {
            control.action.shortcut().to_owned()
        } else if width.is_some() {
            format!("{} {}", control.action.shortcut(), control.label)
        } else {
            control.label.clone()
        };
        used = used
            .saturating_add(caption.width())
            .saturating_add(usize::from(!rows.is_empty()));
        if width.is_some_and(|columns| used > columns) {
            break;
        }
        rows.push(BoundControl {
            stamp: details.lease.clone(),
            control: control.clone(),
            caption,
        });
    }
    rows
}

pub fn service_log_controls(
    model: Model,
    layout: ServiceLogLayout,
    on_action: impl Fn(ServiceDetailsLease, ServiceLogAction) + 'static,
) -> impl IntoElement {
    let apply: Apply = Rc::new(on_action);
    let plans = layout.clone();
    let height = match layout {
        ServiceLogLayout::Flow => None,
        ServiceLogLayout::Cells { row_height, .. } => Some(row_height),
    };
    let row = view()
        .test_id("nsh-service-log-controls")
        .w_full()
        .min_w_0()
        .flex_row()
        .items_center();
    let row = if let Some(height) = height {
        row.h(height)
            .flex_shrink_0()
            .overflow_hidden()
            .gap(cell_size().map_or(Points(0.0), |size| size.width))
    } else {
        row.flex_wrap().gap_2()
    };
    row.child(each(
        move || {
            model.with(|details| {
                details
                    .as_ref()
                    .map_or_else(Vec::new, |doc| planned_controls(doc, &plans))
            })
        },
        |item: &BoundControl| (item.stamp.clone(), item.control.action),
        move |item: ReadSignal<BoundControl>, _: ReadSignal<usize>| {
            let apply = apply.clone();
            let enabled = move || item.with(|item| item.control.enabled);
            let selected = move || item.with(|item| item.control.selected);
            let button = nsh_base::button()
                .test_id(&format!(
                    "nsh-service-log-{}",
                    item.with_untracked(|it| it.control.action.key())
                ))
                .disabled(move || !enabled())
                .selected(selected)
                .accessibility_label(move || {
                    item.with(|item| Some(SharedString::from(item.control.label.clone())))
                })
                .bg(move || {
                    if selected() {
                        theme().secondary
                    } else {
                        theme().card
                    }
                })
                .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                .on_press(move || {
                    let (stamp, action) =
                        item.with_untracked(|item| (item.stamp.clone(), item.control.action));
                    if enabled() {
                        apply(stamp, action);
                    }
                });
            let button = if let Some(height) = height {
                button.h(height).flex_shrink_0()
            } else {
                button.px_2().py_1().rounded(move || theme().radius)
            };
            button.child(
                text(move || item.with(|item| item.caption.clone()))
                    .number_of_lines(1)
                    .text_color(move || {
                        if enabled() {
                            theme().foreground
                        } else {
                            theme().muted_foreground
                        }
                    }),
            )
        },
    ))
}

type Rows = fn(&ServiceDetailsView) -> Vec<ServiceInspectorRow>;

fn flow_rows(model: Model, rows: Rows) -> impl IntoElement {
    each(
        move || {
            model.with(|doc| {
                doc.as_ref()
                    .map_or_else(Vec::new, |d| rows(d).into_iter().enumerate().collect())
            })
        },
        |(ordinal, _): &(usize, ServiceInspectorRow)| *ordinal,
        |row: ReadSignal<(usize, ServiceInspectorRow)>, _: ReadSignal<usize>| {
            dynamic(move || Some(flow_row(row.with(|(_, row)| row.clone()))))
        },
    )
}

fn flow_row(row: ServiceInspectorRow) -> AnyElement {
    let tone = row.ink;
    let heading = row.role == RowRole::Heading;
    let value = text(row.value)
        .min_w_0()
        .truncate()
        .number_of_lines(1)
        .selectable(true)
        .text_color(move || ink(tone))
        .when(heading, |text| {
            text.font_weight(font_weight(FONT_WEIGHT_HEADER))
        });
    if let Some(label) = row.label {
        view()
            .test_id(FACT_ROW_TEST_ID)
            .h(px(FACT_ROW_HEIGHT))
            .flex_row()
            .items_center()
            .gap_3()
            .min_w_0()
            .w_full()
            .child(
                text(label)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .number_of_lines(1)
                    .text_color(move || theme().muted_foreground),
            )
            .child(value.flex_1().flex_grow(2.0))
            .into_element()
    } else {
        view()
            .test_id(FACT_ROW_TEST_ID)
            .h(px(FACT_ROW_HEIGHT))
            .flex_row()
            .items_center()
            .min_w_0()
            .w_full()
            .child(value.flex_1().min_w_0())
            .into_element()
    }
}

pub fn desktop_service_inspector(
    model: Model,
    on_action: impl Fn(ServiceDetailsLease, ServiceLogAction) + 'static,
) -> impl IntoElement {
    surface_card()
        .test_id("nsh-service-details")
        .w_full()
        .p_3()
        .flex_col()
        .min_w_0()
        .gap_3()
        .child(flow_rows(model, facts))
        .child(
            view()
                .test_id("nsh-service-log")
                .flex_col()
                .min_w_0()
                .gap_2()
                .child(
                    text(move || model.with(|doc| doc.as_ref().map_or("", |doc| doc.logs.title)))
                        .font_weight(font_weight(FONT_WEIGHT_HEADER))
                        .text_color(move || theme().foreground),
                )
                .child(service_log_controls(
                    model,
                    ServiceLogLayout::Flow,
                    on_action,
                ))
                .child(flow_rows(model, |doc| log_rows(&doc.logs))),
        )
}

pub fn terminal_service_row(
    row: Memo<ServiceInspectorRow>,
    row_height: Points,
) -> impl IntoElement {
    let heading = row;
    let body = row;
    when(
        move || heading.with(|row| row.role == RowRole::Heading),
        move || terminal_service_text(row, row_height, true),
    )
    .otherwise(move || terminal_service_text(body, row_height, false))
}

fn terminal_service_text(
    row: Memo<ServiceInspectorRow>,
    row_height: Points,
    heading: bool,
) -> impl IntoElement {
    text(move || row.with(ServiceInspectorRow::text))
        .test_id("nsh-service-inspector-cell")
        .h(row_height)
        .min_w_0()
        .number_of_lines(1)
        .text_color(move || row.with(|row| ink(row.ink)))
        .when(heading, |text| {
            text.font_weight(font_weight(FONT_WEIGHT_HEADER))
        })
}

#[cfg(test)]
#[path = "../../tests/headless/service_inspector_mounted_tests.rs"]
mod tests;
