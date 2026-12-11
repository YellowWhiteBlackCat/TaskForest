//! Performance device sidebar of the NSH root: visible devices in
//! persisted order (owner visibility policy), owner-icon rows with
//! sparklines, click selection, an edit mode with visibility and
//! reorder affordances, and a right-edge width drag handle
//! persisting the owner sidebar width.

use nsh_base::theme;
use nsh_core::MouseEvent;
use nsh_core::element::ImageSrc;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_assets::{asset_bytes, icon_path};

use super::publish;
use crate::bridge::{ProcRow, SharedSession, SidebarDeviceView, ViewModel, borrow_session};

/// The owner SVG icon for one sidebar device key prefix.
fn device_icon(key: &str) -> AnyElement {
    let path = match key.split_once(':').map(|(prefix, _)| prefix).unwrap_or(key) {
        "cpu" => icon_path::CPU,
        "memory" => icon_path::MEMORY,
        "disk" => icon_path::DISK,
        "network" => icon_path::NETWORK,
        "gpu" => icon_path::GPU,
        _ => icon_path::PROCESS,
    };
    match asset_bytes(path).and_then(|bytes| std::str::from_utf8(bytes).ok()) {
        Some(markup) => image(ImageSrc::svg_markup(markup))
            .w(px(18.0))
            .h(px(18.0))
            .into_element(),
        None => view().w(px(18.0)).h(px(18.0)).into_element(),
    }
}

pub(super) fn device_sidebar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let width_model = bar_model;
    let list_model = bar_model;
    let list_session = bar_session.clone();
    let list_pub_model = bar_model;
    let list_pub_rows = bar_rows;
    let list_pub_search = bar_search;
    let edit_session = bar_session.clone();
    let move_session = bar_session.clone();
    let up_session = bar_session.clone();
    let up_model = bar_model;
    let up_rows = bar_rows;
    let up_search = bar_search;
    let handle_session = bar_session.clone();
    view()
        .flex_row()
        .gap_2()
        .on_mouse_move({
            let session = move_session.clone();
            move |event: &MouseEvent| {
                if event.pressed_button.is_some() {
                    {
                        let mut guard = borrow_session(&session);
                        guard.drag_sidebar_to(event.page_position.x.0);
                    }
                    publish(&session, bar_model, bar_rows, bar_search);
                }
            }
        })
        .on_mouse_up({
            let session = up_session.clone();
            move |_event: &MouseEvent| {
                {
                    let mut guard = borrow_session(&session);
                    guard.end_sidebar_drag();
                }
                publish(&session, up_model, up_rows, up_search);
            }
        })
        .child(
            view()
                .flex_col()
                .gap_2()
                .w(move || px(width_model.get().sidebar_width))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(t("sidebar.devices"))
                                .flex_1()
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            nsh_base::button()
                                .on_press({
                                    let press_session = edit_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.toggle_sidebar_edit();
                                        }
                                        publish(
                                            &press_session,
                                            list_pub_model,
                                            list_pub_rows,
                                            list_pub_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("sidebar.edit_devices"))
                                        .text_color(move || theme().foreground),
                                ),
                        ),
                )
                .child(scroll().h(px(520.0)).child(each(
                    move || list_model.get().sidebar_devices.clone(),
                    |row: &SidebarDeviceView| row.key.clone(),
                    {
                        let press_session = list_session.clone();
                        move |item: ReadSignal<SidebarDeviceView>, _index: ReadSignal<usize>| {
                            device_row(
                                press_session.clone(),
                                list_pub_model,
                                list_pub_rows,
                                list_pub_search,
                                item,
                            )
                        }
                    },
                ))),
        )
        .child(
            view()
                .w(px(12.0))
                .h(px(560.0))
                .bg(move || theme().muted)
                .on_press_down(move |event: &nsh_core::PressEvent| {
                    {
                        let mut guard = borrow_session(&handle_session);
                        guard.begin_sidebar_drag(event.page_position.x.0);
                    }
                    publish(&handle_session, bar_model, bar_rows, bar_search);
                }),
        )
}

fn device_row(
    press_session: SharedSession,
    list_pub_model: Signal<ViewModel>,
    list_pub_rows: Signal<Vec<ProcRow>>,
    list_pub_search: Signal<String>,
    item: ReadSignal<SidebarDeviceView>,
) -> impl IntoElement {
    let row = item.get();
    let edit = list_pub_model.get().sidebar_edit;
    let mut line = view()
        .flex_row()
        .items_center()
        .gap_2()
        .on_press({
            let press_session = press_session.clone();
            move || {
                let key = item.get().key;
                {
                    let mut guard = borrow_session(&press_session);
                    guard.select_device(&key);
                }
                publish(
                    &press_session,
                    list_pub_model,
                    list_pub_rows,
                    list_pub_search,
                );
            }
        })
        .child(device_icon(&row.key))
        .child(
            text(move || {
                let row = item.get();
                let marker =
                    if list_pub_model.get().selected_device.as_deref() == Some(row.key.as_str()) {
                        "▸"
                    } else {
                        " "
                    };
                if row.spark.is_empty() {
                    format!("{marker} {}\n{}\n{}", row.title, row.cap1, row.cap2)
                } else {
                    format!(
                        "{marker} {}\n{}\n{} {}",
                        row.title, row.cap1, row.cap2, row.spark
                    )
                }
            })
            .flex_1()
            .text_color(move || theme().foreground),
        );
    if edit {
        let key = row.key.clone();
        let visible = row.visible;
        line = line
            .child(
                nsh_base::button()
                    .on_press({
                        let press_session = press_session.clone();
                        let key = key.clone();
                        move || {
                            {
                                let mut guard = borrow_session(&press_session);
                                guard.toggle_device_override(&key);
                            }
                            publish(
                                &press_session,
                                list_pub_model,
                                list_pub_rows,
                                list_pub_search,
                            );
                        }
                    })
                    .child(
                        text(t(if visible {
                            "sidebar.hide_device"
                        } else {
                            "sidebar.show_device"
                        }))
                        .text_color(move || theme().foreground),
                    ),
            )
            .child(
                nsh_base::button()
                    .on_press({
                        let press_session = press_session.clone();
                        let key = key.clone();
                        move || {
                            {
                                let mut guard = borrow_session(&press_session);
                                guard.move_device(&key, true);
                            }
                            publish(
                                &press_session,
                                list_pub_model,
                                list_pub_rows,
                                list_pub_search,
                            );
                        }
                    })
                    .child(text("↑").text_color(move || theme().foreground)),
            )
            .child(
                nsh_base::button()
                    .on_press(move || {
                        {
                            let mut guard = borrow_session(&press_session);
                            guard.move_device(&key, false);
                        }
                        publish(
                            &press_session,
                            list_pub_model,
                            list_pub_rows,
                            list_pub_search,
                        );
                    })
                    .child(text("↓").text_color(move || theme().foreground)),
            );
    }
    line
}
