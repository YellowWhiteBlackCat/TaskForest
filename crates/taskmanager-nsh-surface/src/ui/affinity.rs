//! Shared NSH CPU-mask editor from the 0.6.x dialog: a real chip grid,
//! exact owner state, explicit Apply and a keyboard-editable mask.
//! Hosts provide control height and IME ownership only.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::element::Composition;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use crate::bridge::affinity::{AffinityAction, AffinityChip, AffinityStamp, AffinityView};

type Apply = Rc<dyn Fn(AffinityAction)>;
type CompositionChanged = Rc<dyn Fn(bool)>;

pub fn editor(
    model: Memo<Option<AffinityView>>,
    cell_height: Option<Points>,
    on_action: impl Fn(AffinityAction) + 'static,
    on_composition: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let apply: Apply = Rc::new(on_action);
    let compose: CompositionChanged = Rc::new(on_composition);
    let clear = compose.clone();
    cleanup(move || clear(false));
    view()
        .test_id("nsh-affinity-editor")
        .min_w_0()
        .flex_col()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(text(t("dialog.cpu_affinity")).text_color(move || theme().foreground))
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.as_ref()
                                .map(|a| a.status.as_str())
                                .unwrap_or_default()
                                .to_owned()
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
                        .and_then(|a| a.ready)
                        .into_iter()
                        .collect::<Vec<_>>()
                })
            },
            |stamp| *stamp,
            {
                let select = apply.clone();
                move |stamp: ReadSignal<AffinityStamp>, _| {
                    ready_controls(
                        model,
                        stamp.get_untracked(),
                        cell_height,
                        select.clone(),
                        compose.clone(),
                    )
                }
            },
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(when(
                    move || model.with(|vm| vm.as_ref().is_some_and(|a| a.retry)),
                    {
                        let retry = apply.clone();
                        move || {
                            control(cell_height)
                                .test_id("nsh-affinity-retry")
                                .on_press({
                                    let retry = retry.clone();
                                    move || retry(AffinityAction::Retry)
                                })
                                .child(
                                    text(t("common.refresh"))
                                        .text_color(move || theme().foreground),
                                )
                        }
                    },
                ))
                .child(
                    control(cell_height)
                        .test_id("nsh-affinity-close")
                        .on_press(move || apply(AffinityAction::Close))
                        .child(text(t("common.close")).text_color(move || theme().foreground)),
                ),
        )
}

fn ready_controls(
    model: Memo<Option<AffinityView>>,
    stamp: AffinityStamp,
    height: Option<Points>,
    apply: Apply,
    compose: CompositionChanged,
) -> impl IntoElement {
    let edit = apply.clone();
    let chips = apply.clone();
    let cleared = compose.clone();
    let input = nsh_base::input()
        .test_id("nsh-affinity-draft")
        .value(move || model.with(|vm| vm.as_ref().map(|a| a.draft.clone()).unwrap_or_default()))
        .placeholder(t("proc.affinity_mask"))
        .on_composition_change(move |change: &Composition| compose(change.composing))
        .on_blur(move || cleared(false))
        .on_change(move |text: &str| edit(AffinityAction::Edit(stamp, text.to_owned())));
    let input = if let Some(height) = height {
        input.h(height)
    } else {
        input
    };
    view()
        .flex_col()
        .min_w_0()
        .child(input)
        .child(view().flex_row().flex_wrap().gap_1().child(each(
            move || model.with(|vm| vm.as_ref().map(|a| a.chips.clone()).unwrap_or_default()),
            |chip| chip.cpu,
            move |chip: ReadSignal<AffinityChip>, _| {
                let cpu = chip.get_untracked().cpu;
                let choose = chips.clone();
                let selected = move || chip.with(|item| item.selected);
                control(height)
                    .test_id(&format!("nsh-affinity-cpu-{cpu}"))
                    .selected(selected)
                    .bg(move || {
                        if selected() {
                            theme().secondary
                        } else {
                            theme().card
                        }
                    })
                    .on_press(move || choose(AffinityAction::Toggle(stamp, cpu)))
                    .child(text(cpu.to_string()).text_color(move || theme().foreground))
            },
        )))
        .child(
            text(move || {
                model.with(|vm| {
                    vm.as_ref()
                        .filter(|a| a.omitted > 0)
                        .map(|a| t("common.more_rows").replace("{count}", &a.omitted.to_string()))
                        .unwrap_or_default()
                })
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || {
                model.with(|vm| vm.as_ref().and_then(|a| a.draft_notice).unwrap_or_default())
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(
            control(height)
                .test_id("nsh-affinity-apply")
                .disabled(move || !model.with(|vm| vm.as_ref().is_some_and(|a| a.apply)))
                .on_press(move || apply(AffinityAction::Apply(stamp)))
                .child(text(t("common.apply")).text_color(move || theme().foreground)),
        )
}

fn control(height: Option<Points>) -> nsh_base::ButtonElement {
    let control = nsh_base::button()
        .min_w_0()
        .bg(move || theme().card)
        .rounded(move || theme().radius)
        .hover(|s| s.bg(move || theme().muted))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring));
    if let Some(height) = height {
        control.h(height).px_1()
    } else {
        control.px_2().py_1()
    }
}
