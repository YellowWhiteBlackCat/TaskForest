//! Process leaderboard evolution panel over the shared History surface.
//!
//! The bridge owns frame selection and playback state; this component renders
//! metric toggles, transport controls, the movement summary and bounded rows.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskforest_core::core::process::{LeaderboardMetric, LeaderboardMovement};
use taskmanager_application::i18n::{leaderboard_metric_label, t};
use taskmanager_shell::presentation::LeaderboardRowText;
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, FONT_WEIGHT_MEDIUM};

use crate::bridge::{LeaderboardAction, LeaderboardEvolutionView};
use crate::ui::primitives::{
    FACT_ROW_HEIGHT, FACT_ROW_TEST_ID, chrome_metrics_context, font_weight, read_metrics,
    share_bar, style_action_button, style_pill_button, surface_card, tone_chip,
};

type Model = Memo<Arc<LeaderboardEvolutionView>>;
type Dispatch = Rc<dyn Fn(LeaderboardAction)>;

/// The leaderboard ranks by resource consumption, so a process that *rose*
/// consumes more of the watched resource — that is a warning to the reader,
/// not a win. A process that fell is easing off, which is the calm direction.
/// Status color follows the meaning, never the arrow (Datadog/Grafana rule).
fn movement_background(kind: LeaderboardMovement) -> AdaptiveColor {
    match kind {
        LeaderboardMovement::Rose => theme().chart_4.opacity(0.18),
        LeaderboardMovement::Fell => theme().chart_2.opacity(0.16),
        LeaderboardMovement::New => theme().chart_3.opacity(0.18),
        LeaderboardMovement::Exited => theme().muted.opacity(0.45),
        LeaderboardMovement::Steady => theme().muted.opacity(0.28),
    }
}

fn movement_foreground(kind: LeaderboardMovement) -> AdaptiveColor {
    match kind {
        LeaderboardMovement::Rose => theme().chart_4,
        LeaderboardMovement::Fell => theme().chart_2,
        LeaderboardMovement::New => theme().chart_3,
        LeaderboardMovement::Exited => theme().foreground,
        LeaderboardMovement::Steady => theme().muted_foreground,
    }
}

fn action_button(
    id: &'static str,
    label: impl Fn() -> String + 'static,
    run: &Dispatch,
    action: LeaderboardAction,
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

fn metric_button(
    model: Model,
    run: &Dispatch,
    metric: LeaderboardMetric,
) -> nsh_base::ButtonElement {
    let dispatch = run.clone();
    style_pill_button(
        nsh_base::button()
            .test_id(match metric {
                LeaderboardMetric::Cpu => "nsh-leaderboard-metric-cpu",
                LeaderboardMetric::Memory => "nsh-leaderboard-metric-memory",
            })
            .on_press(move || dispatch(LeaderboardAction::SelectMetric(metric))),
        move || model.with(|view| view.metric == metric),
    )
    .child(
        text(move || leaderboard_metric_label(metric).to_owned())
            .number_of_lines(1)
            .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
            .text_color(move || {
                if model.with(|view| view.metric == metric) {
                    theme().primary_foreground
                } else {
                    theme().foreground
                }
            }),
    )
}

pub fn leaderboard_panel(
    model: Model,
    apply: impl Fn(LeaderboardAction) + 'static,
) -> impl IntoElement {
    let run: Dispatch = Rc::new(apply);
    let previous = action_button(
        "nsh-leaderboard-previous",
        || t("leaderboard.previous").to_owned(),
        &run,
        LeaderboardAction::StepPrevious,
    )
    .disabled(move || !model.with(|view| view.can_previous));
    let toggle = action_button(
        "nsh-leaderboard-toggle",
        move || {
            if model.with(|view| view.playing) {
                t("leaderboard.pause").to_owned()
            } else {
                t("leaderboard.play").to_owned()
            }
        },
        &run,
        LeaderboardAction::TogglePlay,
    );
    let next = action_button(
        "nsh-leaderboard-next",
        || t("leaderboard.next").to_owned(),
        &run,
        LeaderboardAction::StepNext,
    )
    .disabled(move || !model.with(|view| view.can_next));

    let controls = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .min_w_0()
        .child(metric_button(model, &run, LeaderboardMetric::Cpu))
        .child(metric_button(model, &run, LeaderboardMetric::Memory))
        .child(previous)
        .child(toggle)
        .child(next)
        .child(
            text(move || model.with(|view| view.position.clone()))
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().muted_foreground),
        );

    let metrics = chrome_metrics_context();
    let rows = view().flex_col().gap_2().min_w_0().child(each(
        move || model.with(|view| view.rows.clone()),
        |row: &LeaderboardRowText| format!("{}|{}", row.identity, row.rank),
        move |row: ReadSignal<LeaderboardRowText>, _| {
            let kind = row.with_untracked(|item| item.movement_kind);
            view()
                .test_id(FACT_ROW_TEST_ID)
                .h(px(FACT_ROW_HEIGHT))
                .flex_row()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(tone_chip(
                    move || row.with(|item| item.movement.clone()),
                    move || movement_background(kind),
                    move || movement_foreground(kind),
                ))
                .child(tone_chip(
                    move || row.with(|item| item.rank.clone()),
                    move || theme().muted.opacity(0.22),
                    move || theme().muted_foreground,
                ))
                .child(
                    view()
                        .flex_1()
                        .min_w_0()
                        .flex_col()
                        .child(
                            text(move || row.with(|item| item.identity.clone()))
                                .min_w_0()
                                .truncate()
                                .number_of_lines(1)
                                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            text(move || row.with(|item| item.detail.clone()))
                                .min_w_0()
                                .truncate()
                                .number_of_lines(1)
                                .selectable(true)
                                .text_color(move || theme().muted_foreground),
                        ),
                )
                .child(
                    text(move || row.with(|item| item.metric_value.clone()))
                        .flex_shrink_0()
                        .text_right()
                        .number_of_lines(1)
                        .tabular_nums()
                        .text_size(move || read_metrics(metrics).caption_font)
                        .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                        .text_color(move || theme().foreground),
                )
                .child(share_bar(
                    move || row.with(|item| item.bar_fraction),
                    move || theme().chart_1,
                ))
        },
    ));

    let empty = when(
        move || model.with(|view| view.empty),
        move || {
            text(t("leaderboard.empty"))
                .test_id("nsh-leaderboard-empty")
                .text_color(move || theme().muted_foreground)
        },
    );

    surface_card()
        .test_id("nsh-leaderboard-evolution")
        .w_full()
        .p_3()
        .gap_2()
        .child(
            view()
                .flex_col()
                .gap(px(1.0))
                .min_w_0()
                .child(
                    text(t("leaderboard.title"))
                        .font_weight(font_weight(FONT_WEIGHT_HEADER))
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(t("leaderboard.subtitle")).text_color(move || theme().muted_foreground),
                ),
        )
        .child(controls)
        .child(
            text(move || model.with(|view| view.summary.clone()))
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().foreground),
        )
        .child(rows)
        .child(empty)
}
