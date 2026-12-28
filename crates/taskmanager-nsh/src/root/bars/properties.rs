//! Desktop frame for the shared frozen Process Properties document.
//! The scrollable body never pushes the active facet or its pager offscreen.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use taskmanager_application::ProcessDetailsSection;
use taskmanager_application::i18n::{process_details_section_label, t};
use taskmanager_nsh_surface::bridge::{
    InsightDirection, ProcRow, ProcessLabelAction, ProcessProperties, PropertiesAction,
    PropertiesLease, SharedSession, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::process_labels;
use taskmanager_nsh_surface::ui::process_properties::insight_controls;
use taskmanager_theme::tokens::UiSize;
use taskmanager_ui_contract::presentation::vocabulary::LayoutProfile;

use super::publish;

type Document = Memo<Option<Arc<ProcessProperties>>>;
type Apply = Rc<dyn Fn(PropertiesAction)>;
type LabelApply = Rc<dyn Fn(ProcessLabelAction)>;

pub(crate) fn properties_bar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    let document = computed(move || model.with(|vm| vm.properties.clone()));
    each(
        move || {
            document.with(|doc| {
                doc.as_ref()
                    .map(|doc| doc.lease)
                    .into_iter()
                    .collect::<Vec<_>>()
            })
        },
        |lease| *lease,
        move |lease: ReadSignal<PropertiesLease>, _| {
            let lease = lease.get_untracked();
            let apply_session = session.clone();
            let apply: Apply = Rc::new(move |action| {
                let changed =
                    borrow_session(&apply_session).apply_process_properties(lease, action);
                if changed {
                    publish(&apply_session, model, rows, search);
                }
            });
            let labels_session = session.clone();
            let label_apply: LabelApply = Rc::new(move |action| {
                let changed =
                    borrow_session(&labels_session).apply_process_label_action(lease, action);
                if changed {
                    publish(&labels_session, model, rows, search);
                }
            });
            body(document, lease, apply, label_apply)
        },
    )
}

fn body(
    document: Document,
    lease: PropertiesLease,
    apply: Apply,
    label_apply: LabelApply,
) -> impl IntoElement {
    let scroll_body = element_ref();
    let position = computed(move || {
        document.with(|doc| {
            doc.as_ref().map(|doc| {
                (
                    doc.section_selected,
                    doc.insight.facet,
                    doc.insight.page.rows.first(),
                )
            })
        })
    });
    effect(move || {
        position.get();
        scroll_body.scroll_to_offset(px(0.0), false);
    });
    bind_pager_keys(document, lease, apply.clone());

    let composition = use_context::<crate::root::CompositionState>();
    let refresh = apply.clone();
    let close = apply.clone();
    let frame = use_context::<Memo<super::super::Frame>>();
    let compact_body = computed(move || {
        frame.is_some_and(|frame| {
            let frame = frame.get();
            frame.size != UiSize::Large && frame.layout.content_height < frame.control * 6.0
        })
    });
    let editor = process_labels::editor(
        document,
        lease,
        move |action| label_apply(action),
        move |editing| {
            if let Some(state) = composition {
                state.0.set(editing);
            }
        },
    );
    view()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .gap_2()
        .child(
            text(move || {
                document.with(|doc| {
                    doc.as_ref()
                        .map_or_else(String::new, |doc| doc.title.clone())
                })
            })
            .test_id("nsh-properties-title")
            .selectable(true)
            .number_of_lines(1)
            .truncate()
            .text_color(move || theme().foreground),
        )
        .child(section_navigation(document, lease, apply.clone()))
        .child(
            view()
                .test_id("nsh-properties-actions")
                .flex_row()
                .justify_end()
                .gap_1()
                .min_w_0()
                .w_full()
                .flex_shrink_0()
                .child(
                    crate::root::action_button()
                        .test_id("nsh-properties-refresh")
                        .flex_shrink_0()
                        .on_press(move || refresh(PropertiesAction::Refresh))
                        .child(text(t("common.refresh")).text_color(move || theme().foreground)),
                )
                .child(
                    crate::root::action_button()
                        .test_id("nsh-properties-close")
                        .flex_shrink_0()
                        .on_press(move || close(PropertiesAction::Close))
                        .child(text(t("common.close")).text_color(move || theme().foreground)),
                ),
        )
        .child(responsive_facets(document, lease, apply.clone()))
        .child(
            scroll()
                .test_id("nsh-inspector")
                .element_ref(&scroll_body)
                .min_w_0()
                .min_h_0()
                .flex_1()
                .bg(move || theme().card)
                .child(
                    view()
                        .flex_col()
                        .gap_2()
                        .p_2()
                        .min_w_0()
                        .child(when(compact_body, move || {
                            section_text(document).into_element()
                        }))
                        .child(editor)
                        .child(when(
                            move || !compact_body.get(),
                            move || section_text(document).into_element(),
                        )),
                ),
        )
}

