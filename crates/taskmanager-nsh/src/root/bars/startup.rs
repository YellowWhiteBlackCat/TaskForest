//! Startup-page conditional bars: the status-filter pill row, the
//! degraded-source explanation, and the boot critical-chain timeline
//! (graphical duration bars plus untimed/collapsed lines, mirroring
//! GPUI's waterfall block).

use nsh_base::theme;
use nsh_core::SvgPaint;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::RefreshRequest;
use taskmanager_application::i18n::t;
use taskmanager_shell::StartupStatusFilter;

use super::publish;
use taskmanager_nsh_surface::bridge::{
    BootSegmentView, PageKind, ProcRow, SharedSession, ViewModel, borrow_session,
};

/// Status-filter pills over the Startup list (shell-owned filter
/// vocabulary; labels are the owner's localized strings).
pub(crate) fn startup_filter_rows(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let row_model = bar_model;
    when(move || row_model.get().page == PageKind::Startup, {
        let list_model = bar_model;
        let press_session_outer = bar_session.clone();
        move || {
            let press_session = press_session_outer.clone();
            view().flex_row().flex_wrap().gap_2().child(each(
                move || StartupStatusFilter::ALL.to_vec(),
                |filter| filter.key().to_owned(),
                move |item: ReadSignal<StartupStatusFilter>, _index: ReadSignal<usize>| {
                    let press_session = press_session.clone();
                    crate::root::action_button()
                        .test_id(&format!(
                            "nsh-startup-filter-{}",
                            item.get_untracked().key()
                        ))
                        .selected(move || {
                            list_model.with(|model| model.startup_filter == item.get().key())
                        })
                        .on_press({
                            let press_session = press_session.clone();
                            move || {
                                let filter = item.get();
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.set_startup_filter(filter);
                                }
                                publish(&press_session, bar_model, bar_rows, bar_search);
                            }
                        })
                        .child(
                            text(move || {
                                let filter = item.get();
                                let marker = if list_model.get().startup_filter == filter.key() {
                                    "▸ "
                                } else {
                                    ""
                                };
                                format!("{marker}{}", filter.label())
                            })
                            .text_color(move || theme().foreground),
                        )
                },
            ))
        }
    })
}

/// Degraded-source explanation line under the Startup list controls,
/// with the Refresh retry affordance when the owner policy allows it.
pub(crate) fn startup_source_notice_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let notice_model = bar_model;
    when(
        move || {
            let bound = notice_model.get();
            bound.page == PageKind::Startup && bound.startup_source_notice.is_some()
        },
        {
            let text_model = bar_model;
            let retry_session = bar_session.clone();
            let retry_model = bar_model;
            let retry_rows = bar_rows;
            let retry_search = bar_search;
            move || {
                view()
                    .flex_row()
                    .gap_2()
                    .child(
                        text(move || {
                            text_model
                                .get()
                                .startup_source_notice
                                .clone()
                                .unwrap_or_default()
                        })
                        .text_color(move || theme().foreground),
                    )
                    .child(when(move || retry_model.get().startup_source_retryable, {
                        let press_session = retry_session.clone();
                        move || {
                            crate::root::action_button()
                                .on_press({
                                    let press_session = press_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.request_refresh(RefreshRequest::Startup);
                                        }
                                        publish(
                                            &press_session,
                                            retry_model,
                                            retry_rows,
                                            retry_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("common.refresh"))
                                        .text_color(move || theme().foreground),
                                )
                        }
                    }))
            }
        },
    )
}

/// GPUI waterfall bar viewport width/height (points) and minimum bar.
const WATERFALL_BAR_W: f32 = 360.0;
const WATERFALL_BAR_H: f32 = 8.0;
const WATERFALL_MIN_BAR_PX: f32 = 2.0;

/// Boot critical-chain timeline: GPUI's waterfall header (title + total
/// span), one duration-bar row per measured segment, then the
/// untimed/collapsed text lines.
pub(crate) fn startup_boot_timeline_bar(
    _bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    _bar_rows: Signal<Vec<ProcRow>>,
    _bar_search: Signal<String>,
) -> impl IntoElement {
    let boot_model = bar_model;
    when(
        move || {
            let bound = boot_model.get();
            bound.page == PageKind::Startup && bound.startup_evidence.is_some()
        },
        {
            let text_model = bar_model;
            let segment_model = bar_model;
            let line_model = bar_model;
            move || {
                view()
                    .flex_col()
                    .gap_2()
                    .test_id("nsh-startup-boot")
                    .child(
                        text(move || {
                            text_model.with(|model| {
                                model
                                    .startup_evidence
                                    .as_ref()
                                    .map_or_else(String::new, |evidence| evidence.caption())
                            })
                        })
                        .text_color(move || theme().foreground),
                    )
                    .child(
                        text(move || {
                            text_model.with(|model| model.startup_boot_title().unwrap_or_default())
                        })
                        .text_color(move || theme().foreground),
                    )
                    .child(each(
                        move || segment_model.get().startup_boot_segments.clone(),
                        |segment: &BootSegmentView| segment.unit.clone(),
                        move |item: ReadSignal<BootSegmentView>, _index: ReadSignal<usize>| {
                            view()
                                .flex_row()
                                .gap_2()
                                .child(
                                    text(move || item.get().unit.clone())
                                        .text_color(move || theme().foreground),
                                )
                                .child(
                                    canvas(move || {
                                        let segment = item.get();
                                        Painter::new()
                                            .fill_style_from_view(SvgPaint::CurrentColor)
                                            .fill_rect(
                                                0.0,
                                                0.0,
                                                (segment.fraction * WATERFALL_BAR_W)
                                                    .max(WATERFALL_MIN_BAR_PX),
                                                WATERFALL_BAR_H,
                                            )
                                    })
                                    .w(px(WATERFALL_BAR_W))
                                    .h(px(WATERFALL_BAR_H))
                                    .bg(move || theme().card),
                                )
                                .child(
                                    text(move || item.with(BootSegmentView::duration_label))
                                        .text_color(move || theme().foreground),
                                )
                        },
                    ))
                    .child(each(
                        move || line_model.get().startup_boot_lines.clone(),
                        |line: &String| line.clone(),
                        move |item: ReadSignal<String>, _index: ReadSignal<usize>| {
                            text(move || item.get()).text_color(move || theme().foreground)
                        },
                    ))
            }
        },
    )
}

/// The full, read-only evidence document is the same text as the terminal
/// inspector, not a new capture or background request.
pub(in crate::root) fn startup_boot_report(
    _session: SharedSession,
    model: Signal<ViewModel>,
    _rows: Signal<Vec<ProcRow>>,
    _search: Signal<String>,
) -> impl IntoElement {
    when(
        move || model.with(|vm| vm.startup_boot_open()),
        move || {
            text(move || {
                model.with(|vm| {
                    vm.startup_boot_text()
                        .unwrap_or_else(|| t("startup.evidence_unavailable").to_owned())
                })
            })
            .selectable(true)
            .text_color(move || theme().foreground)
        },
    )
}
