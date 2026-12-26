//! Storage follow-up panels beneath the shared Performance chart cards.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{ProcRow, SharedSession, ViewModel, borrow_session};
use taskmanager_nsh_surface::ui::performance::directory_usage::{
    DirectoryUsageAction, DirectoryUsageRow, directory_usage_rows,
};
use taskmanager_nsh_surface::ui::primitives::{
    inline_empty, section_heading, style_action_button, surface_card,
};
use taskmanager_ui_contract::IconId;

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
            surface_card()
                .w_full()
                .p_3()
                .gap_2()
                .child(section_heading(|| t("disk.partitions").to_owned(), None))
                .child(view().flex_col().gap_1().w_full().child(each(
                    move || panel_model.get().disk_partition_lines.clone(),
                    |line: &String| line.clone(),
                    move |line: ReadSignal<String>, _: ReadSignal<usize>| {
                        // A partition line is one fact: the icon marks
                        // it as a storage row and the text says what
                        // it is, instead of a wall of joined lines.
                        inline_empty(IconId::Disk, move || line.get())
                    },
                )))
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
) -> AnyElement {
    style_action_button(nsh_base::button().on_press({
        let press_session = bar_session.clone();
        move || {
            {
                let mut guard = borrow_session(&press_session);
                guard.start_directory_scan(root.clone());
            }
            publish(&press_session, bar_model, bar_rows, bar_search);
        }
    }))
    .child(text(label).text_color(move || theme().foreground))
    .into_element()
}

fn cancel_button(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> AnyElement {
    style_action_button(nsh_base::button().on_press({
        let press_session = bar_session.clone();
        move || {
            {
                let mut guard = borrow_session(&press_session);
                guard.cancel_directory_scan();
            }
            publish(&press_session, bar_model, bar_rows, bar_search);
        }
    }))
    .child(text(t("disk.usage_cancel")).text_color(move || theme().foreground))
    .into_element()
}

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
            let rows_session = bar_session.clone();
            let rows_model = bar_model;
            let rows_rows = bar_rows;
            let rows_search = bar_search;
            let lines_model = bar_model;
            move || {
                let rows_model_inner = rows_model;
                surface_card()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .child(section_heading(
                        || t("disk.usage_analysis").to_owned(),
                        None,
                    ))
                    .child(view().flex_col().gap_1().w_full().child(each(
                        move || lines_model.get().disk_usage_lines.clone(),
                        |line: &String| line.clone(),
                        move |line: ReadSignal<String>, _: ReadSignal<usize>| {
                            inline_empty(IconId::Disk, move || line.get())
                        },
                    )))
                    .child(each(
                        move || directory_usage_rows(&rows_model_inner.get()),
                        |row: &DirectoryUsageRow| row.key(),
                        {
                            let press_session = rows_session.clone();
                            move |item: ReadSignal<DirectoryUsageRow>, _index: ReadSignal<usize>| {
                                let row = item.get();
                                let action = row.action();
                                match action {
                                    DirectoryUsageAction::Scan(root) => scan_button(
                                        root.clone(),
                                        root,
                                        press_session.clone(),
                                        rows_model,
                                        rows_rows,
                                        rows_search,
                                    ),
                                    DirectoryUsageAction::Cancel => cancel_button(
                                        press_session.clone(),
                                        rows_model,
                                        rows_rows,
                                        rows_search,
                                    ),
                                    DirectoryUsageAction::Drill(root) => {
                                        let label = match &row {
                                            DirectoryUsageRow::Drill { label, .. } => label.clone(),
                                            _ => root.clone(),
                                        };
                                        scan_button(
                                            format!("▸ {label}"),
                                            root,
                                            press_session.clone(),
                                            rows_model,
                                            rows_rows,
                                            rows_search,
                                        )
                                    }
                                }
                            }
                        },
                    ))
            }
        },
    )
}
