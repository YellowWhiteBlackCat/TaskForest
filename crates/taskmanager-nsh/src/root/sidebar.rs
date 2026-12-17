//! A single keyed device list, displayed as either a rail or a compact
//! horizontal strip. Both forms keep the visibility and reorder controls.

use nsh_base::theme;
use nsh_core::element::ImageSrc;
use nsh_core::geometry::px;
use nsh_core::keymap::{Key, Keystroke, Modifiers};
use nsh_core::prelude::*;
use nsh_core::{AccessibilityActionDef, AccessibilityRole, AccessibilityValue, KeyCapture, KeyEvent};
use taskmanager_application::i18n::t;
use taskmanager_assets::{asset_bytes, icon_path};
use taskmanager_nsh_surface::bridge::{
    ProcRow, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, SharedSession, SidebarDeviceView, ViewModel,
    borrow_session,
};
use taskmanager_ui_contract::presentation::{
    budget::PerformancePageBudget, vocabulary::PERFORMANCE_SLOT_GAP,
};
use taskmanager_ui_contract::COLUMN_WIDTH_KEYBOARD_STEP;

use super::publish;

fn device_icon_path(key: &str) -> &'static str {
    match key.split_once(':').map(|(prefix, _)| prefix).unwrap_or(key) {
        "cpu" => icon_path::CPU,
        "memory" => icon_path::MEMORY,
        "disk" => icon_path::DISK,
        "network" => icon_path::NETWORK,
        "gpu" => icon_path::GPU,
        // GPUI uses the Health glyph for both dynamic health channels.
        "battery" | "fan" => icon_path::HEALTH,
        _ => icon_path::PROCESS,
    }
}

fn device_icon(key: &str) -> AnyElement {
    let path = device_icon_path(key);
    match asset_bytes(path).and_then(|bytes| std::str::from_utf8(bytes).ok()) {
        Some(markup) => image(ImageSrc::svg_markup(markup))
            .w(px(18.0))
            .h(px(18.0))
            .into_element(),
        None => view().w(px(18.0)).h(px(18.0)).into_element(),
    }
}

pub(super) fn device_sidebar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    budget: Memo<PerformancePageBudget>,
) -> impl IntoElement {
    let start = session.clone();
    let drag = session.clone();
    let release = session.clone();
    let cancel = session.clone();
    let key_session = session.clone();
    let accessibility_session = session.clone();
    view()
        .test_id("nsh-device-sidebar")
        .flex_row()
        .flex_shrink_0()
        .w(move || px(budget.get().sidebar_width))
        .min_h_0()
        .child(
            view()
                .flex_1()
                .flex_col()
                .min_w_0()
                .min_h_0()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(t("sidebar.devices"))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(move || theme().foreground),
                        )
                        .child(edit_button(session.clone(), model, rows, search)),
                )
                .child(
                    scroll()
                        .flex_1()
                        .min_h_0()
                        .child(device_list(session, model, rows, search, false)),
                ),
        )
        .child(
            view()
                .test_id("nsh-device-resize")
                .w(px(PERFORMANCE_SLOT_GAP))
                .flex_shrink_0()
                .items_center()
                .focusable(true)
                .role(AccessibilityRole::Adjustable)
                .accessibility_label(Some(SharedString::from(t("sidebar.resize"))))
                .accessibility_value(move || {
                    let now = model.with(|vm| {
                        vm.sidebar_width
                            .clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH)
                    });
                    Some(AccessibilityValue {
                        min: Some(SIDEBAR_MIN_WIDTH),
                        max: Some(SIDEBAR_MAX_WIDTH),
                        now: Some(now),
                        text: Some(format!("{now:.0} px").into()),
                    })
                })
                .accessibility_actions(vec![
                    AccessibilityActionDef {
                        name: "increment".into(),
                        label: None,
                    },
                    AccessibilityActionDef {
                        name: "decrement".into(),
                        label: None,
                    },
                ])
                .on_accessibility_action(move |name: &str| {
                    let delta = match name {
                        "increment" => COLUMN_WIDTH_KEYBOARD_STEP,
                        "decrement" => -COLUMN_WIDTH_KEYBOARD_STEP,
                        _ => return,
                    };
                    resize_sidebar_by(
                        &accessibility_session,
                        model,
                        rows,
                        search,
                        delta,
                    );
                })
                .capture_keys(move || {
                    KeyCapture::keys([
                        Keystroke {
                            modifiers: Modifiers::default(),
                            key: Key::Left,
                        },
                        Keystroke {
                            modifiers: Modifiers::default(),
                            key: Key::Right,
                        },
                    ])
                })
                .on_key_down(move |event: &KeyEvent| {
                    if event.modifiers != Modifiers::default() {
                        return;
                    }
                    let delta = match event.key.as_ref() {
                        "ArrowLeft" => -COLUMN_WIDTH_KEYBOARD_STEP,
                        "ArrowRight" => COLUMN_WIDTH_KEYBOARD_STEP,
                        _ => return,
                    };
                    resize_sidebar_by(&key_session, model, rows, search, delta);
                })
                .cursor(Cursor::ColResize)
                .claim_touches(TouchClaim::on_start())
                .keep_touches(true)
                .on_responder_grant(move |event: &ResponderEvent| {
                    borrow_session(&start).begin_sidebar_drag_at(
                        event.page.x.0,
                        budget.get_untracked().sidebar_width,
                    );
                })
                .on_responder_move(move |event: &ResponderEvent| {
                    borrow_session(&drag).drag_sidebar_to(event.page.x.0);
                    publish(&drag, model, rows, search);
                })
                .on_responder_release(move |_: &ResponderEvent| {
                    borrow_session(&release).end_sidebar_drag();
                    publish(&release, model, rows, search);
                })
                .on_responder_terminate(move |_: &ResponderEvent| {
                    borrow_session(&cancel).cancel_sidebar_drag();
                    publish(&cancel, model, rows, search);
                })
                .child(view().w(px(1.0)).h_full().bg(move || theme().muted)),
        )
}

