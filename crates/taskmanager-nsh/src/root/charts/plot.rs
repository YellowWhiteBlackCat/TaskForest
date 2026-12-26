//! Canvas adapter to the shared NSH card: measured points, paint
//! operations and local pointer motion are the only desktop concerns.
use nsh_core::MouseEvent;
use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::ViewModel;
use taskmanager_nsh_surface::bridge::chart_cards::{
    ChartCard, ChartId, ChartTier, PerformanceCharts,
};
use taskmanager_nsh_surface::ui::performance::{ChartCaption, ChartFrame, chart_card, chart_ink};
use taskmanager_nsh_surface::ui::primitives::{
    chrome_metrics_context, read_metrics, resolve_color,
};

use super::paint::{TracePaint, draw_backdrop};

/// The caption shown at the current pointer position. Non-compact cards own a
/// footer (or a hover strip) that renders `readout`, already carrying the
/// hovered value and its measured instant from the shared card owner. A
/// compact per-core cell owns no footer, so its headline number swaps to the
/// hovered sample; a gap has no reading and says so with the shared dash.
pub(super) fn caption_for(
    card: Option<ChartCard<'_>>,
    hover: Option<usize>,
    mini: bool,
) -> ChartCaption {
    let hovered = if mini {
        hover.and_then(|offset| {
            let card = card.as_ref()?;
            Some(card.format_value(card.traces.at(offset)[0]))
        })
    } else {
        None
    };
    let mut caption = ChartCaption::for_card(card, hover);
    if let Some(value) = hovered {
        caption.current_value = value;
    }
    caption
}

pub(super) fn plot_view(
    model: Signal<ViewModel>,
    id: ChartId,
    footer: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    let frame = signal((0.0_f32, 0.0_f32));
    let pointer = signal(None::<f32>);
    let footer = computed(footer);
    let top_pad = move || {
        let m = read_metrics(metrics);
        if footer.get() {
            m.caption_font.0 * 1.65 + 4.0
        } else {
            m.micro_font.0 * 1.5 + 3.0
        }
    };
    let hover = computed(move || {
        let x = pointer.get()?;
        // Compact core cells have a stable minimum grid width. Keep hover
        // useful even if the canvas host has not delivered its first layout
        // callback yet; the mounted cell will replace this with its measured
        // width as soon as layout completes.
        let width = frame.get().0.max(132.0);
        model.with(|vm| {
            let card = PerformanceCharts::new(vm).card(id)?;
            card.traces.offset_at(x, width, card.capacity)
        })
    });
    let caption = computed(move || {
        // Read the source signal here rather than depending on the derived
        // hover memo: mounted synthetic pointer events invalidate signals, but
        // a memo-to-memo dependency can otherwise leave the caption stale.
        let hover = pointer.get().and_then(|x| {
            let width = frame.get().0.max(132.0);
            model.with(|vm| {
                let card = PerformanceCharts::new(vm).card(id)?;
                card.traces.offset_at(x, width, card.capacity)
            })
        });
        let mini = id.tier() == ChartTier::Mini;
        model.with(|vm| caption_for(PerformanceCharts::new(vm).card(id), hover, mini))
    });
    let backdrop = canvas(move || {
        let (width, height) = frame.get();
        model.with(|vm| {
            PerformanceCharts::new(vm)
                .card(id)
                .map_or_else(Painter::new, |card| {
                    let tint = resolve_color(chart_ink(card.accent));
                    draw_backdrop(
                        card.traces,
                        card.axis(),
                        width,
                        height,
                        card.capacity,
                        tint,
                        top_pad(),
                    )
                })
        })
    })
    .absolute()
    .inset_0()
    .text_color(move || {
        chart_ink(model.with(|vm| PerformanceCharts::new(vm).card(id).and_then(|c| c.accent)))
    });
    let graph = canvas(move || {
        let (width, height) = frame.get();
        model.with(|vm| {
            PerformanceCharts::new(vm)
                .card(id)
                .map_or_else(Painter::new, |card| {
                    card.traces.draw_range_padded(
                        card.axis(),
                        width,
                        height,
                        card.capacity,
                        hover.get(),
                        top_pad(),
                    )
                })
        })
    })
    .flex_1()
    .w_full()
    .min_h_0()
    .min_w_0()
    .text_color(move || {
        chart_ink(model.with(|vm| PerformanceCharts::new(vm).card(id).and_then(|c| c.accent)))
    });
    let plot_layer = view()
        .test_id(match id {
            ChartId::Headline => "nsh-chart-headline",
            ChartId::Detached => "nsh-chart-detached",
            ChartId::CpuCore(_) => "nsh-chart-core",
            ChartId::GpuEngine(_) => "nsh-chart-engine",
            _ => "nsh-chart-companion",
        })
        .relative()
        .pointer_events(PointerEvents::Auto)
        .on_layout(move |bounds: &Bounds<Points>| {
            frame.set((bounds.size.width.0, bounds.size.height.0));
        })
        .on_mouse_move(move |event: &MouseEvent| pointer.set(Some(event.position.x.0)))
        .on_mouse_leave(move |_: &MouseEvent| pointer.set(None))
        .flex_1()
        .w_full()
        .min_h_0()
        .min_w_0()
        .child(backdrop)
        .child(graph);
    let hover_overlay = computed(move || !footer.get() && hover.get().is_some());
    let chart_frame = if id.tier() == ChartTier::Mini {
        // The per-core cell is small: it names the core and shows the share
        // as a proportion bar instead of a full plot with its own chrome.
        ChartFrame::Utilization {
            height: Points::ZERO,
        }
    } else {
        ChartFrame::Plot {
            footer,
            hover_overlay,
        }
    };
    chart_card(caption, chart_frame, plot_layer)
}
