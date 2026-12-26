//! The same confirmation surface and explicit buttons on both hosts.
//! Point geometry reserves the action band and scrolls the explanation.
//! Cell geometry admits the whole frozen review or offers only cancellation.

use std::rc::Rc;

use nsh_base::{ButtonElement, button, theme};
use nsh_core::geometry::px;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, SPACE_8};
use unicode_width::UnicodeWidthStr;

use super::ChromeMetrics;
use crate::bridge::overlay::OverlayInfo;
use crate::snapshot::cells::wrap;
use crate::text::one_line;
use crate::ui::primitives::{paint_card_separation, paint_card_sheen};

#[derive(Clone, Copy)]
pub enum ReviewLayout {
    Points(Memo<ChromeMetrics>),
    Cells {
        columns: Memo<u16>,
        rows: Memo<u16>,
        height: Points,
    },
}

/// The cell review plan is also what the offline snapshot writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CellReview {
    pub title: Vec<String>,
    pub body: Vec<String>,
    pub cancel: String,
    pub confirm: String,
}

pub(crate) fn cell_review(prompt: &OverlayInfo, width: usize, height: usize) -> Option<CellReview> {
    let cancel = format!("[Esc {}]", t("common.cancel"));
    let confirm = format!(
        "[y {} · {}]",
        t("common.confirm"),
        one_line(&prompt.confirm_label)
    );
    if height < 3 || cancel.width() + confirm.width() + 1 > width {
        return None;
    }
    // Reading a giant batch prompt cannot allocate an unbounded frame.
    let lines = |value: &str| {
        value
            .split('\n')
            .flat_map(|line| wrap(line, width))
            .take(height)
            .collect::<Vec<_>>()
    };
    let title = lines(&prompt.title);
    let body = lines(&prompt.body);
    if title.len() + body.len() + 1 > height {
        return None;
    }
    Some(CellReview {
        title,
        body,
        cancel,
        confirm,
    })
}

