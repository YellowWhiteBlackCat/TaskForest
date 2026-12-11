//! Dual-headline chart block for disk/network detail pages.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::chart_button;
use super::paint::{CHART_H, CHART_W, DualLanes, draw_dual_series_with_hover, hover_index};
use super::publish;
use crate::bridge::{ChartKind, HoverTexts, ProcRow, SharedSession, ViewModel, borrow_session};

/// Dual-headline chart bindings (GPUI disk/network pages): primary lane
/// solid, secondary lane dashed, aggregate lane dotted under the shared
/// peak so directions stay directly comparable.
pub(super) struct DualSpec {
    pub(super) label_key: &'static str,
    pub(super) dialog: ChartKind,
    pub(super) peak: fn(&ViewModel) -> f32,
    pub(super) primary: fn(&ViewModel) -> &Vec<f32>,
    pub(super) secondary: fn(&ViewModel) -> &Vec<f32>,
    pub(super) aggregate: fn(&ViewModel) -> &Vec<f32>,
    pub(super) visible: fn(&ViewModel) -> bool,
    pub(super) stroke: fn() -> nsh_core::element::AdaptiveColor,
    pub(super) primary_label_key: &'static str,
    pub(super) secondary_label_key: &'static str,
    pub(super) readout: fn(&HoverTexts) -> String,
}

pub(super) fn dual_block(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
    spec: DualSpec,
) -> impl IntoElement {
    let DualSpec {
        label_key,
        dialog,
        peak,
        primary,
        secondary,
        aggregate,
        visible,
        stroke,
        primary_label_key,
        secondary_label_key,
        readout,
    } = spec;
    let dual_model = bar_model;
    when(move || visible(&dual_model.get()), {
        let block_session = bar_session.clone();
        let block_model = bar_model;
        let block_rows = bar_rows;
        let block_search = bar_search;
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(chart_button(
                    block_session.clone(),
                    block_model,
                    block_rows,
                    block_search,
                    label_key,
                    dialog,
                ))
                .child(
                    canvas(move || {
                        let bound = dual_model.get();
                        let hover_text = bound.hover_texts.as_ref().map(readout);
                        draw_dual_series_with_hover(
                            DualLanes {
                                primary: primary(&bound),
                                secondary: secondary(&bound),
                                aggregate: aggregate(&bound),
                            },
                            peak(&bound),
                            CHART_W,
                            CHART_H,
                            bound.chart_hover,
                            hover_text.as_deref(),
                        )
                    })
                    .w(px(CHART_W))
                    .h(px(CHART_H))
                    .bg(move || theme().card)
                    .text_color(stroke)
                    .on_mouse_move({
                        let hover_session = block_session.clone();
                        move |event: &MouseEvent| {
                            let len = primary(&block_model.get()).len();
                            let index = hover_index(event.position.x.0, CHART_W, len);
                            {
                                let mut guard = borrow_session(&hover_session);
                                guard.set_chart_hover(index);
                            }
                            publish(&hover_session, block_model, block_rows, block_search);
                        }
                    })
                    .on_mouse_leave({
                        let hover_session = block_session.clone();
                        move |_event: &MouseEvent| {
                            {
                                let mut guard = borrow_session(&hover_session);
                                guard.set_chart_hover(None);
                            }
                            publish(&hover_session, block_model, block_rows, block_search);
                        }
                    }),
                )
                .child(
                    text(format!(
                        "{} · {}",
                        t(primary_label_key),
                        t(secondary_label_key)
                    ))
                    .text_color(move || theme().foreground),
                )
        }
    })
}
