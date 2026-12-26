//! The floating transient-feedback toast.
//!
//! The old GPUI frontend floated a receipt ("Current window capture queued")
//! over the top-right of the window and let the reader dismiss it. The
//! status band carries the same text, but a band is at the very bottom of
//! the page: the reader who pressed the button is looking at the TOP of
//! the window, where the control lives. A receipt that appears away from
//! the action it answers reads as unrelated.
//!
//! The toast is the shared `FeedbackPresentation` the shell already owns;
//! this component only draws it. Its severity comes from the shared
//! binding (`taskmanager_shell::presentation::feedback`), never from a
//! local re-match, and its lifetime is the notice's own lifecycle: the
//! toast never invents a timer the owner does not have.
//!
//! The terminal has no floating layer: it projects the same notice onto
//! its single status line (ADR-066), so this component is desktop-only
//! and the terminal never mounts it.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::feedback::status_marker;
use zhuge_ui_tokens::StatusKind;

use super::ChromeMetrics;
use crate::ui::primitives::{scaled_extent, surface_card};

/// One transient receipt the toast can show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastReceipt {
    /// The notice's copy.
    pub text: String,
    /// The shared severity the notice carries.
    pub severity: StatusKind,
}

/// The floating toast: the notice's copy, its severity's mark and a
/// dismiss control.
///
/// It floats over the page's top-right corner, so it never consumes a row
/// of the content beneath it: a receipt is the least important thing on
/// the page and must cost it no vertical space.
pub fn toast(
    metrics: Memo<ChromeMetrics>,
    receipt: Memo<Option<ToastReceipt>>,
    on_dismiss: impl Fn() + 'static,
) -> impl IntoElement {
    let dismiss = Rc::new(on_dismiss);
    view()
        .test_id("nsh-toast")
        .absolute()
        .top(px(8.0))
        .right(px(8.0))
        .max_w(move || scaled_extent(Some(metrics), 420.0))
        .z_index(100)
        .child(when(
            move || receipt.with(Option::is_some),
            move || {
                let dismiss = dismiss.clone();
                surface_card()
                    .test_id("nsh-toast-card")
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .px(move || scaled_extent(Some(metrics), 12.0))
                    .py(move || scaled_extent(Some(metrics), 8.0))
                    .child(
                        text(move || {
                            receipt.with(|receipt| {
                                receipt.as_ref().map_or_else(String::new, |receipt| {
                                    let marker = status_marker(receipt.severity).unwrap_or("");
                                    if marker.is_empty() {
                                        receipt.text.clone()
                                    } else {
                                        format!("{marker} {}", receipt.text)
                                    }
                                })
                            })
                        })
                        .test_id("nsh-toast-text")
                        .min_w_0()
                        .truncate()
                        .number_of_lines(1)
                        .text_size(move || metrics.get().caption_font)
                        .text_color(move || theme().foreground),
                    )
                    .child(
                        nsh_base::button()
                            .test_id("nsh-toast-dismiss")
                            .accessibility_label(Some(SharedString::from(t("common.close"))))
                            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                            .on_press(move || dismiss())
                            .child(
                                text("✕")
                                    .text_size(move || metrics.get().caption_font)
                                    .text_color(move || theme().muted_foreground),
                            ),
                    )
            },
        ))
}