pub fn confirmation(
    layout: ReviewLayout,
    prompt: Memo<Option<OverlayInfo>>,
    on_confirm: impl Fn() + 'static,
    on_cancel: impl Fn() + 'static,
) -> impl IntoElement {
    let cells = computed(move || {
        let ReviewLayout::Cells { columns, rows, .. } = layout else {
            return None;
        };
        prompt.with(|value| cell_review(value.as_ref()?, columns.get().into(), rows.get().into()))
    });
    let ready = move || match layout {
        ReviewLayout::Points(_) => prompt.with(Option::is_some),
        ReviewLayout::Cells { .. } => cells.with(Option::is_some),
    };
    let invoke = Rc::new(move || {
        if ready() {
            on_confirm();
        }
    });
    let cancel = Rc::new(on_cancel);
    let cancel_small = cancel.clone();
    let mut surface = view()
        .test_id("nsh-confirmation")
        .flex_1()
        .min_h_0()
        .min_w_0();
    if let ReviewLayout::Points(metrics) = layout {
        surface = surface
            .m(move || metrics.get().padding)
            .p(move || metrics.get().padding)
            .gap(px(SPACE_8.0))
            .rounded_lg()
            .style_with(paint_card_sheen)
            .style_with(paint_card_separation);
    }
    surface.child(
        when(ready, move || {
            let invoke = invoke.clone();
            let cancel = cancel.clone();
            let text_for = move |title: bool| match layout {
                ReviewLayout::Points(_) => prompt.with(|value| {
                    value.as_ref().map_or_else(String::new, |p| {
                        if title {
                            p.title.clone()
                        } else {
                            p.body.clone()
                        }
                    })
                }),
                ReviewLayout::Cells { .. } => cells.with(|plan| {
                    plan.as_ref().map_or_else(String::new, |plan| {
                        if title {
                            plan.title.join("\n")
                        } else {
                            plan.body.join("\n")
                        }
                    })
                }),
            };
            if matches!(layout, ReviewLayout::Cells { .. }) {
                let yes = invoke.clone();
                on_key_with(
                    "y",
                    KeyOptions {
                        when: When::NotEditing,
                        ..Default::default()
                    },
                    move |_| yes(),
                );
            }
            let title = text(move || text_for(true))
                .test_id("nsh-confirm-title")
                .text_color(move || theme().foreground);
            let body = text(move || text_for(false))
                .test_id("nsh-confirm-copy")
                .text_color(move || theme().foreground);
            let layout_lines = move |title: bool| {
                cells.with(|plan| {
                    plan.as_ref().map_or(0.0, |plan|
                if title { plan.title.len() } else { plan.body.len() } as f32)
                })
            };
            let (title, body) = match layout {
                ReviewLayout::Points(metrics) => (
                    title
                        .number_of_lines(2)
                        .selectable(true)
                        .text_size(move || metrics.get().section_font)
                        .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16))
                        .into_element(),
                    scroll()
                        .test_id("nsh-confirm-body")
                        .flex_1()
                        .min_h_0()
                        .child(body.selectable(true))
                        .into_element(),
                ),
                ReviewLayout::Cells { height, .. } => (
                    title
                        .h(move || px(layout_lines(true) * height.0))
                        .into_element(),
                    body.h(move || px(layout_lines(false) * height.0))
                        .into_element(),
                ),
            };
            let cancel_button = action(layout, "nsh-cancel", false)
                .on_press(move || cancel())
                .child(
                    text(move || match layout {
                        ReviewLayout::Points(_) => t("common.cancel").to_owned(),
                        ReviewLayout::Cells { .. } => cells.with(|plan| {
                            plan.as_ref().map_or_else(String::new, |p| p.cancel.clone())
                        }),
                    })
                    .text_color(move || theme().foreground),
                );
            let confirm_button = action(layout, "nsh-confirm", true)
                .on_press(move || invoke())
                .child(
                    text(move || match layout {
                        ReviewLayout::Points(_) => prompt.with(|p| {
                            p.as_ref()
                                .map_or_else(String::new, |p| p.confirm_label.clone())
                        }),
                        ReviewLayout::Cells { .. } => cells.with(|plan| {
                            plan.as_ref()
                                .map_or_else(String::new, |p| p.confirm.clone())
                        }),
                    })
                    .text_color(move || theme().destructive),
                );
            let actions = view()
                .flex_row()
                .flex_shrink_0()
                .child(cancel_button)
                .child(confirm_button);
            let actions = match layout {
                ReviewLayout::Points(_) => actions.flex_wrap().gap(px(SPACE_8.0)).justify_end(),
                ReviewLayout::Cells { columns, .. } => actions
                    .items_center()
                    // The exact one-cell separator is part of cell_review's budget.
                    .gap(move || window().width / f32::from(columns.get().max(1))),
            };
            [title, body, actions.into_element()]
        })
        .otherwise(move || {
            let height = match layout {
                ReviewLayout::Cells { height, .. } => height,
                ReviewLayout::Points(_) => Points(0.0),
            };
            let cancel = cancel_small.clone();
            view()
                .child(
                    text(t("empty.terminal_too_small"))
                        .h(height)
                        .number_of_lines(1),
                )
                .child(
                    action(layout, "nsh-cancel", false)
                        .on_press(move || cancel())
                        .child(text(format!("Esc {}", t("common.cancel"))).number_of_lines(1)),
                )
        }),
    )
}

fn action(layout: ReviewLayout, id: &'static str, confirm: bool) -> ButtonElement {
    let control = button().test_id(id).flex_shrink_0();
    match layout {
        ReviewLayout::Points(metrics) => control
            .min_h(move || metrics.get().control)
            .px(px(SPACE_8.0))
            .justify_center()
            .rounded(move || theme().radius)
            .bg(move || theme().background)
            .border_1()
            .border_color(move || {
                if confirm {
                    theme().destructive
                } else {
                    theme().border
                }
            })
            .hover(|s| s.bg(move || theme().muted))
            .focus_visible(|s| s.border_color(move || theme().ring)),
        ReviewLayout::Cells { height, .. } => control.h(height).focusable(false),
    }
}
