//! Actual shared NSH Event Center. Hosts provide only point/cell geometry
//! and publish typed intents; neither renders a parallel text-only panel.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::{ButtonElement, button, theme};
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskforest_core::core::alerts::AlertSeverity;
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::ProcessLifecycleEvent;
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, SPACE_6, SPACE_8};

use super::ChromeMetrics;
use crate::bridge::{
    AlertEventRow, EventBatch, EventCenterDocument, EventCenterIntent, EventFilter,
    lifecycle_trace_text,
};
use crate::snapshot::cells::wrap;
use crate::ui::primitives::{
    FACT_ROW_HEIGHT, FACT_ROW_TEST_ID, paint_card_separation, paint_card_sheen,
};

#[derive(Clone, Copy)]
pub enum EventLayout {
    Points(Memo<ChromeMetrics>),
    Cells { columns: Memo<u16>, height: Points },
}

type Document = Memo<Option<Arc<EventCenterDocument>>>;

pub fn event_center(
    model: Document,
    layout: EventLayout,
    on_action: impl Fn(EventCenterIntent) + 'static,
) -> impl IntoElement {
    Events {
        model,
        layout,
        send: Rc::new(on_action),
    }
    .list()
}

#[derive(Clone)]
struct Events {
    model: Document,
    layout: EventLayout,
    send: Rc<dyn Fn(EventCenterIntent)>,
}

impl Events {
    fn list(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let layout = self.layout;
        let title = text(t("events.title"))
            .test_id("nsh-events-title")
            .min_w_0()
            .flex_1()
            .truncate()
            .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16));
        let unread = text(move || doc_or(model, EventCenterDocument::unread_text))
            .test_id("nsh-events-unread")
            .number_of_lines(1)
            .min_w_0()
            .text_color(move || theme().muted_foreground);
        let (title, unread) = match layout {
            EventLayout::Points(metrics) => {
                (title.text_size(move || metrics.get().section_font), unread)
            }
            EventLayout::Cells { height, .. } => (title.h(height), unread.h(height)),
        };
        let heading = view().flex_shrink_0().flex_row().items_center().min_w_0();
        let heading = match layout {
            EventLayout::Points(_) => heading.gap(px(SPACE_8.0)),
            EventLayout::Cells { columns, .. } => {
                heading.gap(move || window().width / f32::from(columns.get().max(1)))
            }
        };
        let heading = heading.child(title).child(unread).child(
            self.action("nsh-panel-close", "common.close", EventCenterIntent::Close)
                .flex_shrink_0(),
        );
        let panel = view().test_id("nsh-events").min_w_0().min_h_0().flex_1();
        let scroll = scroll()
            .test_id("nsh-inspector")
            .min_w_0()
            .min_h_0()
            .flex_1()
            .child(self.body());
        match layout {
            EventLayout::Points(metrics) => panel
                .p(move || metrics.get().padding)
                .gap(px(SPACE_8.0))
                .child(heading)
                .child(
                    scroll
                        .p(move || metrics.get().padding)
                        .rounded_lg()
                        .style_with(paint_card_sheen)
                        .style_with(paint_card_separation),
                ),
            EventLayout::Cells { .. } => panel.child(heading).child(scroll),
        }
    }

    fn body(&self) -> View {
        let layout = self.layout;
        let model = self.model;
        self.column()
            .child(self.controls())
            .child(
                self.column()
                    .test_id("nsh-events-alert-history")
                    .role(AccessibilityRole::List)
                    .child(section(layout, "events.alert_history"))
                    .child(when(
                        move || {
                            model.with(|doc| doc.as_ref().is_none_or(|doc| doc.alerts.is_empty()))
                        },
                        move || {
                            copy(layout, move || t("events.empty").to_owned(), true)
                                .test_id("nsh-events-empty")
                        },
                    ))
                    .child(each(
                        move || {
                            model.with(|doc| {
                                doc.as_ref().map_or_else(Vec::new, |doc| doc.alerts.clone())
                            })
                        },
                        |event: &AlertEventRow| event.id,
                        move |row: ReadSignal<AlertEventRow>, _| alert_card(layout, row),
                    )),
            )
            .child(when(
                move || model.with(|doc| doc.as_ref().is_some_and(|doc| !doc.trace.is_empty())),
                move || {
                    view()
                        .test_id("nsh-events-trace")
                        .role(AccessibilityRole::List)
                        .child(section(layout, "events.process_activity"))
                        .child(each(
                            move || {
                                model
                                    .with(|doc| {
                                        doc.as_ref().map_or_else(Vec::new, |doc| doc.trace.clone())
                                    })
                                    .into_iter()
                                    .enumerate()
                                    .collect::<Vec<_>>()
                            },
                            |(index, _)| *index,
                            move |row: ReadSignal<(usize, ProcessLifecycleEvent)>, _| {
                                copy(
                                    layout,
                                    move || row.with(|(_, trace)| lifecycle_trace_text(trace)),
                                    true,
                                )
                            },
                        ))
                },
            ))
    }

    fn column(&self) -> View {
        let view = view().flex_col().min_w_0().flex_shrink_0();
        match self.layout {
            EventLayout::Points(_) => view.gap(px(SPACE_6.0)),
            EventLayout::Cells { .. } => view,
        }
    }

    fn control_line(&self) -> View {
        let line = view()
            .flex_row()
            .min_w_0()
            .flex_wrap()
            .items_center()
            .flex_shrink_0();
        match self.layout {
            EventLayout::Points(_) => line.gap(px(SPACE_6.0)),
            EventLayout::Cells { columns, .. } => {
                line.gap(move || window().width / f32::from(columns.get().max(1)))
            }
        }
    }

    fn controls(&self) -> View {
        let model = self.model;
        let mut line = self.control_line();
        for filter in EventFilter::ALL {
            line = line.child(self.action(
                &format!("nsh-events-filter-{}", filter.token()),
                filter.label_key(),
                EventCenterIntent::Filter(filter),
            ));
        }
        let actions = self.clone();
        let layout = self.layout;
        line.child(each(
            move || {
                model.with(|doc| {
                    doc.as_ref()
                        .and_then(|doc| doc.batch)
                        .into_iter()
                        .collect::<Vec<_>>()
                })
            },
            |batch: &EventBatch| *batch,
            move |item: ReadSignal<EventBatch>, _| {
                let batch = item.get_untracked();
                let mark_read = actions
                    .action(
                        "nsh-events-mark-read",
                        "events.mark_all_read",
                        EventCenterIntent::MarkRead(batch),
                    )
                    .disabled(move || {
                        model.with(|doc| doc.as_ref().is_none_or(|doc| doc.unread == 0))
                    });
                let clear = actions.action(
                    "nsh-events-clear",
                    "common.clear",
                    EventCenterIntent::AskClear(batch),
                );
                [mark_read.into_element(), clear.into_element()]
            },
        ))
        .child(when(
            move || model.with(|doc| doc.as_ref().is_some_and(|doc| doc.changed)),
            move || {
                copy(layout, move || t("events.clear_changed").to_owned(), true)
                    .test_id("nsh-events-changed")
            },
        ))
    }

    fn action(&self, id: &str, key: &'static str, intent: EventCenterIntent) -> ButtonElement {
        let model = self.model;
        let send = self.send.clone();
        let selected = move || match intent {
            EventCenterIntent::Filter(filter) => {
                model.with(|doc| doc.as_ref().is_some_and(|doc| doc.filter == filter))
            }
            _ => false,
        };
        let button = button()
            .test_id(id)
            .min_w_0()
            .selected(selected)
            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
            .on_press(move || send(intent));
        let label = text(move || {
            if selected() {
                format!("▸ {}", t(key))
            } else {
                t(key).to_owned()
            }
        })
        .min_w_0()
        .truncate();
        match self.layout {
            EventLayout::Points(metrics) => button
                .min_h(move || metrics.get().control)
                .px(px(SPACE_8.0))
                .rounded(move || theme().radius)
                .bg(move || {
                    if selected() {
                        theme().secondary
                    } else {
                        theme().background
                    }
                })
                .hover(|s| s.bg(move || theme().muted))
                .child(label),
            EventLayout::Cells { height, .. } => button.h(height).child(
                text(move || {
                    if selected() {
                        format!("▸ [{}]", t(key))
                    } else {
                        format!("[{}]", t(key))
                    }
                })
                .min_w_0()
                .number_of_lines(1),
            ),
        }
    }
}

