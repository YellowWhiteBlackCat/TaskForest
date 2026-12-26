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

    let mut tabs = view().flex_row().flex_wrap().min_w_0().gap_1();
    for section in ProcessDetailsSection::ALL {
        let press = apply.clone();
        let selected = move || {
            document.with(|doc| {
                doc.as_ref()
                    .is_some_and(|p| p.lease == lease && p.section_selected == section)
            })
        };
        tabs = tabs.child(
            crate::root::action_button()
                .test_id(section.i18n_key())
                .role(Some(AccessibilityRole::Tab))
                .selected(selected)
                .bg(move || {
                    if selected() {
                        theme().secondary
                    } else {
                        theme().card
                    }
                })
                .on_press(move || press(PropertiesAction::Section(section)))
                .child(
                    text(process_details_section_label(section))
                        .text_color(move || theme().foreground),
                ),
        );
    }
    let composition = use_context::<crate::root::CompositionState>();
    let refresh = apply.clone();
    let close = apply.clone();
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
        .child(
            tabs.child(
                crate::root::action_button()
                    .test_id("nsh-properties-refresh")
                    .on_press(move || refresh(PropertiesAction::Refresh))
                    .child(text(t("common.refresh")).text_color(move || theme().foreground)),
            )
            .child(
                crate::root::action_button()
                    .test_id("nsh-properties-close")
                    .on_press(move || close(PropertiesAction::Close))
                    .child(text(t("common.close")).text_color(move || theme().foreground)),
            ),
        )
        .child(responsive_facets(document, lease, apply))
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
                        .child(process_labels::editor(
                            document,
                            lease,
                            move |action| label_apply(action),
                            move |editing| {
                                if let Some(state) = composition {
                                    state.0.set(editing);
                                }
                            },
                        ))
                        .child(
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
                            .text_color(move || theme().foreground),
                        ),
                ),
        )
}

fn responsive_facets(document: Document, lease: PropertiesLease, apply: Apply) -> impl IntoElement {
    let frame = use_context::<Memo<super::super::Frame>>();
    let compact = apply.clone();
    when(
        move || {
            let viewport = window();
            viewport.height.0 < 430.0 || viewport.width.0 < 540.0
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
