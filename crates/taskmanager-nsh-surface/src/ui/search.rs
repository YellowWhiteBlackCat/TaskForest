//! Search is one real NSH input and one route contract. Focus handles, the
//! terminal's one-line affordance and native IME lifecycle are explicit.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::input;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_theme::tokens::SPACE_8;

use super::ChromeMetrics;
use crate::bridge::PageKind;

/// Only routes that own a query may display or activate the input.
#[must_use]
pub const fn search_label(page: PageKind) -> Option<&'static str> {
    match page {
        PageKind::Applications => Some("search.processes"),
        PageKind::Services => Some("search.services"),
        PageKind::Startup => Some("search.startup"),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub enum SearchLayout {
    Points(Memo<ChromeMetrics>),
    Cells(Points),
}

/// Reactive bindings bind to the host's focus and composition policy.
/// The query is always the projection's text; never mirror an extra draft.
#[derive(Clone, Copy)]
pub struct SearchField {
    pub page: Memo<PageKind>,
    pub query: Memo<String>,
    pub editing: Signal<bool>,
    pub composing: Signal<bool>,
    pub element: ElementRef,
}

pub fn search(
    layout: SearchLayout,
    field: SearchField,
    change: impl Fn(&str) + 'static,
    begin: impl Fn() + 'static,
    finish: impl Fn() + 'static,
) -> impl IntoElement {
    let change = Rc::new(change);
    let begin = Rc::new(begin);
    let finish = Rc::new(finish);
    when(
        move || search_label(field.page.get()).is_some(),
        move || {
            let change = change.clone();
            let begin = begin.clone();
            let finish = finish.clone();
            when(
                move || matches!(layout, SearchLayout::Points(_)) || field.editing.get(),
                move || {
                    let change = change.clone();
                    let finish = finish.clone();
                    let submitted = finish.clone();
                    let hint = move || search_label(field.page.get()).map_or("", t);
                    let close = move |finish: &dyn Fn()| {
                        if field.editing.get_untracked() {
                            field.editing.set(false);
                            finish();
                        }
                        field.composing.set(false);
                    };
                    cleanup(move || {
                        field.editing.set(false);
                        field.composing.set(false);
                    });
                    let editor = input()
                        .test_id("nsh-search")
                        .element_ref(&field.element)
                        .value(field.query)
                        .min_w_0()
                        .label(move || SharedString::from(hint()))
                        .placeholder(move || hint().to_owned())
                        .on_focus(move || {
                            // The desktop field is always mounted: its focus
                            // event is what marks the page as editing. The
                            // terminal host owns the editing flag instead
                            // (it opens and closes the field), so a focus
                            // event that lands after the host closed the
                            // field must not resurrect it.
                            if matches!(layout, SearchLayout::Points(_)) {
                                field.editing.set(true)
                            }
                        })
                        .on_blur(move || close(finish.as_ref()))
                        .on_submit(move |_: &str| {
                            close(submitted.as_ref());
                            field.element.blur();
                        })
                        .on_composition_change(move |ime: &Composition| {
                            field.composing.set(ime.composing)
                        })
                        .on_change(move |value: &str| change(value));
                    match layout {
                        SearchLayout::Points(metrics) => editor
                            .h(move || metrics.get().control)
                            .px(px(SPACE_8.0))
                            .border_1()
                            .border_color(move || {
                                if field.editing.get() {
                                    theme().ring
                                } else {
                                    theme().border
                                }
                            })
                            .bg(move || theme().card)
                            .rounded(move || theme().radius)
                            .text_color(move || theme().foreground),
                        SearchLayout::Cells(height) => editor.h(height).auto_focus(true),
                    }
                },
            )
            .otherwise(move || {
                let begin = begin.clone();
                let height = match layout {
                    SearchLayout::Cells(height) => height,
                    SearchLayout::Points(_) => Points(0.0),
                };
                nsh_base::button()
                    .test_id("nsh-search-open")
                    .accessibility_label(move || {
                        Some(SharedString::from(
                            search_label(field.page.get()).map_or("", t),
                        ))
                    })
                    .h(height)
                    .focusable(false)
                    .on_press(move || begin())
                    .child(
                        text(move || field.query.with(|query| format!("/ {query}")))
                            .number_of_lines(1),
                    )
            })
        },
    )
}
