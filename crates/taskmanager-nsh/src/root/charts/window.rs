//! Detached chart window: one series presented large in its own
//! native panel window, mirroring GPUI's detached chart windows.

use nsh_base::theme;
use nsh_core::desktop::WindowKind;
use nsh_core::element::desktop::{OpenChange, window};
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::hover_readout;
use super::paint::{draw_series_with_hover, hover_index};
use super::publish;
use crate::bridge::{ChartKind, ProcRow, SharedSession, ViewModel, borrow_session};

/// Detached chart window (the NSH equivalent of GPUI's detached chart
/// windows): a separate native panel window presenting one series.
pub(crate) fn chart_window(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let shown_model = bar_model;
    let content_session = bar_session.clone();
    let content_model = bar_model;
    let content_rows = bar_rows;
    let content_search = bar_search;
    let close_session = bar_session.clone();
    window()
        .id("taskforest-chart")
        .kind(WindowKind::Panel)
        .title(move || {
            shown_model
                .get()
                .chart_dialog
                .map_or_else(String::new, |info| info.title)
        })
        .default_size(size(px(940.0), px(380.0)))
        .open(move || shown_model.get().chart_dialog.is_some())
        .on_open_change(move |change: &OpenChange| {
            if !change.open {
                {
                    let mut guard = borrow_session(&close_session);
                    guard.close_chart();
                }
                publish(&close_session, bar_model, bar_rows, bar_search);
            }
        })
        .content(move || {
            chart_window_content(
                content_session.clone(),
                content_model,
                content_rows,
                content_search,
            )
        })
}

fn chart_window_content(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let shown_model = bar_model;
    let close_session = bar_session.clone();
    view()
        .flex_col()
        .gap_2()
        .bg(move || theme().card)
        .child(
            text(move || {
                shown_model
                    .get()
                    .chart_dialog
                    .map_or_else(String::new, |info| info.title)
            })
            .text_color(move || theme().foreground),
        )
        .child(
            canvas(move || {
                let bound = shown_model.get();
                bound
                    .chart_dialog
                    .as_ref()
                    .map_or_else(Painter::new, |info| {
                        draw_series_with_hover(
                            &info.series,
                            info.peak,
                            880.0,
                            300.0,
                            bound.chart_hover,
                            hover_readout(&bound, info.kind),
                        )
                    })
            })
            .w(px(880.0))
            .h(px(300.0))
            .bg(move || theme().card)
            .text_color(
                move || match shown_model.get().chart_dialog.map(|info| info.kind) {
                    Some(ChartKind::Memory) => theme().chart_2,
                    Some(ChartKind::Gpu) => theme().chart_3,
                    Some(ChartKind::Network) => theme().chart_4,
                    Some(ChartKind::Disk) => theme().chart_5,
                    _ => theme().chart_1,
                },
            )
            .on_mouse_move({
                let hover_session = close_session.clone();
                move |event: &MouseEvent| {
                    let len = shown_model
                        .get()
                        .chart_dialog
                        .map_or(0, |info| info.series.len());
                    let index = hover_index(event.position.x.0, 880.0, len);
                    {
                        let mut guard = borrow_session(&hover_session);
                        guard.set_chart_hover(index);
                    }
                    publish(&hover_session, bar_model, bar_rows, bar_search);
                }
            })
            .on_mouse_leave({
                let hover_session = close_session.clone();
                move |_event: &MouseEvent| {
                    {
                        let mut guard = borrow_session(&hover_session);
                        guard.set_chart_hover(None);
                    }
                    publish(&hover_session, bar_model, bar_rows, bar_search);
                }
            }),
        )
        .child(
            nsh_base::button()
                .on_press(move || {
                    {
                        let mut guard = borrow_session(&close_session);
                        guard.close_chart();
                    }
                    publish(&close_session, bar_model, bar_rows, bar_search);
                })
                .child(text(t("common.close")).text_color(move || theme().foreground)),
        )
}
