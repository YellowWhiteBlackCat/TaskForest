//! Freeze the rendered chart at the user's request. The preview and the
//! clipboard always consume the same SVG, even after a new sample arrives.
use std::fmt::Write;
use std::sync::Arc;

use nsh_base::theme;
use nsh_core::element::ImageSrc;
use nsh_core::file_dialog::{FileDialog, FileFilter};
use nsh_core::prelude::*;
use taskmanager_app_host::save_chart_svg;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::ViewModel;
use taskmanager_nsh_surface::bridge::chart_cards::{ChartCard, ChartId, PerformanceCharts};
use taskmanager_nsh_surface::ui::performance::chart_ink;
use taskmanager_nsh_surface::ui::primitives::{icon_glyph, resolve_color, style_action_button};
use taskmanager_shell::presentation::ChartSlots;
use taskmanager_ui_contract::IconId;

use super::paint::PlotAxis;

/// The exported plot's frame inside the 960×320 document: the same
/// right-anchored 900 px slot grid the screen paints, with a title band
/// above and a caption band below. Both the curve and the hover marker on
/// screen read [`PlotAxis`]; the export uses the very same mapping.
const PLOT_LEFT: f32 = 30.0;
const PLOT_WIDTH: f32 = 900.0;
const PLOT_TOP: f32 = 48.0;
const PLOT_BASELINE: f32 = 276.0;

#[derive(PartialEq)]
pub(super) struct Preview {
    svg: String,
    caption: String,
}

