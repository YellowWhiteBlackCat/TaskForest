//! One NSH visual card around host-provided plot primitives. A terminal
//! line and a graphical canvas take different space, not different metrics.
pub mod directory_usage;
pub mod gpu_composition;
pub mod memory_composition;
pub mod replay;
pub mod smart;

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use crate::bridge::chart_cards::{ChartCard, ChartCursor, ChartRow};
use taskmanager_shell::presentation::gpu_engine_rows::GpuEngineRowsAction;

use taskmanager_theme::tokens::{FONT_WEIGHT_MEDIUM, FONT_WEIGHT_NORMAL};

use crate::bridge::{ChartKind, ViewModel};
use crate::ui::primitives::{
    BadgeTone, badge, chrome_metrics_context, font_weight, paint_card_separation, paint_card_sheen,
    read_metrics, share_bar,
};

/// Label the action offered by the shared GPU request presentation.
#[must_use]
pub fn gpu_engine_action_label(action: GpuEngineRowsAction) -> Option<&'static str> {
    match action {
        GpuEngineRowsAction::Enable => Some("gpu.enable_per_engine"),
        GpuEngineRowsAction::Disable => Some("common.disable"),
        GpuEngineRowsAction::Reauthorize => Some("gpu.engines_reauthorize"),
        GpuEngineRowsAction::Recheck => Some("gpu.engines_recheck"),
        GpuEngineRowsAction::None => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartCaption {
    pub title: String,
    pub status_key: Option<&'static str>,
    pub readout: String,
    /// The card's newest observed share of its scale, so a card can draw a
    /// proportion bar beside its numbers (the btop/htop per-core pattern).
    /// `None` when the card holds no observation.
    pub utilization_share: Option<f32>,
    /// The card's current value alone, for a compact cell that shows the
    /// number beside its bar instead of a window summary.
    pub current_value: String,
}

impl ChartCaption {
    #[must_use]
    pub fn for_card(card: Option<ChartCard<'_>>, hover: Option<usize>) -> Self {
        card.map_or_else(Self::default, |card| {
            let status_key = card.status_key();
            let readout = card.readout(hover);
            let utilization_share = card.utilization_share();
            let current_value = card.current_value();
            Self {
                title: card.title.into_owned(),
                status_key,
                readout,
                utilization_share,
                current_value,
            }
        })
    }
}

/// Placement constraints supplied by the host. The card's text/status
/// and ink roles stay in the component rather than in either backend.
#[derive(Clone, Copy)]
pub enum ChartFrame {
    Plot {
        footer: Memo<bool>,
        hover_overlay: Memo<bool>,
    },
    Inline(Points),
    /// A compact cell that shows its number beside a proportion bar of the
    /// card's newest observed share.
    Utilization {
        height: Points,
    },
}

pub fn chart_card(
    caption: Memo<ChartCaption>,
    frame: ChartFrame,
    plot: impl IntoElement + 'static,
) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    let base = view()
        .w_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .bg(move || theme().card);
    match frame {
        ChartFrame::Inline(height) => {
            let heading = text(move || caption.with(|c| c.title.clone()))
                .number_of_lines(1)
                .truncate()
                .min_w_0()
                .flex_1()
                .text_color(move || theme().foreground);
            base.flex_row()
                .items_center()
                .h(height)
                .child(heading)
                .child(plot)
        }
        ChartFrame::Utilization { height: _ } => {
            // The btop/htop per-core pattern: the number names the cell and
            // a proportion bar shows the share at a glance, so a reader sees
            // which core is hot without reading every percentage.
            let share = move || caption.with(|c| c.utilization_share);
            // The cell is narrow: the value leads and the core label sits
            // beside it, so a percentage is never clipped by a long title.
            let value = text(move || caption.with(|c| c.current_value.clone()))
                .flex_shrink_0()
                .number_of_lines(1)
                .tabular_nums()
                .text_size(move || read_metrics(metrics).caption_font)
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().foreground);
            let heading = text(move || caption.with(|c| c.title.clone()))
                .min_w_0()
                .flex_1()
                .truncate()
                .number_of_lines(1)
                .text_size(move || read_metrics(metrics).micro_font)
                .text_color(move || theme().muted_foreground);
            base.flex_col()
                .relative()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .rounded_lg()
                .style_with(paint_card_sheen)
                .style_with(paint_card_separation)
                .child(plot)
                .child(
                    view()
                        .absolute()
                        .top(px(3.0))
                        // The compact core cell is the narrowest caption in
                        // the product: spend only the breathing room the
                        // value row needs so the shared GHz/°C spelling keeps
                        // its full text at the 1152px viewport.
                        .left(px(4.0))
                        .right(px(4.0))
                        .pointer_events(PointerEvents::None)
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(value)
                        .child(heading),
                )
                .child(
                    view()
                        .absolute()
                        .bottom(px(4.0))
                        .left(px(4.0))
                        .right(px(4.0))
                        .pointer_events(PointerEvents::None)
                        .child(when(
                            move || share().is_some(),
                            move || {
                                let fraction = move || share().unwrap_or(0.0);
                                share_bar(fraction, move || theme().chart_1).h(px(3.0))
                            },
                        )),
                )
        }
        ChartFrame::Plot {
            footer,
            hover_overlay,
        } => {
            let live_badge =
                move || caption.with(|c| c.readout.split(" · ").next().unwrap_or("").to_owned());
            base.flex_col()
                .relative()
                .flex_1()
                .rounded_lg()
                .style_with(paint_card_sheen)
                .style_with(paint_card_separation)
                .child(plot)
                .child(when(
                    move || !footer.get() && !hover_overlay.get(),
                    move || {
                        view()
                            .absolute()
                            .top(px(3.0))
                            .left(px(7.0))
                            .right(px(7.0))
                            .pointer_events(PointerEvents::None)
                            .flex_row()
                            .items_center()
                            .child(
                                text(move || caption.with(|c| c.title.clone()))
                                    .number_of_lines(1)
                                    .truncate()
                                    .tabular_nums()
                                    .text_size(move || read_metrics(metrics).micro_font)
                                    .font_weight(font_weight(FONT_WEIGHT_NORMAL))
                                    .text_color(move || theme().foreground),
                            )
                    },
                ))
                .child(when(
                    move || footer.get(),
                    move || {
                        view()
                            .absolute()
                            .top(px(6.0))
                            .left(px(10.0))
                            .right(px(10.0))
                            .pointer_events(PointerEvents::None)
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                text(move || caption.with(|c| c.title.clone()))
                                    .number_of_lines(1)
                                    .truncate()
                                    .text_size(move || read_metrics(metrics).caption_font)
                                    .text_color(move || theme().muted_foreground),
                            )
                            .child(when(
                                move || !live_badge().is_empty(),
                                move || badge(live_badge, BadgeTone::Accent),
                            ))
                    },
                ))
                .child(when(
                    move || caption.with(|c| c.status_key.is_some()),
                    move || {
                        view()
                            .absolute()
                            .inset_0()
                            .pointer_events(PointerEvents::None)
                            .items_center()
                            .justify_center()
                            .child(
                                text(move || caption.with(|c| c.status_key.map_or("", t)))
                                    .text_color(move || theme().muted_foreground),
                            )
                    },
                ))
                .child(when(
                    move || footer.get(),
                    move || {
                        view()
                            .absolute()
                            .bottom(px(6.0))
                            .left(px(8.0))
                            .right(px(8.0))
                            .pointer_events(PointerEvents::None)
                            .flex_row()
                            .child(
                                view()
                                    .px_2()
                                    .py(px(1.5))
                                    .rounded_full()
                                    .bg(move || theme().card.opacity(0.86))
                                    .border_1()
                                    .border_color(move || theme().border.opacity(0.35))
                                    .child(
                                        text(move || caption.with(|c| c.readout.clone()))
                                            .number_of_lines(1)
                                            .truncate()
                                            .tabular_nums()
                                            .text_size(move || read_metrics(metrics).caption_font)
                                            .text_color(move || theme().foreground),
                                    ),
                            )
                    },
                ))
                .child(when(
                    move || hover_overlay.get(),
                    move || {
                        // The floor layout does not grow a footer under the pointer.
                        view()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .px(px(7.0))
                            .py(px(3.0))
                            .pointer_events(PointerEvents::None)
                            .bg(move || theme().card)
                            .child(
                                text(move || caption.with(|c| c.readout.clone()))
                                    .number_of_lines(1)
                                    .truncate()
                                    .tabular_nums()
                                    .text_size(move || read_metrics(metrics).micro_font)
                                    .text_color(move || theme().foreground),
                            )
                    },
                ))
        }
    }
}

