//! Right-side detail card for the selected Performance device.
//!
//! Renders optional heading (suppressed in pinned desktop layout where the
//! main header already shows the device name and model), vital line,
//! standardized left/right key-value rows, and optional typed status footer
//! inside a shared [`surface_card`].

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::ViewModel;
use taskmanager_nsh_surface::ui::primitives::{
    continuation_row, font_weight, icon_row, section_heading, surface_card,
};
use taskmanager_shell::presentation::missing_value;
use taskmanager_shell::viewmodel::StatGroup;
use taskmanager_theme::tokens::{FONT_WEIGHT_BOLD, FONT_WEIGHT_HEADER};
use taskmanager_ui_contract::{FactTone, IconId};

pub(super) fn detail_view(model: Signal<ViewModel>, show_header: bool) -> impl IntoElement {
    // DENSITY: the rail's job is to show as many facts as the viewport can
    // hold. The card spends the smallest inset that still separates its
    // content from the window edge, and every fact row is one bounded line
    // (see `icon_row`), so a rail of N facts occupies N lines and no more.
    let mut card = surface_card().w_full().gap(px(2.0)).p_2();
    if show_header {
        card = card.child(
            view()
                .flex_col()
                .gap(px(2.0))
                .pb_2()
                .border_b_1()
                .border_color(move || theme().border)
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.perf_detail
                                .as_ref()
                                .map_or_else(String::new, |detail| detail.title.clone())
                        })
                    })
                    .selectable(true)
                    .font_weight(font_weight(FONT_WEIGHT_BOLD))
                    .text_color(move || theme().foreground),
                )
                .child(when(
                    move || {
                        model.with(|vm| {
                            vm.perf_detail
                                .as_ref()
                                .is_some_and(|d| !d.subtitle.is_empty())
                        })
                    },
                    move || {
                        text(move || {
                            model.with(|vm| {
                                vm.perf_detail
                                    .as_ref()
                                    .map_or_else(String::new, |detail| detail.subtitle.clone())
                            })
                        })
                        .selectable(true)
                        .text_color(move || theme().muted_foreground)
                    },
                )),
        );
    }
    card.child(when(
        move || model.with(|vm| vm.perf_detail.as_ref().is_some_and(|d| d.vital.is_some())),
        move || {
            text(move || {
                model.with(|vm| {
                    vm.perf_detail
                        .as_ref()
                        .and_then(|d| d.vital.clone())
                        .unwrap_or_default()
                })
            })
            .selectable(true)
            .font_weight(font_weight(FONT_WEIGHT_HEADER))
            .text_color(move || theme().chart_1)
        },
    ))
    .child(
        view()
            .flex_col()
            .gap_2()
            .w_full()
            .min_w_0()
            .child(stat_group(model, StatGroup::Live))
            .child(stat_group(model, StatGroup::Spec)),
    )
    .child(when(
        move || {
            model.with(|vm| {
                vm.perf_detail
                    .as_ref()
                    .and_then(|d| d.footer.as_deref())
                    .is_some_and(|f| !f.is_empty())
            })
        },
        move || {
            text(move || {
                model.with(|vm| {
                    vm.perf_detail
                        .as_ref()
                        .and_then(|d| d.footer.clone())
                        .unwrap_or_default()
                })
            })
            .selectable(true)
            .pt_1()
            .text_color(move || theme().muted_foreground)
        },
    ))
}

/// One section of the detail card: the live readings above, the device's
/// fixed facts below. A section with no row is not painted, so a device
/// without specifications does not gain an empty heading.
///
/// The section is a compact metric list: a tinted icon anchor, the fact's
/// label, and the value on a shared right edge. One row per fact spends far
/// less height than a two-column card grid, so more of the rail is visible
/// before the fold, and the icon lets the eye find a reading by shape.
///
/// DENSITY CONTRACT: every row — a labelled fact or a label-less continuation
/// of the fact above it — comes from the shared [`icon_row`] family and is
/// bounded by `FACT_ROW_HEIGHT`. Nothing here adds per-family sections or a
/// second row style: the owner carries only `StatGroup::Live` and
/// `StatGroup::Spec`, so those are the only breaks in the rail.
/// One mounted fact row: (index, icon, tone, label, value, continuation).
type DetailFactRow = (
    usize,
    Option<IconId>,
    Option<FactTone>,
    String,
    String,
    bool,
);

fn stat_group(model: Signal<ViewModel>, group: StatGroup) -> impl IntoElement {
    let rows = computed(move || {
        model.with(|vm| {
            vm.perf_detail
                .as_ref()
                .map(|detail| {
                    detail
                        .stats
                        .iter()
                        .enumerate()
                        .filter(|(_, row)| row.group() == group)
                        .map(|(index, row)| {
                            (
                                index,
                                row.icon(),
                                row.tone(),
                                row.label().to_owned(),
                                row.value().map_or_else(missing_value, str::to_owned),
                                row.is_continuation(),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    });
    when(
        move || !rows.with(Vec::is_empty),
        move || {
            view()
                .flex_col()
                .gap_1()
                .min_w_0()
                .child(section_heading(
                    move || {
                        if group == StatGroup::Live {
                            t("perf.section_live").to_owned()
                        } else {
                            t("perf.section_spec").to_owned()
                        }
                    },
                    None,
                ))
                .child(view().flex_col().w_full().min_w_0().child(each(
                    move || rows.get(),
                    |(index, _, _, _, _, _)| index.to_string(),
                    move |item: ReadSignal<DetailFactRow>, _: ReadSignal<usize>| {
                        when(
                            // A continuation is a detail line of the fact
                            // above it: no anchor, no label, the same right
                            // edge as the value it continues.
                            move || item.with(|row| row.5),
                            move || continuation_row(move || item.with(|row| row.4.clone())),
                        )
                        .otherwise(move || {
                            icon_row(
                                item.with(|row| row.1),
                                item.with(|row| row.2),
                                move || item.with(|row| row.3.clone()),
                                move || item.with(|row| row.4.clone()),
                            )
                        })
                    },
                )))
        },
    )
}
