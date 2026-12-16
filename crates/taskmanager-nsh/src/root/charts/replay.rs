//! Desktop paint adapter for the shared read-only replay card.

use std::sync::Arc;

use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::chart_cards::Traces;
use taskmanager_nsh_surface::bridge::performance_replay::ReplaySeries;
use taskmanager_nsh_surface::ui::performance::chart_ink;

use super::paint::TracePaint;

pub(in crate::root) fn replay_plot(series: Memo<Option<Arc<ReplaySeries>>>) -> impl IntoElement {
    let size = signal((0.0_f32, 0.0_f32));
    canvas(move || {
        series.with(|current| {
            current.as_ref().map_or_else(Painter::new, |card| {
                let (width, height) = size.get();
                Traces::single(&card.samples).draw_range(
                    card.axis,
                    width,
                    height,
                    card.samples.len(),
                    None,
                )
            })
        })
    })
    .test_id("nsh-replay-trace")
    .h(px(72.0))
    .w_full()
    .min_w_0()
    .text_color(move || chart_ink(series.with(|card| card.as_ref().map(|card| card.accent()))))
    .on_layout(move |bounds: &Bounds<Points>| size.set((bounds.size.width.0, bounds.size.height.0)))
}
