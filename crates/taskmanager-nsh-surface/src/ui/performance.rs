//! One NSH visual card around host-provided plot primitives. A terminal
//! line and a graphical canvas take different space, not different metrics.
pub mod directory_usage;
pub mod gpu_composition;
pub mod memory_composition;
pub mod replay;
pub mod smart;

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use crate::bridge::chart_cards::{ChartCard, ChartCursor, ChartRow};
use taskmanager_shell::presentation::gpu_engine_rows::GpuEngineRowsAction;

use crate::bridge::{ChartKind, ViewModel};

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChartCaption {
    pub title: String,
    pub status_key: Option<&'static str>,
    pub readout: String,
}

impl ChartCaption {
    #[must_use]
    pub fn for_card(card: Option<ChartCard<'_>>, hover: Option<usize>) -> Self {
        card.map_or_else(Self::default, |card| {
            let status_key = card.status_key();
            let readout = card.readout(hover);
            Self {
                title: card.title.into_owned(),
                status_key,
                readout,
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
}

pub fn chart_card(
    caption: Memo<ChartCaption>,
    frame: ChartFrame,
    plot: impl IntoElement + 'static,
) -> impl IntoElement {
    let heading = text(move || caption.with(|c| c.title.clone()))
        .number_of_lines(1)
        .truncate()
        .min_w_0()
        .flex_shrink_0()
        .text_color(move || theme().foreground);
    let base = view()
        .w_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .bg(move || theme().card)
        .child(heading);
    match frame {
        ChartFrame::Inline(height) => base.flex_row().items_center().h(height).child(plot),
        ChartFrame::Plot {
            footer,
            hover_overlay,
        } => base
            .flex_col()
            .relative()
            .flex_1()
            .child(plot)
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
                    scroll().horizontal().flex_shrink_0().min_w_0().child(
                        text(move || caption.with(|c| c.readout.clone()))
                            .text_color(move || theme().foreground),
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
                        .w_full()
                        .pointer_events(PointerEvents::None)
                        .bg(move || theme().card)
                        .child(
                            text(move || caption.with(|c| c.readout.clone()))
                                .text_color(move || theme().foreground),
                        )
                },
            )),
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
