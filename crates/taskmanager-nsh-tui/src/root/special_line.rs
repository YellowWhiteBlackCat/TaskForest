//! Bounded document rows that use a shared NSH inspector or chart renderer.

use nsh_core::prelude::*;
use nsh_base::theme;
use taskmanager_nsh_surface::ui::performance::gpu_composition::terminal_gpu_vram_row;
use taskmanager_nsh_surface::ui::performance::directory_usage::DirectoryUsageRow;
use taskmanager_nsh_surface::ui::performance::replay::terminal_replay_row;
use taskmanager_nsh_surface::ui::performance::smart::terminal_smart_row;
use taskmanager_nsh_surface::ui::performance::terminal_chart_row_with_cursor;
use taskmanager_nsh_surface::ui::service_inspector::terminal_service_row;
use taskmanager_nsh_surface::ui::startup_boot::terminal_boot_row;
use taskmanager_nsh_surface::ui::system::terminal_system_row;

use super::{Controls, Line};

/// Render the special typed rows without duplicating their document logic.
pub(super) fn special_line(
    controls: &Controls,
    line: ReadSignal<Line>,
    row_height: Points,
) -> Option<AnyElement> {
    let model = controls.model;
    let grid = controls.grid;
    let chart_cursor = controls.chart_cursor;
    let columns = move || grid.get().width.into();
    let actions = controls.clone();
    if line.with_untracked(|row| row.service.is_some()) {
        return Some(
            terminal_service_row(
                computed(move || line.with(|row| row.service.clone().unwrap_or_default())),
                row_height,
            )
            .into_element(),
        );
    }
    if line.with_untracked(|row| row.smart.is_some()) {
        return Some(
            terminal_smart_row(
                computed(move || line.with(|row| row.smart.clone().unwrap_or_default())),
                row_height,
                move |intent| actions.smart_choice(intent),
            )
            .into_element(),
        );
    }
    if line.with_untracked(|row| row.replay.is_some()) {
        return Some(
            terminal_replay_row(
                model,
                computed(move || line.with(|row| row.replay.clone().unwrap_or_default())),
                columns,
                row_height,
                move |action| actions.replay_choice(action),
            )
            .into_element(),
        );
    }
    if line.with_untracked(|row| row.boot.is_some()) {
        return Some(
            terminal_boot_row(
                computed(move || line.with(|row| row.boot.clone().unwrap_or_default())),
                columns,
                row_height,
            )
            .into_element(),
        );
    }
    if line.with_untracked(|row| row.system.is_some()) {
        return Some(
            terminal_system_row(
                model,
                computed(move || line.with(|row| row.system.clone().unwrap_or_default())),
                columns,
                row_height,
                move |intent| actions.system_choice(intent),
            )
            .into_element(),
        );
    }
    if line.with_untracked(|row| row.gpu_vram.is_some()) {
        return Some(
            terminal_gpu_vram_row(
                computed(move || line.with(|row| row.gpu_vram.clone().unwrap_or_default())),
                row_height,
            )
            .into_element(),
        );
    }

    if line.with_untracked(|row| row.directory.is_some()) {
        let actions = controls.clone();
        let key = line.with_untracked(|row| {
            row.directory
                .as_ref()
                .map_or_else(String::new, DirectoryUsageRow::key)
        });
        return Some(
            nsh_base::button()
                .test_id(&format!("nsh-directory-{key}"))
                .selected(move || line.with(|row| row.selected))
                .bg(move || theme().card)
                .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                .on_press(move || {
                    if let Some(action) = line.with_untracked(|row| {
                        row.directory.as_ref().map(DirectoryUsageRow::action)
                    }) {
                        actions.directory_choice(action);
                    }
                })
                .h(row_height)
                .flex_shrink_0()
                .child(
                    text(move || {
                        line.with(|row| {
                            row.directory.as_ref().map_or_else(String::new, |directory| {
                                format!(
                                    "{}{}",
                                    if row.selected { "▸ " } else { "  " },
                                    directory.text()
                                )
                            })
                        })
                    })
                    .number_of_lines(1),
                )
                .into_element(),
        );
    }
    line.with_untracked(|row| row.chart).map(|chart| {
        terminal_chart_row_with_cursor(
            model,
            chart,
            move || chart_cursor.get(),
            columns,
            row_height,
        )
        .into_element()
    })
}
