//! Canvas adapter to the shared NSH card: measured points, paint
//! operations and local pointer motion are the only desktop concerns.
use nsh_core::MouseEvent;
use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::ViewModel;
use taskmanager_nsh_surface::bridge::chart_cards::{ChartId, PerformanceCharts};
use taskmanager_nsh_surface::ui::performance::{ChartCaption, ChartFrame, chart_card, chart_ink};

use super::paint::TracePaint;

pub(super) fn plot_view(
    model: Signal<ViewModel>,
    id: ChartId,
    footer: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let frame = signal((0.0_f32, 0.0_f32));
    let pointer = signal(None::<f32>);
    let footer = computed(footer);
    let hover = computed(move || {
        let x = pointer.get()?;
        let width = frame.get().0;
        model.with(|vm| {
            let card = PerformanceCharts::new(vm).card(id)?;
            card.traces.offset_at(x, width, card.capacity)
        })
    });
    let caption = computed(move || {
        model.with(|vm| ChartCaption::for_card(PerformanceCharts::new(vm).card(id), hover.get()))
    });
    let graph = canvas(move || {
        let (width, height) = frame.get();
        model.with(|vm| {
            PerformanceCharts::new(vm)
                .card(id)
                .map_or_else(Painter::new, |card| {
                    card.traces
                        .draw(card.peak, width, height, card.capacity, hover.get())
                })
        })
    })
    .test_id(match id {
        ChartId::Headline => "nsh-chart-headline",
        ChartId::Detached => "nsh-chart-detached",
        ChartId::CpuCore(_) => "nsh-chart-core",
        ChartId::GpuEngine(_) => "nsh-chart-engine",
        _ => "nsh-chart-companion",
    })
    .flex_1()
    .w_full()
    .min_h_0()
    .min_w_0()
    .text_color(move || {
        chart_ink(model.with(|vm| PerformanceCharts::new(vm).card(id).and_then(|c| c.accent)))
    })
    .on_layout(move |bounds: &Bounds<Points>| {
        frame.set((bounds.size.width.0, bounds.size.height.0));
    })
    .on_mouse_move(move |event: &MouseEvent| pointer.set(Some(event.position.x.0)))
    .on_mouse_leave(move |_: &MouseEvent| pointer.set(None));
    let hover_overlay = computed(move || !footer.get() && hover.get().is_some());
    chart_card(
        caption,
        ChartFrame::Plot {
            footer,
            hover_overlay,
        },
        graph,
    )
}
