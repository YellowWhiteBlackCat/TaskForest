//! The same Insights selectors and pager on both NSH hosts. A cell host
//! supplies exactly one row of height; a desktop host uses the named tabs.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_application::{
    NetworkEscalationState, ProcessDetailsSection, ProcessInsightFacet,
};
use taskmanager_shell::presentation::process_insight_facet_label;

use crate::bridge::{InsightDirection, ProcessProperties, PropertiesAction, PropertiesLease};

type Model = Memo<Option<Arc<ProcessProperties>>>;
type Action = Rc<dyn Fn(PropertiesLease, PropertiesAction)>;

fn facet_index(facet: ProcessInsightFacet) -> usize {
    ProcessInsightFacet::ALL
        .iter()
        .position(|&item| item == facet)
        .unwrap_or(0)
}

fn adjacent(facet: ProcessInsightFacet, next: bool) -> ProcessInsightFacet {
    let items = ProcessInsightFacet::ALL;
    let offset = if next { 1 } else { items.len() - 1 };
    items[(facet_index(facet) + offset) % items.len()]
}

const fn facet_id(facet: ProcessInsightFacet) -> &'static str {
    match facet {
        ProcessInsightFacet::Network => "nsh-properties-facet-network",
        ProcessInsightFacet::Gpu => "nsh-properties-facet-gpu",
        ProcessInsightFacet::Resources => "nsh-properties-facet-resources",
        ProcessInsightFacet::Isolation => "nsh-properties-facet-isolation",
        ProcessInsightFacet::Threads => "nsh-properties-facet-threads",
        ProcessInsightFacet::OpenFiles => "nsh-properties-facet-files",
        ProcessInsightFacet::Environment => "nsh-properties-facet-environment",
        ProcessInsightFacet::MemoryMaps => "nsh-properties-facet-memory-maps",
    }
}

pub fn insight_controls(
    model: Model,
    cell_height: Option<Points>,
    on_action: impl Fn(PropertiesLease, PropertiesAction) + 'static,
) -> impl IntoElement {
    let run: Action = Rc::new(on_action);
    each(
        move || {
            model.with(|doc| {
                doc.as_ref()
                    .filter(|doc| doc.section_selected == ProcessDetailsSection::Insights)
                    .map(|doc| doc.lease)
                    .into_iter()
                    .collect::<Vec<_>>()
            })
        },
        |lease| *lease,
        move |lease: ReadSignal<PropertiesLease>, _| {
            let lease = lease.get_untracked();
            if let Some(height) = cell_height {
                compact(model, height, lease, run.clone()).into_element()
            } else {
                named(model, lease, run.clone()).into_element()
            }
        },
    )
}

fn named(model: Model, lease: PropertiesLease, run: Action) -> impl IntoElement {
    let mut facets = view()
        .test_id("nsh-properties-facets")
        .min_w_0()
        .flex_row()
        .flex_wrap()
        .gap_1();
    for facet in ProcessInsightFacet::ALL {
        let run = run.clone();
        let selected = move || {
            model.with(|doc| {
                doc.as_ref()
                    .is_some_and(|doc| doc.lease == lease && doc.insight.facet == facet)
            })
        };
        facets = facets.child(
            control(None)
                .test_id(facet_id(facet))
                .role(Some(AccessibilityRole::Tab))
                .selected(selected)
                .bg(move || {
                    if selected() {
                        theme().secondary
                    } else {
                        theme().card
                    }
                })
                .on_press(move || run(lease, PropertiesAction::Facet(facet)))
                .child(
                    text(process_insight_facet_label(facet)).text_color(move || theme().foreground),
                ),
        );
    }
    view()
        .flex_col()
        .min_w_0()
        .gap_1()
        .child(facets)
        .child(network_control(model, None, lease, run.clone()))
        .child(pager(model, None, lease, run))
}

fn compact(model: Model, height: Points, lease: PropertiesLease, run: Action) -> impl IntoElement {
    let step = |next: bool| {
        let run = run.clone();
        control(Some(height))
            .test_id(if next {
                "nsh-properties-facet-next"
            } else {
                "nsh-properties-facet-previous"
            })
            .on_press(move || {
                let Some(facet) = model.with_untracked(|doc| {
                    doc.as_ref()
                        .filter(|doc| doc.lease == lease)
                        .map(|doc| doc.insight.facet)
                }) else {
                    return;
                };
                run(lease, PropertiesAction::Facet(adjacent(facet, next)));
            })
            .accessibility_label(move || {
                model.with(|doc| {
                    doc.as_ref().map(|doc| {
                        SharedString::from(process_insight_facet_label(adjacent(
                            doc.insight.facet,
                            next,
                        )))
                    })
                })
            })
            .child(text(if next { "›" } else { "‹" }).text_color(move || theme().foreground))
    };
    view()
        .test_id("nsh-properties-facets")
        .flex_none()
        .min_w_0()
        .h(height)
        .overflow_hidden()
        .flex_row()
        .items_center()
        .child(step(false))
        .child(
            text(move || {
                model.with(|doc| {
                    doc.as_ref().map_or_else(String::new, |doc| {
                        let facet = doc.insight.facet;
                        format!(
                            "{} {}",
                            facet_index(facet) + 1,
                            process_insight_facet_label(facet)
                        )
                    })
                })
            })
            .flex_1()
            .min_w_0()
            .number_of_lines(1)
            .truncate()
            .text_color(move || theme().foreground),
        )
        .child(step(true))
        .child(network_control(model, Some(height), lease, run.clone()))
        .child(pager(model, Some(height), lease, run))
}

