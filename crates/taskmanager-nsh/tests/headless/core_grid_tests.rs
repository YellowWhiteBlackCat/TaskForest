// test-intent: behavior
//! The flattened core-grid geometry: one cell per logical core, grouped in
//! `core_types` order, inside the lower band's baseline vertical space.

use super::build_groups;
use super::grid_budget;
use taskforest_core::core::hardware::CpuType;
use taskmanager_nsh_surface::bridge::chart_cards::ChartId;
use taskmanager_theme::tokens::{FONT_RATIO_MICRO, UiSize};
use taskmanager_ui_contract::presentation::card_width::{CardRowWidthSpec, card_row_columns};

fn metrics(size: UiSize) -> (f32, f32) {
    (
        size.body_font_size().0 * FONT_RATIO_MICRO.0,
        size.renderer_scale(),
    )
}

/// The 22-logical-core hybrid topology the height budget is sized for: 12 P
/// cores, 8 E cores and 2 LP-E cores, four columns per grid.
fn hybrid_22() -> Vec<(usize, usize)> {
    vec![(12, 3), (8, 2), (2, 1)]
}

/// Every cell is shorter than the old four-column rectangle, at every UI
/// size, while keeping a real waveform band above the caption headroom.
#[test]
fn each_cell_is_shorter_than_the_old_rectangle_but_keeps_its_wave() {
    for size in UiSize::ALL {
        let (micro, scale) = metrics(size);
        let new = grid_budget::cell_height(micro, true);
        let old = grid_budget::legacy_cell_height(micro, scale, true);
        assert!(
            new < old,
            "{size:?}: the cell did not flatten ({new} vs {old})"
        );
        assert!(
            new - grid_budget::headroom(micro) >= 20.0,
            "{size:?}: the wave collapsed to {}pt",
            new - grid_budget::headroom(micro)
        );
    }
}

/// All 22 logical cores and three group headings fit the baseline lower-band
/// height at every UI size, and the whole stack is shorter than the old form.
#[test]
fn twenty_two_cores_fit_the_baseline_vertical_space() {
    let groups = hybrid_22();
    assert_eq!(groups.iter().map(|(cores, _)| cores).sum::<usize>(), 22);
    assert_eq!(groups.iter().map(|(_, rows)| rows).sum::<usize>(), 6);
    for size in UiSize::ALL {
        let (micro, scale) = metrics(size);
        let new = grid_budget::stack_height(micro, &groups);
        let old = grid_budget::legacy_stack_height(micro, scale, &groups);
        assert!(
            new <= grid_budget::BASELINE_STACK_HEIGHT,
            "{size:?}: 22 cores spend {new}pt, past the {}pt baseline",
            grid_budget::BASELINE_STACK_HEIGHT
        );
        assert!(
            new <= old,
            "{size:?}: the new stack grew past the old {old}pt form"
        );
    }
    // The standard-size claim in the budget comment, pinned against drift.
    let (micro, scale) = metrics(UiSize::Standard);
    assert_eq!(grid_budget::cell_height(micro, true), 46.0);
    assert_eq!(grid_budget::stack_height(micro, &groups), 355.0);
    assert_eq!(grid_budget::legacy_cell_height(micro, scale, true), 66.0);
    assert_eq!(
        grid_budget::legacy_stack_height(micro, scale, &groups),
        487.0
    );
}

/// A homogeneous machine has no group headings, so the whole grid stays even
/// shorter and keeps one cell per logical core.
#[test]
fn homogeneous_22_cores_fit_without_group_headings() {
    let groups = [(22, 6)];
    for size in UiSize::ALL {
        let (micro, _) = metrics(size);
        let total = grid_budget::stack_height(micro, &groups);
        assert!(
            total <= grid_budget::BASELINE_STACK_HEIGHT,
            "{size:?}: a homogeneous 22-core grid spends {total}pt"
        );
    }
}

/// Grouping walks the ids in `core_types` order and never invents a core or a
/// missing measurement: every id produces exactly one cell.
#[test]
fn groups_follow_core_types_order_without_fabricating_cores() {
    let types = [
        CpuType::Performance,
        CpuType::Performance,
        CpuType::Efficient,
        CpuType::Efficient,
        CpuType::LowPower,
    ];
    let ids: Vec<ChartId> = (0..types.len()).map(ChartId::CpuCore).collect();
    let groups = build_groups(&ids, &types);
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[0].kind, CpuType::Performance);
    assert_eq!(groups[1].kind, CpuType::Efficient);
    assert_eq!(groups[2].kind, CpuType::LowPower);
    assert_eq!(
        groups.iter().map(|g| g.ids.len()).sum::<usize>(),
        ids.len(),
        "every logical core owns exactly one cell"
    );
    let flat: Vec<ChartId> = groups.iter().flat_map(|g| g.ids.iter().copied()).collect();
    assert_eq!(flat, ids, "cells stay in core_types order");
}

/// Missing topology never fabricates a hybrid split: the cores remain as one
/// honest flat group with one cell per id.
#[test]
fn missing_topology_stays_one_flat_group() {
    let ids: Vec<ChartId> = (0..22).map(ChartId::CpuCore).collect();
    let groups = build_groups(&ids, &[]);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].kind, CpuType::Unknown);
    assert_eq!(groups[0].ids.len(), 22);
    assert_eq!(groups[0].ids, ids);
}

/// A group's heading and its count badge are one row, so only one headroom
/// line is charged per group regardless of how many cores it holds.
#[test]
fn a_group_heading_costs_one_line_whatever_its_core_count() {
    for size in UiSize::ALL {
        let (micro, _) = metrics(size);
        let many = grid_budget::stack_height(micro, &[(8, 2), (28, 7)]);
        let one = grid_budget::stack_height(micro, &[(8, 2), (1, 1)]);
        let extra_rows = 6.0 * (grid_budget::cell_height(micro, true) + grid_budget::ROW_GAP);
        assert!(
            (many - one - extra_rows).abs() < 0.01,
            "the heading charged more than one line: {} vs {}",
            many - one,
            extra_rows
        );
    }
}

/// The four-column admission used by the renderer covers 22 cores in six
/// rows, so the height budget's row arithmetic matches the mounted grid.
#[test]
fn four_columns_admit_six_rows_for_twenty_two_cores() {
    let spec = CardRowWidthSpec::plain_grid(132.0, 320.0, 6.0, 4);
    let columns = card_row_columns(700.0, spec).max(1);
    assert_eq!(columns, 4, "the baseline main width admits four columns");
    let rows = 22_usize.div_ceil(columns);
    let groups = hybrid_22();
    assert_eq!(rows, 6, "22 cores occupy six four-column rows");
    assert_eq!(groups.iter().map(|(_, r)| r).sum::<usize>(), rows);
}