fn section_text(document: Document) -> impl IntoElement {
    text(move || {
        document.with(|doc| {
            doc.as_ref().map_or_else(String::new, |doc| {
                doc.section(doc.section_selected).to_owned()
            })
        })
    })
    .min_w_0()
    .test_id("nsh-properties-body")
    .selectable(true)
    .text_color(move || theme().foreground)
}

fn section_navigation(
    document: Document,
    lease: PropertiesLease,
    apply: Apply,
) -> impl IntoElement {
    let frame = use_context::<Memo<super::super::Frame>>();
    let compact_apply = apply.clone();
    when(
        move || {
            frame.is_some_and(|frame| frame.get().layout.profile == LayoutProfile::UltraCompact)
        },
        move || section_tabs(document, lease, compact_apply.clone(), true).into_element(),
    )
    .otherwise(move || section_tabs(document, lease, apply.clone(), false).into_element())
}

fn section_tabs(
    document: Document,
    lease: PropertiesLease,
    apply: Apply,
    compact: bool,
) -> impl IntoElement {
    let frame = use_context::<Memo<super::super::Frame>>();
    let height = move || px(frame.map_or(30.0, |frame| frame.get().control));
    let mut tabs = view()
        .test_id("nsh-properties-sections")
        .flex_row()
        .items_center()
        .gap_1()
        .min_w_0()
        .w_full()
        .flex_none()
        .h(height);
    for section in ProcessDetailsSection::ALL {
        let press = apply.clone();
        let selected = move || {
            document.with(|doc| {
                doc.as_ref()
                    .is_some_and(|p| p.lease == lease && p.section_selected == section)
            })
        };
        let mut tab = crate::root::action_button()
            .test_id(section.i18n_key())
            .role(Some(AccessibilityRole::Tab))
            .selected(selected)
            .min_w_0()
            .on_press(move || press(PropertiesAction::Section(section)))
            .bg(move || {
                if selected() {
                    theme().secondary
                } else {
                    theme().card
                }
            })
            .child(
                text(process_details_section_label(section))
                    .min_w_0()
                    .number_of_lines(1)
                    .truncate()
                    .text_color(move || theme().foreground),
            );
        if compact {
            tab = tab.flex_1();
        }
        tabs = tabs.child(tab);
    }
    tabs
}

fn responsive_facets(document: Document, lease: PropertiesLease, apply: Apply) -> impl IntoElement {
    let frame = use_context::<Memo<super::super::Frame>>();
    let compact = apply.clone();
    when(
        move || {
            frame.is_some_and(|frame| frame.get().layout.profile == LayoutProfile::UltraCompact)
        },
        move || {
            let action = compact.clone();
            let height = px(frame.map_or(30.0, |frame| frame.get().control));
            insight_controls(document, Some(height), move |opening, intent| {
                if opening == lease {
                    action(intent);
                }
            })
            .into_element()
        },
    )
    .otherwise(move || {
        let action = apply.clone();
        insight_controls(document, None, move |opening, intent| {
            if opening == lease {
                action(intent);
            }
        })
        .into_element()
    })
}

fn bind_pager_keys(document: Document, lease: PropertiesLease, apply: Apply) {
    let paginated = computed(move || {
        document.with(|doc| {
            doc.as_ref().is_some_and(|doc| {
                doc.lease == lease
                    && doc.section_selected == ProcessDetailsSection::Insights
                    && doc.insight.page.paginated()
            })
        })
    });
    effect(move || {
        if !paginated.get() {
            return;
        }
        for (key, direction) in [
            ("PageUp", InsightDirection::Previous),
            ("PageDown", InsightDirection::Next),
            ("[", InsightDirection::Previous),
            ("]", InsightDirection::Next),
        ] {
            let apply = apply.clone();
            on_key_with(
                key,
                KeyOptions {
                    when: When::NotEditing,
                    ..Default::default()
                },
                move |_| {
                    let action = document.with_untracked(|doc| {
                        doc.as_ref()
                            .filter(|doc| doc.lease == lease)
                            .and_then(|doc| doc.insight.page_action(direction))
                    });
                    if let Some(action) = action {
                        apply(action);
                    }
                },
            );
        }
    });
}
