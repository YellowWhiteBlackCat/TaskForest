//! Full-system snapshot differential panel over the shared History view.
//!
//! The bridge owns recording and selector state, core owns the comparison,
//! and the presentation owner owns localized row text. Resource deltas render
//! as scannable metric tiles and process changes as compact movement rows.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskforest_core::core::snapshot_diff::SnapshotProcessDeltaKind;
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::{
    SnapshotDiffProcessRow, SnapshotDiffResourceRow, SnapshotDiffServiceRow,
};
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, FONT_WEIGHT_MEDIUM};

use crate::bridge::{SnapshotDiffAction, SnapshotDiffView};
use crate::ui::primitives::{
    FACT_ROW_HEIGHT, FACT_ROW_TEST_ID, chrome_metrics_context, font_weight, read_metrics,
    style_action_button, surface_card, surface_subcard, tone_chip,
};

type Model = Memo<Arc<SnapshotDiffView>>;
type Dispatch = Rc<dyn Fn(SnapshotDiffAction)>;

fn action_button(
    id: &'static str,
    label: impl Fn() -> &'static str + 'static,
    run: &Dispatch,
    action: SnapshotDiffAction,
) -> nsh_base::ButtonElement {
    let dispatch = run.clone();
    style_action_button(
        nsh_base::button()
            .test_id(id)
            .on_press(move || dispatch(action)),
    )
    .px(px(10.0))
    .child(
        text(label)
            .number_of_lines(1)
            .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
            .text_color(move || theme().foreground),
    )
}

fn controls(model: Model, run: Dispatch) -> impl IntoElement {
    let base_prev = action_button(
        "nsh-snapshot-diff-base-previous",
        || t("snapshot_diff.previous"),
        &run,
        SnapshotDiffAction::StepBasePrevious,
    )
    .disabled(move || !model.with(|vm| vm.can_step_base_previous));
    let base_next = action_button(
        "nsh-snapshot-diff-base-next",
        || t("snapshot_diff.next"),
        &run,
        SnapshotDiffAction::StepBaseNext,
    )
    .disabled(move || !model.with(|vm| vm.can_step_base_next));
    let target_prev = action_button(
        "nsh-snapshot-diff-target-previous",
        || t("snapshot_diff.previous"),
        &run,
        SnapshotDiffAction::StepTargetPrevious,
    )
    .disabled(move || !model.with(|vm| vm.can_step_target_previous));
    let target_next = action_button(
        "nsh-snapshot-diff-target-next",
        || t("snapshot_diff.next"),
        &run,
        SnapshotDiffAction::StepTargetNext,
    )
    .disabled(move || !model.with(|vm| vm.can_step_target_next));
    let swap = action_button(
        "nsh-snapshot-diff-swap",
        || t("snapshot_diff.swap"),
        &run,
        SnapshotDiffAction::Swap,
    )
    .disabled(move || !model.with(|vm| vm.can_swap));
    let export_trace = action_button(
        "nsh-snapshot-diff-export-trace",
        || t("snapshot_diff.export_trace"),
        &run,
        SnapshotDiffAction::ExportTrace,
    )
    .disabled(move || !model.with(|vm| vm.can_export_trace));
    let export_diff = action_button(
        "nsh-snapshot-diff-export-diff",
        || t("snapshot_diff.export_diff"),
        &run,
        SnapshotDiffAction::ExportDiff,
    )
    .disabled(move || !model.with(|vm| vm.can_export_diff));

    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .min_w_0()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .min_w_0()
                .child(
                    text(move || model.with(|vm| vm.base_label.clone()))
                        .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                        .text_color(move || theme().foreground),
                )
                .child(base_prev)
                .child(base_next),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .min_w_0()
                .child(
                    text(move || model.with(|vm| vm.target_label.clone()))
                        .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                        .text_color(move || theme().foreground),
                )
                .child(target_prev)
                .child(target_next),
        )
        .child(swap)
        .child(export_trace)
        .child(export_diff)
}

fn resources(model: Model) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    view().flex_row().flex_wrap().gap_2().min_w_0().child(each(
        move || model.with(|vm| vm.resources.clone()),
        |row| row.label.clone(),
        move |row: ReadSignal<SnapshotDiffResourceRow>, _| {
            surface_subcard()
                .flex_1()
                .min_w(px(124.0))
                .p_2()
                .gap(px(3.0))
                .child(
                    text(move || row.with(|item| item.label.clone()))
                        .min_w_0()
                        .truncate()
                        .number_of_lines(1)
                        .text_size(move || read_metrics(metrics).caption_font)
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    text(move || row.with(|item| item.delta.clone()))
                        .min_w_0()
                        .truncate()
                        .number_of_lines(1)
                        .text_size(move || read_metrics(metrics).header_font)
                        .font_weight(font_weight(FONT_WEIGHT_HEADER))
                        .tabular_nums()
                        .text_color(move || {
                            let delta = row.with(|item| item.delta.clone());
                            if delta == "—" {
                                theme().muted_foreground
                            } else {
                                theme().chart_1
                            }
                        }),
                )
                .child(
                    text(move || row.with(|item| item.transition.clone()))
                        .min_w_0()
                        .truncate()
                        .number_of_lines(1)
                        .selectable(true)
                        .text_size(move || read_metrics(metrics).caption_font)
                        .tabular_nums()
                        .text_color(move || theme().muted_foreground),
                )
        },
    ))
}