#[must_use]
pub fn chart_ink(kind: Option<ChartKind>) -> AdaptiveColor {
    match kind {
        Some(ChartKind::Memory) => theme().chart_2,
        Some(ChartKind::Gpu) => theme().chart_3,
        Some(ChartKind::Network) => theme().chart_4,
        Some(ChartKind::Disk) => theme().chart_5,
        _ => theme().chart_1,
    }
}

/// One pre-budgeted terminal line of a real card. The cell adapter
/// resolves block glyphs from the same sample slots used by the canvas.
pub fn terminal_chart_row(
    model: Signal<Rc<ViewModel>>,
    row: ChartRow,
    available_columns: impl Fn() -> usize + 'static,
    row_height: Points,
) -> impl IntoElement {
    terminal_chart_row_with_cursor(
        model,
        row,
        || ChartCursor::Live,
        available_columns,
        row_height,
    )
}

/// One terminal chart row with the shared sample cursor. The host only owns
/// cursor state and cell geometry; sample bounds, gaps and measured labels are
/// resolved by the shared chart owner used by both NSH backends.
pub fn terminal_chart_row_with_cursor(
    model: Signal<Rc<ViewModel>>,
    row: ChartRow,
    cursor: impl Fn() -> ChartCursor + 'static,
    available_columns: impl Fn() -> usize + 'static,
    row_height: Points,
) -> impl IntoElement {
    let parts =
        computed(move || model.with(|vm| row.resolve_at(vm, available_columns(), cursor())));
    let caption = computed(move || ChartCaption {
        title: parts.with(|p| p.heading.clone()),
        ..ChartCaption::default()
    });
    chart_card(
        caption,
        ChartFrame::Inline(row_height),
        text(move || {
            parts.with(|p| {
                if p.trace.is_empty() {
                    String::new()
                } else {
                    format!("  {}", p.trace)
                }
            })
        })
        .number_of_lines(1)
        .min_w_0()
        .text_color(move || {
            use crate::bridge::chart_cards::PerformanceCharts;
            chart_ink(model.with(|vm| {
                PerformanceCharts::new(vm)
                    .card(row.card)
                    .and_then(|c| c.accent)
            }))
        }),
    )
}
