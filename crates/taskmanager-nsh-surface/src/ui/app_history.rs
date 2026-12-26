//! The 0.6.x history page as one NSH component. The host only supplies
//! the compact-column policy and line metrics, not a second replay UI.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::theme;
use nsh_core::geometry::{Bounds, Points, px};
use nsh_core::prelude::*;
use taskforest_core::core::history::HistoryWindow;
use taskmanager_application::i18n::{history_window_label, t};
use taskmanager_ui_contract::IconId;

use crate::bridge::app_history::{HistoryAction, HistoryRowView, HistoryView};
use crate::bridge::{
    LeaderboardAction, LeaderboardEvolutionView, SnapshotDiffAction, SnapshotDiffView,
};
use crate::ui::leaderboard::leaderboard_panel;
use crate::ui::primitives::{
    FACT_ROW_HEIGHT, FACT_ROW_TEST_ID, chrome_metrics_context, empty_state_card, font_weight,
    read_metrics, resolve_color, style_pill_button, surface_card,
};
use crate::ui::snapshot_diff::snapshot_diff_panel;
use crate::ui::sparkline::{SPARKLINE_HEIGHT, SparklineSamples, sparkline_painter};
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, FONT_WEIGHT_MEDIUM};

#[derive(Clone, Copy)]
enum Column {
    Application,
    Cpu,
    Memory,
    Count,
    Trend,
}

impl Column {
    const ALL: [Self; 5] = [
        Self::Application,
        Self::Cpu,
        Self::Memory,
        Self::Count,
        Self::Trend,
    ];

    fn label(self) -> &'static str {
        t(match self {
            Self::Application => "common.name",
            Self::Cpu => "history.application.peak_cpu",
            Self::Memory => "history.application.peak_memory",
            Self::Count => "history.application.peak_processes",
            Self::Trend => "history.application.cpu_trend",
        })
    }

    fn value(self, row: &HistoryRowView) -> String {
        match self {
            Self::Application => format!("{} · {}", row.name, row.identity_label),
            Self::Cpu => row.peak_cpu.clone(),
            Self::Memory => row.peak_memory.clone(),
            Self::Count => row.peak_processes.clone(),
            Self::Trend => row.trend.clone(),
        }
    }

    const fn numeric(self) -> bool {
        matches!(self, Self::Cpu | Self::Memory | Self::Count)
    }

    const fn desktop_flex_grow(self) -> f32 {
        if matches!(self, Self::Application) {
            2.0
        } else {
            1.0
        }
    }
}