fn doc_or(model: Document, make: fn(&EventCenterDocument) -> String) -> String {
    model.with(|doc| doc.as_deref().map_or_else(String::new, make))
}

fn section(layout: EventLayout, key: &'static str) -> Text {
    copy(layout, move || t(key).to_owned(), false)
        .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16))
}

fn alert_card(layout: EventLayout, row: ReadSignal<AlertEventRow>) -> View {
    let label = copy(
        layout,
        move || {
            row.with(|row| {
                let prefix = if row.unread { "● " } else { "" };
                format!("{prefix}{} · {}", row.heading, row.severity_text())
            })
        },
        false,
    );
    let detail = copy(
        layout,
        move || row.with(|row| format!("{} · {}", row.details(), row.stamp)),
        true,
    );
    let (label, detail) = match layout {
        EventLayout::Points(_) => (
            label.number_of_lines(1).truncate(),
            detail.number_of_lines(1).truncate(),
        ),
        EventLayout::Cells { .. } => (label, detail),
    };
    let row_shell = match layout {
        EventLayout::Points(_) => view()
            .test_id(FACT_ROW_TEST_ID)
            .h(px(FACT_ROW_HEIGHT))
            .flex_row()
            .items_center()
            .gap_3()
            .min_w_0()
            .child(label.flex_1().min_w_0())
            .child(detail.flex_shrink_0()),
        EventLayout::Cells { .. } => view().min_w_0().child(label).child(detail),
    };
    let card = view()
        .test_id(&format!("nsh-event-{}", row.get_untracked().id.get()))
        .min_w_0()
        .flex_shrink_0()
        .child(row_shell);
    match layout {
        EventLayout::Points(_) => card
            .px(px(SPACE_8.0))
            .border_l(px(2.0))
            .border_color(move || {
                row.with(|row| match row.severity {
                    AlertSeverity::Info => theme().primary,
                    AlertSeverity::Warning => theme().chart_3,
                    AlertSeverity::Critical => theme().destructive,
                })
            })
            .rounded(move || theme().radius)
            .bg(move || theme().background),
        EventLayout::Cells { .. } => card,
    }
}

/// Explicit display-width wrapping is required for the cell backend;
/// graphical wrapping measures the actual host fonts.
fn copy(layout: EventLayout, value: impl Fn() -> String + 'static, quiet: bool) -> Text {
    let body = match layout {
        EventLayout::Points(_) => text(value).selectable(true),
        EventLayout::Cells {
            columns, height, ..
        } => {
            let lines = computed(move || {
                let value = value();
                wrap(&value, usize::from(columns.get().saturating_sub(1).max(1)))
                    .collect::<Vec<_>>()
            });
            text(move || lines.with(|lines| lines.join("\n")))
                .h(move || height * lines.with(|lines| lines.len() as f32))
        }
    };
    body.min_w_0().text_color(move || {
        if quiet {
            theme().muted_foreground
        } else {
            theme().foreground
        }
    })
}