fn resize_sidebar_by(
    session: &SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    delta: f32,
) {
    borrow_session(session).resize_sidebar_by(delta);
    publish(session, model, rows, search);
}

pub(super) fn device_strip(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    view()
        .test_id("nsh-device-strip")
        .flex_row()
        .items_center()
        .gap_2()
        .min_w_0()
        .flex_shrink_0()
        .child(scroll().horizontal().flex_1().min_w_0().child(device_list(
            session.clone(),
            model,
            rows,
            search,
            true,
        )))
        .child(edit_button(session, model, rows, search))
}

fn edit_button(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    let editing = move || model.with(|vm| vm.sidebar_edit);
    nsh_base::button()
        .test_id("nsh-sidebar-edit")
        .selected(editing)
        .on_press(move || {
            borrow_session(&session).toggle_sidebar_edit();
            publish(&session, model, rows, search);
        })
        .child(
            text(move || {
                t(if editing() {
                    "common.close"
                } else {
                    "sidebar.edit_devices"
                })
            })
            .text_color(move || theme().foreground),
        )
}

fn device_list(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    strip: bool,
) -> impl IntoElement {
    let list = if strip {
        view().flex_row()
    } else {
        view().flex_col().w_full()
    };
    list.gap_2().child(each(
        move || model.with(|vm| vm.sidebar_devices.clone()),
        |row: &SidebarDeviceView| row.key.clone(),
        move |item: ReadSignal<SidebarDeviceView>, _: ReadSignal<usize>| {
            let pick = session.clone();
            let edit = session.clone();
            let selected = move || {
                model.with(|vm| {
                    item.with(|row| vm.selected_device.as_deref().unwrap_or("cpu") == row.key)
                })
            };
            let heading = view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(device_icon(&item.get_untracked().key))
                .child(
                    text(move || item.with(|row| row.title.clone()))
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(move || theme().foreground),
                );
            let mut content = view()
                .flex_col()
                .min_w_0()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(move || {
                    if selected() {
                        theme().secondary
                    } else {
                        theme().card
                    }
                })
                .child(heading);
            if strip {
                content = content.max_w(px(220.0));
            } else {
                content = content
                    .w_full()
                    .child(
                        text(move || item.with(|row| row.cap1.clone()))
                            .truncate()
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        text(move || item.with(|row| row.cap2.clone()))
                            .truncate()
                            .text_color(move || theme().foreground),
                    )
                    .child(when(
                        move || item.with(|row| !row.spark.is_empty()),
                        move || {
                            text(move || item.with(|row| row.spark.clone()))
                                .truncate()
                                .text_color(move || theme().chart_1)
                        },
                    ));
            }
            view()
                .flex_col()
                .min_w_0()
                .flex_shrink_0()
                .child(
                    nsh_base::button()
                        .test_id(&format!(
                            "nsh-device-{}",
                            item.with_untracked(|row| row.key.clone())
                        ))
                        .selected(selected)
                        .on_press(move || {
                            item.with_untracked(|row| {
                                borrow_session(&pick).select_device(&row.key)
                            });
                            publish(&pick, model, rows, search);
                        })
                        .child(content),
                )
                .child(when(
                    move || model.with(|vm| vm.sidebar_edit),
                    move || edit_controls(edit.clone(), model, rows, search, item),
                ))
        },
    ))
}

fn edit_controls(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    item: ReadSignal<SidebarDeviceView>,
) -> impl IntoElement {
    let toggle = session.clone();
    let reorder = move |up: bool| {
        let press = session.clone();
        nsh_base::button()
            .on_press(move || {
                item.with_untracked(|row| borrow_session(&press).move_device(&row.key, up));
                publish(&press, model, rows, search);
            })
            .child(text(if up { "↑" } else { "↓" }).text_color(move || theme().foreground))
    };
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            nsh_base::button()
                .test_id(&format!(
                    "nsh-visibility-{}",
                    item.with_untracked(|row| row.key.clone())
                ))
                .on_press(move || {
                    item.with_untracked(|row| {
                        borrow_session(&toggle).toggle_device_override(&row.key)
                    });
                    publish(&toggle, model, rows, search);
                })
                .child(
                    text(move || {
                        t(if item.with(|row| row.visible) {
                            "sidebar.hide_device"
                        } else {
                            "sidebar.show_device"
                        })
                    })
                    .text_color(move || theme().foreground),
                ),
        )
        .child(reorder(true))
        .child(reorder(false))
}


#[cfg(test)]
mod tests {
    use super::device_icon_path;
    use taskmanager_assets::icon_path;

    #[test]
    fn dynamic_health_rows_use_the_gpui_health_glyph() {
        assert_eq!(device_icon_path("battery:BAT0"), icon_path::HEALTH);
        assert_eq!(device_icon_path("fan:cpu_fan"), icon_path::HEALTH);
    }

    #[test]
    fn unknown_sidebar_rows_keep_the_process_fallback() {
        assert_eq!(device_icon_path("other:unknown"), icon_path::PROCESS);
    }
}
