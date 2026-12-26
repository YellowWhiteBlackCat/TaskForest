//! Shared NSH controls and cards for the read-only Performance scene.
//! Only the plotted primitive and line/point budget vary by host.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::theme;
use nsh_core::element::cell_size;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskforest_core::core::history::{HistoryReplayPlayback, HistoryReplaySpeed, HistoryWindow};
use taskmanager_application::ApplicationHistoryCapability;
use taskmanager_application::i18n::{history_window_label, t};
use unicode_width::UnicodeWidthStr;

use super::{ChartCaption, ChartFrame, chart_card, chart_ink};
use crate::bridge::PerformanceBookmarkAction;
use crate::bridge::ViewModel;
use crate::bridge::chart_cards::render_replay_trace;
use crate::bridge::performance_replay::{
    PerformanceReplayAction, PerformanceReplayView, ReplaySeries,
};
use crate::snapshot::cells::clip;
use crate::ui::history_bookmarks::bookmark_bar;

type Dispatch = Rc<dyn Fn(PerformanceReplayAction)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplayChoice {
    action: PerformanceReplayAction,
    label: &'static str,
    selected: bool,
}

impl ReplayChoice {
    fn id(self) -> &'static str {
        match self.action {
            PerformanceReplayAction::Toggle => "toggle",
            PerformanceReplayAction::Refresh => "refresh",
            PerformanceReplayAction::SelectWindow(window) => window.compact_token(),
            PerformanceReplayAction::CycleWindow => "cycle",
            PerformanceReplayAction::TogglePlayback => "playback",
            PerformanceReplayAction::SetPlaybackSpeed(speed) => match speed {
                HistoryReplaySpeed::Half => "speed-0.5x",
                HistoryReplaySpeed::Normal => "speed-1x",
                HistoryReplaySpeed::Double => "speed-2x",
                HistoryReplaySpeed::Fast => "speed-5x",
            },
        }
    }

    fn text(self) -> String {
        if self.selected {
            format!("▸ {}", self.label)
        } else {
            self.label.to_owned()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayPart {
    Title,
    Summary,
    Trace,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayCell {
    Controls(Vec<ReplayChoice>),
    Notice { text: String, warning: bool },
    Series { index: usize, part: ReplayPart },
}

impl Default for ReplayCell {
    fn default() -> Self {
        Self::Notice {
            text: String::new(),
            warning: false,
        }
    }
}

impl ReplayCell {
    /// No operation targets live data or a selectable device row.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Controls(items) => items
                .first()
                .map_or("replay-controls", |item| item.id())
                .to_owned(),
            Self::Notice { .. } => "replay-notice".to_owned(),
            Self::Series { index, part } => format!("replay-{index}-{part:?}"),
        }
    }

    pub(crate) fn text(&self, model: &PerformanceReplayView, columns: usize) -> String {
        match self {
            Self::Controls(items) => items
                .iter()
                .map(|choice| choice.text())
                .collect::<Vec<_>>()
                .join("  "),
            Self::Notice { text, .. } => clip(text, columns).into_owned(),
            Self::Series { index, part } => {
                model.cards.get(*index).map_or_else(String::new, |series| {
                    series_text(model, series, *part, columns)
                })
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Space {
    Points,
    Cells(Points),
}

fn choices(model: &PerformanceReplayView, compact: bool) -> Vec<ReplayChoice> {
    if model.capability != ApplicationHistoryCapability::Available {
        return Vec::new();
    }
    let toggle = ReplayChoice {
        action: PerformanceReplayAction::Toggle,
        label: t(if model.is_replay() {
            "perf.replay.back_to_live"
        } else {
            "perf.replay.toggle"
        }),
        selected: false,
    };
    if !model.is_replay() {
        return vec![toggle];
    }
    let mut choices = vec![toggle];
    if model.playback_enabled() {
        choices.push(ReplayChoice {
            action: PerformanceReplayAction::TogglePlayback,
            label: t(model.playback_toggle_key()),
            selected: false,
        });
        choices.extend(HistoryReplaySpeed::ALL.map(|speed| ReplayChoice {
            action: PerformanceReplayAction::SetPlaybackSpeed(speed),
            label: t(speed.i18n_key()),
            selected: model.playback.speed() == speed,
        }));
    }
    choices.extend(HistoryWindow::ALL.map(|window| ReplayChoice {
        action: PerformanceReplayAction::SelectWindow(window),
        label: if compact {
            window.compact_token()
        } else {
            history_window_label(window)
        },
        selected: model.window == window,
    }));
    choices.push(ReplayChoice {
        action: PerformanceReplayAction::Refresh,
        label: t("perf.replay.refresh"),
        selected: false,
    });
    choices
}

/// Produce only complete pointer targets, even on a one-cell resize.
pub(crate) fn cell_controls(model: &PerformanceReplayView, columns: usize) -> Vec<ReplayCell> {
    let mut out = Vec::new();
    let mut row = Vec::new();
    let mut used = 0;
    for item in choices(model, true) {
        let width = item.text().width();
        if width > columns {
            continue;
        }
        if !row.is_empty() && used + width + 2 > columns {
            out.push(ReplayCell::Controls(std::mem::take(&mut row)));
            used = 0;
        }
        used += width + usize::from(used > 0) * 2;
        row.push(item);
    }
    if !row.is_empty() {
        out.push(ReplayCell::Controls(row));
    }
    out
}

fn controls(items: Memo<Vec<ReplayChoice>>, space: Space, dispatch: Dispatch) -> impl IntoElement {
    let row = view().flex_row().min_w_0().items_center();
    let row = match space {
        Space::Points => row.flex_wrap().gap_2(),
        Space::Cells(_) => row.gap(cell_size().map_or(Points(0.0), |size| size.width * 2.0)),
    };
    row.child(each(
        move || items.get(),
        |item| item.action,
        move |item: ReadSignal<ReplayChoice>, _: ReadSignal<usize>| {
            let dispatch = dispatch.clone();
            let button = nsh_base::button()
                .test_id(&format!(
                    "nsh-replay-{}",
                    item.with_untracked(|choice| choice.id())
                ))
                .selected(move || item.with(|choice| choice.selected))
                .bg(move || {
                    if item.with(|choice| choice.selected) {
                        theme().secondary
                    } else {
                        theme().card
                    }
                })
                .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                .on_press(move || dispatch(item.with_untracked(|choice| choice.action)));
            let button = match space {
                Space::Points => button.px_2().py_1().rounded(move || theme().radius),
                Space::Cells(height) => button.h(height).flex_shrink_0(),
            };
            button.child(
                text(move || item.with(|choice| choice.text()))
                    .number_of_lines(1)
                    .text_color(move || theme().foreground),
            )
        },
    ))
}

fn note(copy: impl Fn() -> String + 'static, warning: impl Fn() -> bool + 'static) -> Text {
    text(copy).min_w_0().text_color(move || {
        if warning() {
            theme().destructive
        } else {
            theme().muted_foreground
        }
    })
}

fn series_title(model: &PerformanceReplayView, series: &ReplaySeries) -> String {
    let heading = series.heading();
    match model.retained_window() {
        Some(window) => format!("[{}] {heading}", window.compact_token()),
        None => heading,
    }
}

fn series_text(
    model: &PerformanceReplayView,
    series: &ReplaySeries,
    part: ReplayPart,
    columns: usize,
) -> String {
    match part {
        ReplayPart::Title => clip(&series_title(model, series), columns).into_owned(),
        ReplayPart::Summary => clip(&series.readout(model.playback), columns).into_owned(),
        ReplayPart::Trace => render_replay_trace(&series.samples, series.axis, columns),
    }
}

/// The same heading/summary/status and card body in the point and cell
/// hosts. The injected plot never sees live Performance data.
pub fn replay_panel(
    model: Memo<Arc<PerformanceReplayView>>,
    plot: impl Fn(Memo<Option<Arc<ReplaySeries>>>, Memo<HistoryReplayPlayback>) -> AnyElement + 'static,
    dispatch: impl Fn(PerformanceReplayAction) + 'static,
    bookmark_dispatch: impl Fn(PerformanceBookmarkAction) + 'static,
    on_composition: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let status = computed(move || model.with(|view| view.status().unwrap_or_default()));
    let retained = computed(move || model.with(|view| view.retained_notice().unwrap_or_default()));
    let loaded_at = computed(move || model.with(|view| view.loaded_at().unwrap_or_default()));
    let playback_status =
        computed(move || model.with(|view| view.playback_status_text().unwrap_or_default()));
    view()
        .test_id("nsh-replay-panel")
        .flex_1()
        .min_w_0()
        .min_h_0()
        .gap_2()
        .child(controls(
            computed(move || model.with(|view| choices(view, false))),
            Space::Points,
            Rc::new(dispatch),
        ))
        .child(bookmark_bar(model, bookmark_dispatch, on_composition))
        .child(
            list(
                move || model.with(|view| view.cards.len()),
                move |position| {
                    let series = computed(move || {
                        model.with(|view| view.cards.get(position.index()).cloned())
                    });
                    let cursor = computed(move || model.with(|view| view.playback));
                    let caption = computed(move || {
                        model.with(|view| {
                            series.with(|card| {
                                card.as_ref().map_or_else(ChartCaption::default, |card| {
                                    ChartCaption {
                                        title: series_title(view, card),
                                        readout: card.readout(view.playback),
                                        ..ChartCaption::default()
                                    }
                                })
                            })
                        })
                    });
                    view().p_2().child(chart_card(
                        caption,
                        ChartFrame::Plot {
                            footer: computed(|| true),
                            hover_overlay: computed(|| false),
                        },
                        plot(series, cursor),
                    ))
                },
            )
            // Keep the range actions pinned and let metadata scroll with the chart.
            .header(
                view()
                    .min_w_0()
                    .gap_1()
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                text(t("perf.replay.title")).text_color(move || theme().foreground),
                            )
                            .child(note(|| t("perf.replay.subtitle").to_owned(), || false)),
                    )
                    .child(when(
                        move || !retained.with(String::is_empty),
                        move || {
                            note(move || retained.get(), || false).test_id("nsh-replay-retained")
                        },
                    ))
                    .child(when(
                        move || !playback_status.with(String::is_empty),
                        move || {
                            note(move || playback_status.get(), || false)
                                .test_id("nsh-replay-playback-status")
                        },
                    ))
                    .child(when(
                        move || !loaded_at.with(String::is_empty),
                        move || {
                            note(move || loaded_at.get(), || false).test_id("nsh-replay-loaded-at")
                        },
                    ))
                    .child(when(
                        move || !status.with(String::is_empty),
                        move || {
                            note(
                                move || status.get(),
                                move || model.with(|view| view.read_failed()),
                            )
                            .test_id("nsh-replay-status")
                        },
                    )),
            )
            .test_id("nsh-replay-cards")
            .estimated_item_size(px(118.0))
            .flex_1()
            .min_w_0()
            .min_h_0(),
        )
}

/// The live header stays live. A disabled source has no dead replay button.
pub fn replay_entry(
    model: Memo<Arc<PerformanceReplayView>>,
    dispatch: impl Fn(PerformanceReplayAction) + 'static,
) -> impl IntoElement {
    let dispatch: Dispatch = Rc::new(dispatch);
    let startup = computed(move || model.with(|view| view.startup_notice().unwrap_or_default()));
    view()
        .min_w_0()
        .child(when(
            move || model.with(|view| view.capability == ApplicationHistoryCapability::Available),
            move || {
                controls(
                    computed(move || model.with(|view| choices(view, false))),
                    Space::Points,
                    dispatch.clone(),
                )
            },
        ))
        .child(when(
            move || !startup.with(String::is_empty),
            move || {
                note(move || startup.get(), || false)
                    .number_of_lines(1)
                    .truncate()
            },
        ))
}

/// Mount one allocated terminal line using the shared series caption,
/// control, and graph ink. Only drawing the actual trace is a cell concern.
pub fn terminal_replay_row(
    model: Signal<Rc<ViewModel>>,
    cell: Memo<ReplayCell>,
    columns: impl Fn() -> usize + Clone + 'static,
    row_height: Points,
    dispatch: impl Fn(PerformanceReplayAction) + 'static,
) -> impl IntoElement {
    let controls_row = move || cell.with(|row| matches!(row, ReplayCell::Controls(_)));
    let series_row = move || cell.with(|row| matches!(row, ReplayCell::Series { .. }));
    let fitted = computed(move || {
        model.with(|view| cell.with(|row| row.text(&view.performance_replay, columns())))
    });
    let accent = computed(move || {
        let index = cell.with(|row| match row {
            ReplayCell::Series { index, .. } => Some(*index),
            _ => None,
        })?;
        model.with(|view| {
            view.performance_replay
                .cards
                .get(index)
                .map(|card| card.accent())
        })
    });
    let dispatch: Dispatch = Rc::new(dispatch);
    let is_trace = move || {
        cell.with(|row| {
            matches!(
                row,
                ReplayCell::Series {
                    part: ReplayPart::Trace,
                    ..
                }
            )
        })
    };
    view()
        .h(row_height)
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .overflow_hidden()
        .child(when(controls_row, move || {
            controls(
                computed(move || {
                    cell.with(|row| match row {
                        ReplayCell::Controls(items) => items.clone(),
                        _ => Vec::new(),
                    })
                }),
                Space::Cells(row_height),
                dispatch.clone(),
            )
        }))
        .child(when(series_row, move || {
            chart_card(
                computed(move || ChartCaption {
                    title: if is_trace() {
                        String::new()
                    } else {
                        fitted.get()
                    },
                    ..ChartCaption::default()
                }),
                ChartFrame::Inline(row_height),
                text(move || {
                    if is_trace() {
                        fitted.get()
                    } else {
                        String::new()
                    }
                })
                .number_of_lines(1)
                .min_w_0()
                .text_color(move || chart_ink(accent.get())),
            )
        }))
        .child(when(
            move || !controls_row() && !series_row(),
            move || {
                note(
                    move || fitted.get(),
                    move || {
                        cell.with(|row| matches!(row, ReplayCell::Notice { warning: true, .. }))
                    },
                )
                .number_of_lines(1)
            },
        ))
}
