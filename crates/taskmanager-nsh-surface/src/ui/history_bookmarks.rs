//! Shared NSH timeline bookmark controls over the replay projection.
//!
//! The bridge owns validation, persistence and seek semantics; this bar only
//! renders the label editor, actionable in-window markers, and typed notices.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::theme;
use nsh_core::element::Composition;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_theme::tokens::FONT_WEIGHT_HEADER;

use crate::bridge::performance_replay::PerformanceReplayView;
use crate::bridge::{HistoryBookmarkRow, PerformanceBookmarkAction};
use crate::ui::primitives::font_weight;

type Model = Memo<Arc<PerformanceReplayView>>;
type Dispatch = Rc<dyn Fn(PerformanceBookmarkAction)>;
type CompositionChanged = Rc<dyn Fn(bool)>;

pub fn bookmark_bar(
    model: Model,
    dispatch: impl Fn(PerformanceBookmarkAction) + 'static,
    on_composition: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let run: Dispatch = Rc::new(dispatch);
    let compose: CompositionChanged = Rc::new(on_composition);
    let cleared = compose.clone();
    let blurred = compose.clone();
    let edit = run.clone();
    let add = run.clone();
    let rows_run = run.clone();
    cleanup(move || cleared(false));

    let can_add = move || model.with(|view| view.bookmark_can_add);
    let notice = move || model.with(|view| view.bookmark_notice.clone().unwrap_or_default());
    let has_notice = move || model.with(|view| view.bookmark_notice.is_some());
    let input = nsh_base::input()
        .test_id("nsh-history-bookmark-label")
        .label(t("history.bookmark.label"))
        .value(move || model.with(|view| view.bookmark_draft.clone()))
        .placeholder(t("history.bookmark.placeholder"))
        .text_color(move || theme().foreground)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border.opacity(0.55))
        .rounded(move || theme().radius)
        .px_2()
        .py_1()
        .min_w_0()
        .on_composition_change(move |change: &Composition| compose(change.composing))
        .on_blur(move || blurred(false))
        .on_change(move |text: &str| {
            edit(PerformanceBookmarkAction::EditDraft(text.to_owned()));
        });

    view()
        .test_id("nsh-history-bookmarks")
        .flex_col()
        .gap_2()
        .min_w_0()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(
                    text(t("history.bookmark.title"))
                        .font_weight(font_weight(FONT_WEIGHT_HEADER))
                        .text_color(move || theme().foreground),
                )
                .child(view().flex_1().min_w_0().child(input))
                .child(
                    button()
                        .test_id("nsh-history-bookmark-add")
                        .disabled(move || !can_add())
                        .on_press(move || add(PerformanceBookmarkAction::AddAtCursor))
                        .child(
                            text(t("history.bookmark.add")).text_color(move || theme().foreground),
                        ),
                ),
        )
        .child(
            when(
                move || model.with(|view| view.bookmarks.is_empty()),
                move || {
                    text(t("history.bookmark.empty"))
                        .test_id("nsh-history-bookmark-empty")
                        .text_color(move || theme().muted_foreground)
                },
            )
            .otherwise(move || {
                let rows_run = rows_run.clone();
                view().flex_row().flex_wrap().gap_2().min_w_0().child(each(
                    move || model.with(|view| view.bookmarks.to_vec()),
                    |row| row.timestamp_ms,
                    move |row: ReadSignal<HistoryBookmarkRow>, _: ReadSignal<usize>| {
                        let timestamp = row.with_untracked(|item| item.timestamp_ms);
                        let jump = rows_run.clone();
                        let remove = rows_run.clone();
                        view()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .min_w_0()
                            .child(
                                button()
                                    .test_id(&format!("nsh-history-bookmark-jump-{timestamp}"))
                                    .selected(move || row.with(|item| item.current))
                                    .disabled(move || !row.with(|item| item.in_window))
                                    .on_press(move || {
                                        jump(PerformanceBookmarkAction::Jump(timestamp));
                                    })
                                    .child(
                                        text(move || row.with(|item| item.time_text.clone()))
                                            .text_color(move || theme().foreground),
                                    ),
                            )
                            .child(
                                button()
                                    .test_id(&format!("nsh-history-bookmark-remove-{timestamp}"))
                                    .on_press(move || {
                                        remove(PerformanceBookmarkAction::Remove(timestamp));
                                    })
                                    .child(
                                        text(t("history.bookmark.remove"))
                                            .text_color(move || theme().foreground),
                                    ),
                            )
                    },
                ))
            }),
        )
        .child(when(has_notice, move || {
            text(notice)
                .test_id("nsh-history-bookmark-notice")
                .min_w_0()
                .text_color(move || theme().muted_foreground)
        }))
}

fn button() -> nsh_base::ButtonElement {
    nsh_base::button()
        .min_w_0()
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border.opacity(0.55))
        .bg(move || theme().card)
        .hover(|s| s.bg(move || theme().muted))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
}
