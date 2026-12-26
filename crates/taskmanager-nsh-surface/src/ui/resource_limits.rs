//! Shared NSH cgroup-v2 resource-limits editor: owner-observed ceilings,
//! unit-aware drafts, explicit Apply, and keyboard-editable inputs. Hosts
//! provide only IME composition ownership.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::Composition;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use crate::bridge::resource_limits::{
    ResourceLimitField, ResourceLimitsAction, ResourceLimitsStamp, ResourceLimitsView,
};

type Apply = Rc<dyn Fn(ResourceLimitsAction)>;
type CompositionChanged = Rc<dyn Fn(bool)>;

pub fn editor(
    model: Memo<Option<ResourceLimitsView>>,
    on_action: impl Fn(ResourceLimitsAction) + 'static,
    on_composition: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let apply: Apply = Rc::new(on_action);
    let compose: CompositionChanged = Rc::new(on_composition);
    let clear = compose.clone();
    cleanup(move || clear(false));
    view()
        .test_id("nsh-resource-limits-editor")
        .min_w_0()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(text(t("proc.resource_limits")).text_color(move || theme().foreground))
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.as_ref()
                                .map(|view| view.status.clone())
                                .unwrap_or_default()
                        })
                    })
                    .min_w_0()
                    .truncate()
                    .number_of_lines(1)
                    .selectable(true)
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(each(
            move || {
                model.with(|vm| {
                    vm.as_ref()
                        .and_then(|view| view.ready)
                        .into_iter()
                        .collect::<Vec<_>>()
                })
            },
            |stamp| *stamp,
            {
                let apply = apply.clone();
                move |stamp: ReadSignal<ResourceLimitsStamp>, _| {
                    ready_controls(model, stamp.get_untracked(), apply.clone(), compose.clone())
                }
            },
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(when(
                    move || model.with(|vm| vm.as_ref().is_some_and(|view| view.retry)),
                    {
                        let retry = apply.clone();
                        move || {
                            control()
                                .test_id("nsh-resource-limits-retry")
                                .on_press({
                                    let retry = retry.clone();
                                    move || retry(ResourceLimitsAction::Retry)
                                })
                                .child(
                                    text(t("common.refresh"))
                                        .text_color(move || theme().foreground),
                                )
                        }
                    },
                ))
                .child(
                    control()
                        .test_id("nsh-resource-limits-close")
                        .on_press({
                            let close = apply.clone();
                            move || close(ResourceLimitsAction::Close)
                        })
                        .child(text(t("common.close")).text_color(move || theme().foreground)),
                ),
        )
}

fn ready_controls(
    model: Memo<Option<ResourceLimitsView>>,
    stamp: ResourceLimitsStamp,
    apply: Apply,
    compose: CompositionChanged,
) -> impl IntoElement {
    view()
        .flex_col()
        .min_w_0()
        .gap_2()
        .child(field_control(
            model,
            stamp,
            ResourceLimitField::MemoryMax,
            apply.clone(),
            compose.clone(),
        ))
        .child(field_control(
            model,
            stamp,
            ResourceLimitField::MemoryHigh,
            apply.clone(),
            compose.clone(),
        ))
        .child(field_control(
            model,
            stamp,
            ResourceLimitField::CpuMax,
            apply.clone(),
            compose.clone(),
        ))
        .child(field_control(
            model,
            stamp,
            ResourceLimitField::PidsMax,
            apply.clone(),
            compose.clone(),
        ))
        .child(
            text(move || {
                model.with(|vm| {
                    vm.as_ref()
                        .and_then(|view| view.draft_notice)
                        .unwrap_or_default()
                })
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(
            control()
                .test_id("nsh-resource-limits-apply")
                .disabled(move || !model.with(|vm| vm.as_ref().is_some_and(|view| view.apply)))
                .on_press(move || apply(ResourceLimitsAction::Apply(stamp)))
                .child(text(t("common.apply")).text_color(move || theme().foreground)),
        )
}

fn field_control(
    model: Memo<Option<ResourceLimitsView>>,
    stamp: ResourceLimitsStamp,
    field: ResourceLimitField,
    apply: Apply,
    compose: CompositionChanged,
) -> impl IntoElement {
    let (label_key, test_id, placeholder) = field_presentation(field);
    let edit = apply;
    let cleared = compose.clone();
    let input = nsh_base::input()
        .test_id(test_id)
        .value(move || {
            model.with(|vm| {
                vm.as_ref()
                    .map(|view| view.drafts.field(field).to_owned())
                    .unwrap_or_default()
            })
        })
        .placeholder(placeholder)
        .on_composition_change(move |change: &Composition| compose(change.composing))
        .on_blur(move || cleared(false))
        .on_change(move |text: &str| {
            edit(ResourceLimitsAction::Edit(stamp, field, text.to_owned()));
        });
    view()
        .min_w_0()
        .flex_col()
        .gap_1()
        .child(text(t(label_key)).text_color(move || theme().foreground))
        .child(input)
}

/// The field order and presentation shared by the point editor and the cell
/// projection, so both hosts spell the same labels and keep the same order.
const FIELDS: [ResourceLimitField; 4] = [
    ResourceLimitField::MemoryMax,
    ResourceLimitField::MemoryHigh,
    ResourceLimitField::CpuMax,
    ResourceLimitField::PidsMax,
];

const fn field_presentation(
    field: ResourceLimitField,
) -> (&'static str, &'static str, &'static str) {
    match field {
        ResourceLimitField::MemoryMax => (
            "proc.resource_memory_max",
            "nsh-resource-limits-memory-max",
            "512M",
        ),
        ResourceLimitField::MemoryHigh => (
            "proc.resource_memory_high",
            "nsh-resource-limits-memory-high",
            "384M",
        ),
        ResourceLimitField::CpuMax => (
            "proc.resource_cpu_max",
            "nsh-resource-limits-cpu-max",
            "100%",
        ),
        ResourceLimitField::PidsMax => (
            "proc.resource_pids_max",
            "nsh-resource-limits-pids-max",
            "64",
        ),
    }
}

/// Cell-projected lines for the resource-limits editor. A terminal host has
/// no floating layer: it reads the same typed status, drafts and action
/// affordances in its body viewport (ADR-066).
#[must_use]
pub fn cell_lines(view: &ResourceLimitsView) -> Vec<String> {
    let mut out = vec![t("proc.resource_limits").to_owned()];
    if !view.status.is_empty() {
        out.push(view.status.clone());
    }
    if view.ready.is_some() {
        for field in FIELDS {
            let (label_key, _, _) = field_presentation(field);
            out.push(format!("{}: {}", t(label_key), view.drafts.field(field)));
        }
        if let Some(notice) = view.draft_notice {
            out.push(notice.to_owned());
        }
        if view.apply {
            out.push(t("common.apply").to_owned());
        }
    }
    if view.retry {
        out.push(t("common.refresh").to_owned());
    }
    out.push(t("common.close").to_owned());
    out
}

fn control() -> nsh_base::ButtonElement {
    nsh_base::button()
        .min_w_0()
        .bg(move || theme().card)
        .rounded(move || theme().radius)
        .hover(|s| s.bg(move || theme().muted))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
        .px_2()
        .py_1()
}