fn xml(value: &str) -> String {
    value.chars().filter(|c| matches!(*c, ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')).collect::<String>()
        .replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn document(card: ChartCard<'_>, ink: Hsla, paper: Hsla, label: Hsla) -> Option<Preview> {
    let domain = card.axis();
    if card.status_key() == Some("dashboard.unavailable")
        || !domain[1].is_finite()
        || domain[1] <= domain[0]
    {
        return None;
    }
    let axis = PlotAxis::new(domain, PLOT_BASELINE, PLOT_TOP);
    let capacity = card.capacity.max(card.traces.span());
    let mut body = String::new();
    for (samples, dash) in [
        (card.traces.aggregate, "2 3"),
        (card.traces.secondary, "6 4"),
        (card.traces.primary, "none"),
    ] {
        let slots = ChartSlots::new(samples.len(), capacity, PLOT_WIDTH);
        let mut path = String::new();
        let mut connected = false;
        for (index, &sample) in samples.iter().enumerate() {
            if !sample.is_finite() {
                connected = false;
                continue;
            }
            let x = PLOT_LEFT + slots.x(index);
            let y = axis.y(sample);
            if !connected && !samples.get(index + 1).is_some_and(|v| v.is_finite()) {
                let _ = write!(body, r#"<circle cx="{x:.2}" cy="{y:.2}" r="2"/>"#);
                continue;
            }
            let op = if connected { 'L' } else { 'M' };
            let _ = write!(path, "{op}{x:.2} {y:.2}");
            connected = true;
        }
        if !path.is_empty() {
            let _ = write!(
                body,
                r#"<path fill="none" stroke-dasharray="{dash}" d="{path}"/>"#
            );
        }
    }
    if body.is_empty() {
        return None;
    }
    let caption = format!("{} · {}", card.title, card.readout(None));
    let title = xml(&card.title);
    let summary = xml(&card.readout(None));
    let ink = ink.to_hex();
    let paper = paper.to_hex();
    let label = label.to_hex();
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="320" viewBox="0 0 960 320"><title>{title}</title><desc>{summary}</desc><rect width="960" height="320" fill="{paper}"/><g fill="{label}"><text x="30" y="28">{title}</text><text x="30" y="305">{summary}</text></g><g stroke="{ink}" fill="{ink}" stroke-width="2">{body}</g></svg>"#
    );
    Some(Preview { svg, caption })
}

pub(super) type Snapshot = Signal<Option<Arc<Preview>>>;

pub(super) fn freeze(model: Signal<ViewModel>, id: ChartId) -> Option<Arc<Preview>> {
    model.with_untracked(|vm| {
        let card = PerformanceCharts::new(vm).card(id)?;
        let ink = resolve_color(chart_ink(card.accent));
        document(
            card,
            ink,
            resolve_color(theme().card),
            resolve_color(theme().foreground),
        )
        .map(Arc::new)
    })
}

pub(super) fn button(model: Signal<ViewModel>, id: ChartId, preview: Snapshot) -> impl IntoElement {
    style_action_button(nsh_base::button())
        .test_id(if id == ChartId::Detached {
            "nsh-detached-export-svg"
        } else {
            "nsh-chart-export-svg"
        })
        .disabled(move || {
            preview.with(Option::is_some)
                || model.with(|vm| {
                    PerformanceCharts::new(vm)
                        .card(id)
                        .is_none_or(|card| card.status_key().is_some())
                })
        })
        .on_press(move || preview.set(freeze(model, id)))
        .child(icon_glyph(
            IconId::Export,
            || px(13.0),
            || theme().foreground,
        ))
        .child(text(t("perf.chart.export_svg")).text_color(move || theme().foreground))
}

fn save_button(
    frozen: Arc<Preview>,
    live: bool,
    busy: Signal<bool>,
    feedback: Signal<&'static str>,
) -> impl IntoElement {
    style_action_button(nsh_base::button())
        .test_id("nsh-svg-save")
        .disabled(move || !live || busy.get())
        .on_press(move || {
            if !live || busy.get_untracked() {
                return;
            }
            busy.set(true);
            feedback.set("");
            let snapshot = frozen.clone();
            spawn(async move {
                let dialog = FileDialog::new()
                    .file_name("taskforest-chart.svg")
                    .filter(FileFilter::new("SVG", ["svg"]))
                    .title(t("perf.chart.save_svg"));
                let key = match dialog.save_file().await {
                    Ok(None) => "",
                    Err(_) => "perf.chart.save_failed",
                    Ok(Some(path)) => {
                        let result = blocking(move || save_chart_svg(&path, &snapshot.svg)).await;
                        if matches!(result, Ok(Ok(()))) {
                            "perf.chart.saved_svg"
                        } else {
                            "perf.chart.save_failed"
                        }
                    }
                };
                let _ = feedback.try_set(key);
                let _ = busy.try_set(false);
            });
        })
        .child(text(t("perf.chart.save_svg")).text_color(move || theme().foreground))
}

pub(super) fn panel(preview: Snapshot, live: bool) -> AnyElement {
    let Some(frozen) = preview.get_untracked() else {
        return view().into_element();
    };
    let feedback = signal(if live { "" } else { "perf.chart.preview_only" });
    let busy = signal(false);
    view()
        .test_id("nsh-svg-preview")
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .gap_1()
        .child(
            text(frozen.caption.clone())
                .truncate()
                .number_of_lines(1)
                .text_color(move || theme().foreground),
        )
        .child(
            image(ImageSrc::svg_markup(&frozen.svg))
                .test_id("nsh-svg-image")
                .object_fit(ResizeMode::Contain)
                .flex_1()
                .min_h_0()
                .min_w_0()
                .w_full(),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(save_button(frozen.clone(), live, busy, feedback))
                .child(
                    style_action_button(nsh_base::button())
                        .test_id("nsh-svg-copy")
                        .disabled(move || !live || busy.get())
                        .on_press(move || {
                            if !live || busy.get_untracked() {
                                return;
                            }
                            busy.set(true);
                            let svg = frozen.svg.clone();
                            spawn(async move {
                                let key = match set_clipboard_text(svg).await {
                                    ClipboardWrite::Written => "hint.copied",
                                    ClipboardWrite::Requested => "about.copy_requested",
                                    ClipboardWrite::Failed => "perf.chart.copy_failed",
                                };
                                let _ = feedback.try_set(key);
                                let _ = busy.try_set(false);
                            });
                        })
                        .child(
                            text(t("perf.chart.copy_svg")).text_color(move || theme().foreground),
                        ),
                )
                .child(
                    style_action_button(nsh_base::button())
                        .test_id("nsh-svg-close")
                        .on_press(move || preview.set(None))
                        .child(text(t("common.close")).text_color(move || theme().foreground)),
                ),
        )
        .child(
            text(move || {
                if feedback.get().is_empty() {
                    ""
                } else {
                    t(feedback.get())
                }
            })
            .number_of_lines(1)
            .truncate()
            .text_color(move || theme().muted_foreground),
        )
        .into_element()
}

#[cfg(test)]
#[path = "../../../tests/headless/chart_export_tests.rs"]
mod tests;
