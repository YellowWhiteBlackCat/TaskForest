//! Desktop paint adapter for the shared read-only replay card.

use std::sync::Arc;

use nsh_core::prelude::*;
use taskforest_core::core::history::HistoryReplayPlayback;
use taskmanager_nsh_surface::bridge::chart_cards::Traces;
use taskmanager_nsh_surface::bridge::performance_replay::ReplaySeries;
use taskmanager_nsh_surface::ui::performance::chart_ink;
use taskmanager_nsh_surface::ui::primitives::{chrome_metrics_context, scaled_extent};

use super::paint::TracePaint;

pub(in crate::root) fn replay_plot(
    series: Memo<Option<Arc<ReplaySeries>>>,
    playback: Memo<HistoryReplayPlayback>,
) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    let size = signal((0.0_f32, 0.0_f32));
    canvas(move || {
        series.with(|current| {
            playback.with(|cursor| {
                current.as_ref().map_or_else(Painter::new, |card| {
                    let (width, height) = size.get();
                    let mut drawing = Traces::single(&card.samples).draw_range(
                        card.axis,
                        width,
                        height,
                        card.samples.len(),
                        None,
                    );
                    if cursor.has_span()
                        && width.is_finite()
                        && height.is_finite()
                        && width > 0.0
                        && height > 0.0
                    {
                        let x = width * cursor.fraction();
                        drawing = drawing
                            .begin_path()
                            .line_width(1.0)
                            .move_to(x, 0.0)
                            .line_to(x, height)
                            .stroke();
                    }
                    drawing
                })
            })
        })
    })
    .test_id("nsh-replay-trace")
    .h(move || scaled_extent(metrics, 72.0))
    .w_full()
    .min_w_0()
    .text_color(move || chart_ink(series.with(|card| card.as_ref().map(|card| card.accent()))))
    .on_layout(move |bounds: &Bounds<Points>| size.set((bounds.size.width.0, bounds.size.height.0)))
}