/// Text export does not define another layout vocabulary or column order.
#[must_use]
pub fn record_text(row: &HistoryRowView) -> String {
    Column::ALL
        .into_iter()
        .map(|col| match col {
            Column::Application => col.value(row),
            _ => format!("{}: {}", col.label(), col.value(row)),
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[derive(Clone, Copy)]
pub struct HistoryLayout {
    pub compact: Memo<bool>,
    pub cell_height: Option<Points>,
    /// Whether the page's own band (title + window picker) rides on the
    /// shared title line.
    ///
    /// The desktop host has a title line to fill, so the band goes there
    /// and the history starts one row higher. The terminal has ONE
    /// heading cell and a fixed body budget: there the band stays in the
    /// body, because the terminal has no spare row to give away.
    pub band_on_title_line: bool,
}

type Apply = Rc<dyn Fn(HistoryAction)>;

pub fn app_history(
    model: Memo<Arc<HistoryView>>,
    snapshot_diff: Memo<Arc<SnapshotDiffView>>,
    leaderboard: Memo<Arc<LeaderboardEvolutionView>>,
    layout: HistoryLayout,
    apply: impl Fn(HistoryAction) + 'static,
    apply_diff: impl Fn(SnapshotDiffAction) + 'static,
    apply_leaderboard: impl Fn(LeaderboardAction) + 'static,
) -> impl IntoElement {
    let apply: Apply = Rc::new(apply);
    let apply_diff: Rc<dyn Fn(SnapshotDiffAction)> = Rc::new(apply_diff);
    let apply_leaderboard: Rc<dyn Fn(LeaderboardAction)> = Rc::new(apply_leaderboard);
    let diff_run = apply_diff.clone();
    let leaderboard_run = apply_leaderboard.clone();
    let diff_panel = when(
        move || !snapshot_diff.with(|view| view.empty),
        move || {
            let run = diff_run.clone();
            view().child(snapshot_diff_panel(snapshot_diff, move |action| {
                run(action)
            }))
        },
    );
    let leaderboard_section = when(
        move || !leaderboard.with(|view| view.empty),
        move || {
            let run = leaderboard_run.clone();
            view().child(leaderboard_panel(leaderboard, move |action| run(action)))
        },
    );
    let desktop = layout.cell_height.is_none();
    // The page's own window picker rides on the shared title line: a page
    // that spends a row on its own controls loses a row of history.
    let band = app_history_band_view(model, layout, apply.clone());
    let body = view()
        .flex_col()
        .min_w_0()
        .gap_3()
        .child(when(
            move || !layout.band_on_title_line,
            move || band.clone(),
        ))
        .child(diff_panel)
        .child(leaderboard_section)
        .child(when(
            move || model.with(|vm| vm.refreshing),
            move || {
                text(move || model.with(|vm| vm.refreshing_label()))
                    .text_color(move || theme().muted_foreground)
            },
        ))
        .child(when(
            move || model.with(|vm| vm.notice.is_some()),
            move || {
                if desktop {
                    empty_state_card(
                        IconId::History,
                        || t("history.application.title").to_owned(),
                        move || model.with(|vm| vm.notice.clone().unwrap_or_default()),
                    )
                    .into_element()
                } else {
                    text(move || model.with(|vm| vm.notice.clone().unwrap_or_default()))
                        .text_color(move || theme().muted_foreground)
                        .into_element()
                }
            },
        ))
        .child(when(
            move || model.with(|vm| !vm.rows.is_empty()),
            move || {
                let list_content = view()
                    .flex_col()
                    .min_w_0()
                    .child(when(
                        move || !layout.compact.get(),
                        move || {
                            column_line(
                                |col| col.label().to_owned(),
                                None::<fn() -> TrendColumn>,
                                layout,
                                true,
                            )
                        },
                    ))
                    .child(each(
                        move || model.with(|vm| vm.rows.clone()),
                        |row: &HistoryRowView| row.id.clone(),
                        move |row: ReadSignal<HistoryRowView>, _| {
                            view().min_w_0().child(
                                when(
                                    move || layout.compact.get(),
                                    move || {
                                        text(move || row.with(record_text))
                                            .text_color(move || theme().foreground)
                                            .selectable(true)
                                    },
                                )
                                .otherwise(move || {
                                    column_line(
                                        move |col| row.with(|vm| col.value(vm)),
                                        Some(move || {
                                            row.with(|vm| TrendColumn {
                                                ramp: vm.trend.clone(),
                                                samples: vm.trend_samples.clone(),
                                            })
                                        }),
                                        layout,
                                        false,
                                    )
                                }),
                            )
                        },
                    ));
                if desktop {
                    surface_card().w_full().p_2().child(list_content)
                } else {
                    list_content
                }
            },
        ));
    scroll()
        .test_id("nsh-history-page")
        .flex_1()
        .min_h_0()
        .min_w_0()
        .child(body)
}

/// The App History page's own band: its title and its window picker.
///
/// The shared chrome mounts this on the page's title line, so the history
/// itself starts one row higher.
pub fn app_history_band(
    model: Memo<Arc<HistoryView>>,
    layout: HistoryLayout,
    apply: impl Fn(HistoryAction) + 'static,
) -> impl IntoElement {
    let apply: Apply = Rc::new(apply);
    app_history_band_view(model, layout, apply)
}

/// The one builder for the App History band, shared by the title line and
/// the terminal body so both hosts render the same controls.
fn app_history_band_view(
    model: Memo<Arc<HistoryView>>,
    layout: HistoryLayout,
    apply: Apply,
) -> View {
    let compact = layout.compact;
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .min_w_0()
        .child(
            text(t("history.application.title"))
                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .children(HistoryWindow::ALL.map(|window| {
                    let is_selected = move || model.with(|vm| vm.window == window);
                    control(
                        window.i18n_key(),
                        move || {
                            if compact.get() {
                                window.compact_token()
                            } else {
                                history_window_label(window)
                            }
                        },
                        layout,
                        apply.clone(),
                        HistoryAction::SelectWindow(window),
                        is_selected,
                    )
                    .selected(is_selected)
                    .disabled(move || !model.with(|vm| vm.replay_enabled))
                }))
                .child(
                    control(
                        "nsh-history-refresh",
                        || t("perf.replay.refresh"),
                        layout,
                        apply.clone(),
                        HistoryAction::Refresh,
                        || false,
                    )
                    .disabled(move || !model.with(|vm| vm.replay_enabled)),
                ),
        )
        .child(page_controls(model, layout, apply))
}

fn control(
    id: &str,
    label: impl Fn() -> &'static str + 'static,
    layout: HistoryLayout,
    apply: Apply,
    action: HistoryAction,
    selected: impl Fn() -> bool + Copy + 'static,
) -> nsh_base::ButtonElement {
    let button = nsh_base::button()
        .test_id(id)
        .on_press(move || apply(action));
    if let Some(height) = layout.cell_height {
        button
            .min_w_0()
            .bg(move || {
                if selected() {
                    theme().secondary
                } else {
                    theme().card
                }
            })
            .rounded(move || theme().radius)
            .hover(|s| s.bg(move || theme().muted))
            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
            .h(height)
            .child(
                text(label)
                    .number_of_lines(1)
                    .text_color(move || theme().foreground),
            )
    } else {
        style_pill_button(button, selected).child(
            text(label)
                .number_of_lines(1)
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || {
                    if selected() {
                        theme().primary_foreground
                    } else {
                        theme().foreground
                    }
                }),
        )
    }
}

fn page_controls(
    model: Memo<Arc<HistoryView>>,
    layout: HistoryLayout,
    apply: Apply,
) -> impl IntoElement {
    when(
        move || model.with(|vm| vm.page_count > 1),
        move || {
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(
                    control(
                        "nsh-history-prev",
                        || t("prop.previous_page"),
                        layout,
                        apply.clone(),
                        HistoryAction::PreviousPage,
                        || false,
                    )
                    .disabled(move || model.with(|vm| vm.current_page == 0)),
                )
                .child(
                    text(move || {
                        model.with(|vm| format!("{}/{}", vm.current_page + 1, vm.page_count))
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    control(
                        "nsh-history-next",
                        || t("prop.next_page"),
                        layout,
                        apply.clone(),
                        HistoryAction::NextPage,
                        || false,
                    )
                    .disabled(move || {
                        model.with(|vm| vm.current_page.saturating_add(1) >= vm.page_count)
                    }),
                )
        },
    )
}

fn column_line(
    label: impl Fn(Column) -> String + Copy + 'static,
    trend: Option<impl Fn() -> TrendColumn + Copy + 'static>,
    layout: HistoryLayout,
    header: bool,
) -> impl IntoElement {
    let desktop = layout.cell_height.is_none();
    let metrics = chrome_metrics_context();
    let row = view()
        .flex_row()
        .gap_1()
        .min_w_0()
        .children(Column::ALL.map(|col| {
            let cell = text(move || label(col))
                .flex_1()
                .min_w_0()
                .number_of_lines(1)
                .selectable(!header)
                .text_color(move || {
                    if header {
                        theme().muted_foreground
                    } else {
                        theme().foreground
                    }
                })
                .when(desktop, |cell| cell.flex_grow(col.desktop_flex_grow()))
                .when(desktop && header, |cell| {
                    cell.text_size(move || read_metrics(metrics).caption_font)
                        .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                })
                .when(desktop && col.numeric(), |cell| cell.text_right())
                .when(desktop && col.numeric() && !header, |cell| {
                    cell.tabular_nums()
                });
            // The desktop paints the trend as a real curve; the cell-mode host
            // keeps its character-grid geometry and reads the same samples as
            // a compact ramp.
            if let Some(trend) = trend
                && matches!(col, Column::Trend)
                && !header
            {
                return if desktop {
                    trend_sparkline(trend().samples).into_element()
                } else {
                    text(move || trend().ramp())
                        .flex_1()
                        .min_w_0()
                        .number_of_lines(1)
                        .text_color(move || theme().foreground)
                        .into_element()
                };
            }
            cell.into_element()
        }));
    if let Some(height) = layout.cell_height {
        row.h(height)
    } else {
        row.test_id(FACT_ROW_TEST_ID).h(px(FACT_ROW_HEIGHT))
    }
}

/// The trend of one history row in both of its renderings: the drawn curve
/// for the desktop and the character ramp for the cell-mode host.
#[derive(Clone, Debug)]
struct TrendColumn {
    ramp: String,
    samples: Vec<f32>,
}

impl TrendColumn {
    fn ramp(&self) -> String {
        self.ramp.clone()
    }
}

/// The drawn inline trend of one history row: a real curve over the recent
/// samples, not a block ramp, so the shape of the trend is what the reader
/// sees.
fn trend_sparkline(samples: Vec<f32>) -> impl IntoElement {
    let width = signal(0.0_f32);
    canvas(move || {
        let measured = width.get();
        let window = SparklineSamples::bounded(&samples);
        sparkline_painter(
            &window,
            measured,
            SPARKLINE_HEIGHT,
            resolve_color(theme().chart_1),
        )
    })
    .test_id("nsh-history-trend")
    .flex_1()
    .min_w_0()
    .h(px(SPARKLINE_HEIGHT))
    .text_color(move || theme().chart_1)
    .on_layout(move |frame: &Bounds<Points>| {
        let measured = frame.size.width.0;
        if width.get_untracked() != measured {
            width.set(measured);
        }
    })
}

#[cfg(test)]
#[path = "../../tests/headless/app_history_mounted_tests.rs"]
mod tests;