/// The Network facet's one explicit owner action. Its status is the existing
/// NetworkEscalationState; NSH does not maintain a second lifecycle.
fn network_control(
    model: Model,
    height: Option<Points>,
    lease: PropertiesLease,
    run: Action,
) -> impl IntoElement {
    when(
        move || network_status(model, lease).is_some(),
        move || {
            let run = run.clone();
            let label = move || match network_status(model, lease) {
                Some(NetworkEscalationState::Closed) => {
                    t("proc_insights.enable_network_capture").to_owned()
                }
                Some(NetworkEscalationState::Loading(_)) => {
                    t("settings.privileges_authorizing").to_owned()
                }
                Some(NetworkEscalationState::Ready(_)) => {
                    t("settings.privileges_enabled").to_owned()
                }
                Some(NetworkEscalationState::Failed(_)) => {
                    t("settings.privileges_authorize").to_owned()
                }
                None => String::new(),
            };
            control(height)
                .test_id("nsh-properties-authorize-network")
                .disabled(move || network_action(model, lease).is_none())
                .on_press(move || {
                    if let Some(action) = network_action(model, lease) {
                        run(lease, action);
                    }
                })
                .child(
                    text(move || label())
                        .min_w_0()
                        .number_of_lines(1)
                        .truncate()
                        .text_color(move || theme().foreground),
                )
        },
    )
}

fn network_status(model: Model, lease: PropertiesLease) -> Option<NetworkEscalationState> {
    model.with(|doc| {
        doc.as_ref()
            .filter(|doc| doc.lease == lease)
            .and_then(|doc| doc.network_escalation_status())
    })
}

fn network_action(model: Model, lease: PropertiesLease) -> Option<PropertiesAction> {
    model.with(|doc| {
        doc.as_ref()
            .filter(|doc| doc.lease == lease)
            .and_then(|doc| doc.network_escalation_action())
    })
}

/// Keyed by the displayed facet and ordinal so an old Next press cannot
/// accidentally page a different facet or advance twice from the same page.
fn pager(
    model: Model,
    height: Option<Points>,
    lease: PropertiesLease,
    run: Action,
) -> impl IntoElement {
    each(
        move || {
            model.with(|doc| {
                doc.as_ref()
                    .filter(|doc| doc.lease == lease && doc.insight.page.paginated())
                    .map(|doc| (facet_index(doc.insight.facet), doc.insight.page.number()))
                    .into_iter()
                    .collect::<Vec<_>>()
            })
        },
        |key| *key,
        move |_: ReadSignal<(usize, usize)>, _| {
            let current = model.with_untracked(|doc| {
                doc.as_ref()
                    .map(|doc| (doc.insight.facet, doc.insight.page.number()))
            });
            let page = |direction: InsightDirection,
                        id: &'static str,
                        key: &'static str,
                        compact: &'static str| {
                let run = run.clone();
                control(height)
                    .test_id(id)
                    .accessibility_label(move || Some(SharedString::from(t(key))))
                    .disabled(move || {
                        model.with(|doc| {
                            doc.as_ref()
                                .filter(|doc| doc.lease == lease)
                                .is_none_or(|doc| doc.insight.page_action(direction).is_none())
                        })
                    })
                    .on_press(move || {
                        if let Some((facet, number)) = current {
                            run(
                                lease,
                                PropertiesAction::Page {
                                    facet,
                                    number,
                                    direction,
                                },
                            );
                        }
                    })
                    .child(
                        text(if height.is_some() { compact } else { t(key) })
                            .text_color(move || theme().foreground),
                    )
            };
            let range = text(move || {
                model.with(|doc| {
                    doc.as_ref()
                        .map_or_else(String::new, |doc| doc.insight.page.label())
                })
            })
            .test_id("nsh-properties-list-range")
            .min_w_0()
            .number_of_lines(1)
            .truncate()
            .text_color(move || theme().foreground);
            let row = view()
                .test_id("nsh-properties-pager")
                .min_w_0()
                .flex_row()
                .items_center()
                .child(page(
                    InsightDirection::Previous,
                    "nsh-properties-list-previous",
                    "prop.previous_page",
                    "[",
                ))
                .child(range)
                .child(page(
                    InsightDirection::Next,
                    "nsh-properties-list-next",
                    "prop.next_page",
                    "]",
                ));
            if let Some(height) = height {
                row.h(height)
            } else {
                row.flex_wrap().gap_1()
            }
        },
    )
}

fn control(height: Option<Points>) -> nsh_base::ButtonElement {
    let control = nsh_base::button()
        .flex_none()
        .min_w_0()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .hover(|s| s.bg(move || theme().muted))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring));
    if let Some(height) = height {
        control.h(height)
    } else {
        control.px_2().py_1()
    }
}