fn kind_background(kind: SnapshotProcessDeltaKind) -> AdaptiveColor {
    match kind {
        SnapshotProcessDeltaKind::Added => theme().chart_2.opacity(0.16),
        SnapshotProcessDeltaKind::Removed => theme().muted.opacity(0.45),
        SnapshotProcessDeltaKind::Changed => theme().primary.opacity(0.14),
        SnapshotProcessDeltaKind::IdentityChanged => theme().chart_1.opacity(0.18),
    }
}

fn kind_foreground(kind: SnapshotProcessDeltaKind) -> AdaptiveColor {
    match kind {
        SnapshotProcessDeltaKind::Added => theme().chart_2,
        SnapshotProcessDeltaKind::Removed => theme().foreground,
        SnapshotProcessDeltaKind::Changed => theme().primary,
        SnapshotProcessDeltaKind::IdentityChanged => theme().chart_1,
    }
}

fn processes(model: Model) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    view()
        .flex_col()
        .gap_1()
        .min_w_0()
        .child(
            text(move || model.with(|vm| vm.process_summary.clone()))
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().foreground),
        )
        .child(each(
            move || model.with(|vm| vm.processes.clone()),
            |row| format!("{}|{}", row.identity, row.movement),
            move |row: ReadSignal<SnapshotDiffProcessRow>, _| {
                let kind = row.with_untracked(|item| item.kind);
                view()
                    .test_id(FACT_ROW_TEST_ID)
                    .h(px(FACT_ROW_HEIGHT))
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(tone_chip(
                        move || row.with(|item| item.movement.clone()),
                        move || kind_background(kind),
                        move || kind_foreground(kind),
                    ))
                    .child(
                        text(move || row.with(|item| item.identity.clone()))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .number_of_lines(1)
                            .text_size(move || read_metrics(metrics).caption_font)
                            .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        text(move || row.with(|item| item.detail.clone()))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_right()
                            .selectable(true)
                            .text_size(move || read_metrics(metrics).caption_font)
                            .tabular_nums()
                            .text_color(move || theme().muted_foreground),
                    )
            },
        ))
}

fn services(model: Model) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    view()
        .flex_col()
        .gap_1()
        .min_w_0()
        .child(
            text(move || model.with(|vm| vm.service_summary.clone()))
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().foreground),
        )
        .child(each(
            move || model.with(|vm| vm.services.clone()),
            |row| format!("{}|{}", row.identity, row.movement),
            move |row: ReadSignal<SnapshotDiffServiceRow>, _| {
                view()
                    .test_id(FACT_ROW_TEST_ID)
                    .h(px(FACT_ROW_HEIGHT))
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(tone_chip(
                        move || row.with(|item| item.movement.clone()),
                        move || theme().primary.opacity(0.14),
                        move || theme().primary,
                    ))
                    .child(
                        text(move || row.with(|item| item.identity.clone()))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .number_of_lines(1)
                            .text_size(move || read_metrics(metrics).caption_font)
                            .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        text(move || row.with(|item| item.detail.clone()))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_right()
                            .selectable(true)
                            .text_size(move || read_metrics(metrics).caption_font)
                            .text_color(move || theme().muted_foreground),
                    )
            },
        ))
}

pub fn snapshot_diff_panel(
    model: Model,
    apply: impl Fn(SnapshotDiffAction) + 'static,
) -> impl IntoElement {
    let run: Dispatch = Rc::new(apply);
    let content = when(
        move || model.with(|vm| vm.empty),
        move || {
            text(t("snapshot_diff.empty"))
                .test_id("nsh-snapshot-diff-empty")
                .text_color(move || theme().muted_foreground)
        },
    )
    .otherwise(move || {
        let swap_run = run.clone();
        let controls = controls(model, swap_run);
        view()
            .flex_col()
            .gap_3()
            .min_w_0()
            .child(controls)
            .child(
                text(move || model.with(|vm| vm.group_summary.clone()))
                    .test_id("nsh-snapshot-diff-group-summary")
                    .min_w_0()
                    .text_size(move || read_metrics(chrome_metrics_context()).caption_font)
                    .text_color(move || theme().muted_foreground),
            )
            .child(resources(model))
            .child(processes(model))
            .child(services(model))
            .child(when(
                move || model.with(|vm| vm.trace_export_notice.is_some()),
                move || {
                    text(move || {
                        model.with(|vm| vm.trace_export_notice.clone().unwrap_or_default())
                    })
                    .test_id("nsh-snapshot-diff-trace-notice")
                    .min_w_0()
                    .selectable(true)
                    .text_color(move || theme().muted_foreground)
                },
            ))
            .child(when(
                move || model.with(|vm| vm.diff_export_notice.is_some()),
                move || {
                    text(move || model.with(|vm| vm.diff_export_notice.clone().unwrap_or_default()))
                        .test_id("nsh-snapshot-diff-diff-notice")
                        .min_w_0()
                        .selectable(true)
                        .text_color(move || theme().muted_foreground)
                },
            ))
    });

    surface_card()
        .test_id("nsh-snapshot-diff")
        .w_full()
        .p_3()
        .gap_3()
        .child(
            view()
                .flex_col()
                .gap(px(1.0))
                .min_w_0()
                .child(
                    text(t("snapshot_diff.title"))
                        .font_weight(font_weight(FONT_WEIGHT_HEADER))
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(t("snapshot_diff.subtitle")).text_color(move || theme().muted_foreground),
                ),
        )
        .child(content)
}
