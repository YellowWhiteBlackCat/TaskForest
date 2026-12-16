//! Storage follow-up panels beneath the shared Performance chart cards.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{
    ProcRow, SharedSession, UsageEntryView, ViewModel, borrow_session,
};

use super::publish;
use super::selected_family;

/// Disk partition panel (GPUI lower band): header plus the bounded
/// partition body lines projected by the bridge.
pub(super) fn partition_panel(bar_model: Signal<ViewModel>) -> impl IntoElement {
    let panel_model = bar_model;
    when(
        move || {
            selected_family(&panel_model.get()) == "disk"
                && !panel_model.get().disk_partition_lines.is_empty()
        },
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(text(t("disk.partitions")).text_color(move || theme().foreground))
                .child(
                    text(move || panel_model.get().disk_partition_lines.join("\n"))
                        .text_color(move || theme().foreground),
                )
        },
    )
}

fn scan_button(
    label: String,
    root: String,
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    nsh_base::button()
        .on_press({
            let press_session = bar_session.clone();
            move || {
                {
                    let mut guard = borrow_session(&press_session);
                    guard.start_directory_scan(root.clone());
                }
                publish(&press_session, bar_model, bar_rows, bar_search);
            }
        })
        .child(text(label).text_color(move || theme().foreground))
}

/// Directory-usage panel: header plus the projected scan body lines
/// (mounts, status, totals, bounded entries), mount scan pills, the
/// cancel pill while scanning, and per-entry drill buttons (GPUI
/// `directory_usage_panel` interaction parity in text form).
pub(super) fn directory_usage_panel(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let panel_model = bar_model;
    when(
        move || {
            selected_family(&panel_model.get()) == "disk"
                && !panel_model.get().disk_usage_lines.is_empty()
        },
        {
            let mounts_session = bar_session.clone();
            let mounts_model = bar_model;
            let mounts_rows = bar_rows;
            let mounts_search = bar_search;
            let cancel_session = bar_session.clone();
            let cancel_model = bar_model;
            let cancel_rows = bar_rows;
            let cancel_search = bar_search;
            let drill_session = bar_session.clone();
            let drill_model = bar_model;
            let drill_rows = bar_rows;
            let drill_search = bar_search;
            let lines_model = bar_model;
            move || {
                let mounts_model_inner = mounts_model;
                view()
                    .flex_col()
                    .gap_2()
                    .child(text(t("disk.usage_analysis")).text_color(move || theme().foreground))
                    .child(
                        text(move || lines_model.get().disk_usage_lines.join("\n"))
                            .text_color(move || theme().foreground),
                    )
                    .child(each(
                        move || mounts_model_inner.get().disk_usage_mounts.clone(),
                        |mount: &String| mount.clone(),
                        {
                            let press_session = mounts_session.clone();
                            move |item: ReadSignal<String>, _index: ReadSignal<usize>| {
                                let mount = item.get();
                                scan_button(
                                    mount.clone(),
                                    mount,
                                    press_session.clone(),
                                    mounts_model,
                                    mounts_rows,
                                    mounts_search,
                                )
                            }
                        },
                    ))
                    .child(when(move || cancel_model.get().disk_usage_scanning, {
                        let press_session = cancel_session.clone();
                        move || {
                            nsh_base::button()
                                .on_press({
                                    let press_session = press_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.cancel_directory_scan();
                                        }
                                        publish(
                                            &press_session,
                                            cancel_model,
                                            cancel_rows,
                                            cancel_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("disk.usage_cancel"))
                                        .text_color(move || theme().foreground),
                                )
                        }
                    }))
                    .child(each(
                        move || {
                            drill_model
                                .get()
                                .disk_usage_entries
                                .into_iter()
                                .filter(|entry| entry.drill_root.is_some())
                                .collect::<Vec<UsageEntryView>>()
                        },
                        |entry: &UsageEntryView| entry.drill_root.clone().unwrap_or_default(),
                        {
                            let press_session = drill_session.clone();
                            move |item: ReadSignal<UsageEntryView>, _index: ReadSignal<usize>| {
                                let entry = item.get();
                                scan_button(
                                    format!("▸ {}", entry.label),
                                    entry.drill_root.clone().unwrap_or_default(),
                                    press_session.clone(),
                                    drill_model,
                                    drill_rows,
                                    drill_search,
                                )
                            }
                        },
                    ))
            }
        },
    )
}

/// SMART details affordance under the disk panels (GPUI's disk footer
/// action): opens the shared SMART dialog bar for the selected disk.
pub(super) fn smart_button(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let button_model = bar_model;
    when(
        move || selected_family(&button_model.get()) == "disk" && button_model.get().smart_visible,
        move || {
            nsh_base::button()
                .on_press({
                    let press_session = bar_session.clone();
                    move || {
                        {
                            let mut guard = borrow_session(&press_session);
                            guard.open_smart_details();
                        }
                        publish(&press_session, bar_model, bar_rows, bar_search);
                    }
                })
                .child(text(t("disk.smart_health")).text_color(move || theme().foreground))
        },
    )
}
