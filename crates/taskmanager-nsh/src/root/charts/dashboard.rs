//! The graphical adapter of a shared System history plot. Its sample
//! window and physical units are owned by DashboardCard.
use nsh_base::theme;
use nsh_core::MouseEvent;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::TimelineMetric;
use taskmanager_nsh_surface::bridge::ViewModel;
use taskmanager_nsh_surface::bridge::chart_cards::Traces;
use taskmanager_nsh_surface::ui::performance::chart_ink;
use taskmanager_nsh_surface::ui::primitives::{
    chrome_metrics_context, resolve_color, scaled_extent,
};

use super::paint::{TracePaint, draw_backdrop};

pub(in crate::root) fn dashboard_plot(
    model: Signal<ViewModel>,
    metric: TimelineMetric,
) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    let bounds = signal((0.0_f32, 0.0_f32));
    let pointer = signal(None::<f32>);
    let hover = computed(move || {
        let x = pointer.get()?;
        model.with(|vm| {
            let card = vm.dashboard.as_ref()?.card(metric)?;
            Traces::single(&card.samples).offset_at(x, bounds.get().0, card.samples.len())
        })
    });
    let status = computed(move || {
        model.with(|vm| {
            vm.dashboard
                .as_ref()
                .and_then(|view| view.card(metric))
                .map_or(Some("dashboard.unavailable"), |card| {
                    Traces::single(&card.samples).status_key()
                })
        })
    });
    let ink = move || {
        chart_ink(model.with(|vm| {
            vm.dashboard
                .as_ref()
                .and_then(|view| view.card(metric))
                .map(|card| card.ink())
        }))
    };
    view()
        .relative()
        .w_full()
        .min_w_0()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().background)
        .overflow_hidden()
        .child(
            canvas(move || {
                model.with(|vm| {
                    let Some(view) = &vm.dashboard else {
                        return Painter::new();
                    };
                    let Some(card) = view.card(metric) else {
                        return Painter::new();
                    };
                    let (width, height) = bounds.get();
                    draw_backdrop(
                        Traces::single(&card.samples),
                        [0.0, card.y_ceiling()],
                        width,
                        height,
                        card.samples.len(),
                        resolve_color(chart_ink(Some(card.ink()))),
                        0.0,
                    )
                })
            })
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::None)
            .text_color(ink),
        )
        .child(
            canvas(move || {
                model.with(|vm| {
                    let Some(view) = &vm.dashboard else {
                        return Painter::new();
                    };
                    let Some(card) = view.card(metric) else {
                        return Painter::new();
                    };
                    let samples = &card.samples;
                    let (width, height) = bounds.get();
                    let highlight = hover.get().or_else(|| {
                        if view.selection.metric != metric {
                            return None;
                        }
                        let readout = card.readout(view.selection.statistic)?;
                        samples
                            .len()
                            .checked_sub(readout.sample_index.saturating_add(1))
                    });
                    Traces::single(samples).draw(
                        card.y_ceiling(),
                        width,
                        height,
                        samples.len(),
                        highlight,
                    )
                })
            })
            .test_id(&format!("nsh-system-plot-{}", metric.id()))
            .w_full()
            .h(move || scaled_extent(metrics, 140.0))
            .min_w_0()
            .text_color(ink)
            .on_layout(move |frame: &Bounds<Points>| {
                bounds.set((frame.size.width.0, frame.size.height.0))
            })
            .on_mouse_move(move |event: &MouseEvent| pointer.set(Some(event.position.x.0)))
            .on_mouse_leave(move |_: &MouseEvent| pointer.set(None)),
        )
        .child(when(
            move || status.get().is_some() || hover.get().is_some(),
            move || {
                view()
                    .absolute()
                    .top_0()
                    .w_full()
                    .items_center()
                    .pointer_events(PointerEvents::None)
                    .child(
                        text(move || {
                            if let Some(offset) = hover.get() {
                                return model.with(|vm| {
                                    vm.dashboard
                                        .as_ref()
                                        .and_then(|view| view.card(metric))
                                        .map_or_else(String::new, |card| {
                                            card.format_value(
                                                Traces::single(&card.samples).at(offset)[0],
                                            )
                                        })
                                });
                            }
                            status.get().map_or("", t).to_owned()
                        })
                        .text_color(move || theme().muted_foreground),
                    )
            },
        ))
}
