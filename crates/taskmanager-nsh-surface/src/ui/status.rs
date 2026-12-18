//! Headings and notices are shared NSH elements. The host chooses which
//! bounded band contains the notice, not how a missing observation is worded.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_assets::product::NAME;
use taskmanager_theme::tokens::FONT_WEIGHT_HEADER;

use super::{ChromeMetrics, navigation::caption};
use crate::bridge::{PageKind, SessionStatus, ViewModel};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub failed: bool,
}

/// The session notice is independent of page-owned empty data.
#[must_use]
pub fn notice(model: &ViewModel) -> Option<Notice> {
    let base = match model.status {
        SessionStatus::Demo => t("demo.no_host_actions").to_owned(),
        SessionStatus::Waiting => model.warmup_hint().to_owned(),
        SessionStatus::Failed => model
            .error
            .clone()
            .unwrap_or_else(|| t("empty.unavailable_title").to_owned()),
        SessionStatus::Ready => String::new(),
    };
    let text = if model.feedback_line.is_empty() {
        base
    } else if base.is_empty() {
        model.feedback_line.clone()
    } else {
        format!("{base} · {}", model.feedback_line)
    };
    (!text.is_empty()).then_some(Notice {
        text,
        failed: model.status == SessionStatus::Failed,
    })
}

#[derive(Clone, Copy)]
pub enum HeadingLayout {
    Points(Memo<ChromeMetrics>),
    Cells(Points),
}

pub fn heading(
    layout: HeadingLayout,
    page: Memo<PageKind>,
    options_open: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let title = text(move || {
        if options_open() {
            return t("common.actions").to_owned();
        }
        let title = caption(page.get());
        match layout {
            HeadingLayout::Cells(_) if !title.is_empty() => format!("{NAME} · {title}"),
            _ if !title.is_empty() => title.to_owned(),
            _ => NAME.to_owned(),
        }
    })
    .test_id("nsh-page-title")
    .min_w_0()
    .truncate()
    .focusable(false);
    match layout {
        HeadingLayout::Points(metrics) => title
            .flex_shrink(1.0)
            .text_size(move || metrics.get().section_font)
            .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16))
            .text_color(move || theme().foreground),
        HeadingLayout::Cells(height) => title.h(height).flex_1(),
    }
}

pub fn status(layout: HeadingLayout, notice: Memo<Option<Notice>>) -> impl IntoElement {
    when(
        move || notice.with(Option::is_some),
        move || {
            let line = text(move || {
                notice.with(|note| note.as_ref().map_or_else(String::new, |n| n.text.clone()))
            })
            .test_id("nsh-status")
            .min_w_0()
            .text_color(move || {
                if notice.with(|value| value.as_ref().is_some_and(|note| note.failed)) {
                    theme().destructive
                } else {
                    theme().muted_foreground
                }
            });
            match layout {
                HeadingLayout::Points(metrics) => line
                    .number_of_lines(2u32)
                    .selectable(true)
                    .text_size(move || metrics.get().status_font),
                HeadingLayout::Cells(height) => line
                    .h(height)
                    .flex_shrink_0()
                    .max_w(move || window().width)
                    .number_of_lines(1),
            }
        },
    )
}
