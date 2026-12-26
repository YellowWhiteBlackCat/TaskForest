//! Headings and notices are shared NSH elements. The host chooses which
//! bounded band contains the notice, not how a missing observation is worded.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_assets::product::NAME;
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, SPACE_8};

use super::{ChromeMetrics, navigation::caption};
use crate::bridge::{PageKind, SessionStatus, ViewModel};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub failed: bool,
}

/// The session notice is independent of page-owned empty data.
///
/// A desktop host that floats the notice as a toast does not repeat the
/// same copy in the bottom band: one receipt, one place. The terminal
/// has no floating layer, so it always keeps the band copy.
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

/// The session notice for a host that floats the notice as a toast.
///
/// The toast already shows the feedback receipt where the reader is
/// looking (the top of the window, beside the control that produced it).
/// The band keeps only the session-level part — demo hint, warmup or
/// failure — so the same copy never appears twice on one screen.
#[must_use]
pub fn band_notice(model: &ViewModel) -> Option<Notice> {
    let base = match model.status {
        SessionStatus::Demo => t("demo.no_host_actions").to_owned(),
        SessionStatus::Waiting => model.warmup_hint().to_owned(),
        SessionStatus::Failed => model
            .error
            .clone()
            .unwrap_or_else(|| t("empty.unavailable_title").to_owned()),
        SessionStatus::Ready => String::new(),
    };
    let text = if model.feedback_toast.is_some() || model.feedback_line.is_empty() {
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

/// The page's own status line: the selected target, the control receipt or
/// the reason a control is blocked.
///
/// This belongs in the shared status BAND, not in a content row above the
/// list: a page that spends a line on prose loses a line of table, and the
/// prose is the least important thing on the page.
#[must_use]
pub fn page_status(model: &ViewModel) -> Option<String> {
    match model.page {
        PageKind::Services => model
            .service_controls
            .feedback
            .clone()
            .or_else(|| model.service_controls.notice().map(str::to_owned))
            .or_else(|| {
                model
                    .services
                    .get(model.list_cursor)
                    .map(|row| format!("{} {}", t("hint.selected"), row.title))
            }),
        PageKind::Startup => Some(model.startup_status_line.clone()),
        PageKind::Users => Some(
            model
                .inventory_controls
                .receipt_or_notice()
                .unwrap_or(&model.session_status_line)
                .to_owned(),
        ),
        _ => None,
    }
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

/// The shared status band: the session notice and the page's own status
/// line, on ONE line.
///
/// The page status (the selected target, the control receipt, the reason a
/// control is blocked) used to be a content row above the list. It is the
/// least important thing on the page, so it belongs in the bounded status
/// band where it costs no vertical space in the table.
pub fn status(
    layout: HeadingLayout,
    notice: Memo<Option<Notice>>,
    page_status: Memo<Option<String>>,
) -> impl IntoElement {
    when(
        move || notice.with(Option::is_some) || page_status.with(Option::is_some),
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
            let page_line =
                text(move || page_status.with(|value| value.clone().unwrap_or_default()))
                    .test_id("nsh-page-status")
                    .min_w_0()
                    .text_color(move || theme().muted_foreground);
            match layout {
                HeadingLayout::Points(metrics) => view()
                    .flex_row()
                    .items_center()
                    .gap(move || {
                        px(if page_status.with(Option::is_some) {
                            SPACE_8.0
                        } else {
                            0.0
                        })
                    })
                    .min_w_0()
                    .child(
                        line.flex_1()
                            .min_w_0()
                            .truncate()
                            .number_of_lines(1)
                            .selectable(true)
                            .text_size(move || metrics.get().status_font),
                    )
                    .child(
                        page_line
                            .flex_shrink_0()
                            .min_w_0()
                            .truncate()
                            .number_of_lines(1)
                            .text_size(move || metrics.get().status_font),
                    ),
                HeadingLayout::Cells(height) => view()
                    .flex_row()
                    .items_center()
                    .gap(move || {
                        px(if page_status.with(Option::is_some) {
                            SPACE_8.0
                        } else {
                            0.0
                        })
                    })
                    .h(height)
                    .flex_shrink_0()
                    .max_w(move || window().width)
                    .min_w_0()
                    .child(line.number_of_lines(1))
                    .child(page_line.number_of_lines(1)),
            }
        },
    )
}
