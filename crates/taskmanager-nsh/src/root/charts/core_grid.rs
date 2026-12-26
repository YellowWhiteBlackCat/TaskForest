//! Hybrid CPU core-grid grouping over the authoritative `hardware.cpu_types`
//! topology. Heterogeneous CPUs (e.g. P-cores + E-cores + LP-E-cores) render
//! as distinct labeled bands with right-aligned count badges; homogeneous CPUs
//! fall back to a single compact grid without redundant headers.

use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskforest_core::core::hardware::CpuType;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::ViewModel;
use taskmanager_nsh_surface::bridge::chart_cards::ChartId;
use taskmanager_nsh_surface::ui::primitives::{
    chrome_metrics_context, read_metrics, section_heading,
};
use taskmanager_ui_contract::presentation::{
    budget::PerformancePageBudget,
    card_width::{CardRowWidthSpec, card_row_columns},
};

use super::plot::plot_view;

/// The flattened core-grid height budget, in baseline points.
///
/// The release surface's per-core pill row gave each core a 40pt wave; NSH's
/// four-column rectangular cell added its caption headroom on top and repeated
/// that cell across six rows for a 22-logical-core machine, pushing the lower
/// groups out of the baseline lower-band viewport. This budget keeps ONE cell
/// per logical core and its filled waveform, but spends 26pt of wave per cell
/// (30pt with no group heading to pay for) above the caption headroom the
/// utilization card already reserves, with the heading, group and row gaps
/// spent down. The wave is a fixed graphic extent rather than a UI-size
/// multiple so the whole stack stays inside the baseline band at every type
/// size.
///
/// Baseline vertical space: 380pt for the lower band (the Charts-rung content
/// height of 520pt minus the workspace's fixed header and gaps, times the
/// lower band's share of the elastic column). A 22-logical-core hybrid stack
/// in three clusters (12 P + 8 E + 2 LP-E, four columns: 3 + 2 + 1 = 6 grid
/// rows, 3 headings) spends 336.25pt at Small, 355pt at Standard and 373.75pt
/// at Large; the old form spent 432.25pt, 487pt and 541.75pt and overflowed
/// the band at every size.
pub(super) mod grid_budget {
    /// Vertical space the lower band owns at the Charts-rung baseline.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) const BASELINE_STACK_HEIGHT: f32 = 380.0;
    /// Waveform height of one hybrid cell, in baseline points.
    pub(super) const WAVE_HYBRID: f32 = 26.0;
    /// Waveform height of one homogeneous cell, which has no heading to pay
    /// for and may keep a slightly taller wave.
    pub(super) const WAVE_HOMOGENEOUS: f32 = 30.0;
    /// Gap between a group heading and its grid.
    pub(super) const HEADING_GRID_GAP: f32 = 2.0;
    /// Gap between two core groups.
    pub(super) const GROUP_GAP: f32 = 2.0;
    /// Gap between two grid rows (the grid's own gap).
    pub(super) const ROW_GAP: f32 = 3.0;
    /// Waveform height of the old release-surface cell, used by the height
    /// budget's regression assertions.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) const LEGACY_WAVE_HYBRID: f32 = 40.0;
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) const LEGACY_WAVE_HOMOGENEOUS: f32 = 44.0;
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) const LEGACY_HEADING_GRID_GAP: f32 = 3.0;
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) const LEGACY_GROUP_GAP: f32 = 5.0;
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) const LEGACY_ROW_GAP: f32 = 4.0;

    /// The caption headroom one utilization cell keeps for its value row:
    /// one micro-font line at 1.5 leading plus the card's 2pt breath. Also
    /// the line box of the group heading whose title and count share one row.
    #[must_use]
    pub(super) const fn headroom(micro_font: f32) -> f32 {
        micro_font * 1.5 + 2.0
    }

    /// The height one core cell spends: headroom plus its waveform.
    #[must_use]
    pub(super) fn cell_height(micro_font: f32, hybrid: bool) -> f32 {
        let wave = if hybrid {
            WAVE_HYBRID
        } else {
            WAVE_HOMOGENEOUS
        };
        (headroom(micro_font) + wave).round()
    }

    /// The old four-column rectangular cell's height, for budget comparisons.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(super) fn legacy_cell_height(micro_font: f32, scale: f32, hybrid: bool) -> f32 {
        let wave = if hybrid {
            LEGACY_WAVE_HYBRID
        } else {
            LEGACY_WAVE_HOMOGENEOUS
        };
        (headroom(micro_font) + wave * scale).round()
    }

    /// The height one core stack spends: every group's heading and grid rows
    /// plus the gaps between groups. `groups` is one `(cores, rows)` pair per
    /// group, in `core_types` order.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    fn stack_with(
        micro_font: f32,
        cell: f32,
        heading_grid_gap: f32,
        group_gap: f32,
        row_gap: f32,
        hybrid: bool,
        groups: &[(usize, usize)],
    ) -> f32 {
        let bands: f32 = groups
            .iter()
            .map(|&(_, rows)| {
                let grid = cell * rows as f32 + rows.saturating_sub(1) as f32 * row_gap;
                if hybrid {
                    headroom(micro_font) + heading_grid_gap + grid
                } else {
                    grid
                }
            })
            .sum();
        bands + groups.len().saturating_sub(1) as f32 * group_gap
    }

    /// The flattened stack's total height.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(super) fn stack_height(micro_font: f32, groups: &[(usize, usize)]) -> f32 {
        let hybrid = groups.len() > 1;
        stack_with(
            micro_font,
            cell_height(micro_font, hybrid),
            HEADING_GRID_GAP,
            GROUP_GAP,
            ROW_GAP,
            hybrid,
            groups,
        )
    }

    /// The old stack's total height, for the shrinking assertion.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(super) fn legacy_stack_height(
        micro_font: f32,
        scale: f32,
        groups: &[(usize, usize)],
    ) -> f32 {
        let hybrid = groups.len() > 1;
        stack_with(
            micro_font,
            legacy_cell_height(micro_font, scale, hybrid),
            LEGACY_HEADING_GRID_GAP,
            LEGACY_GROUP_GAP,
            LEGACY_ROW_GAP,
            hybrid,
            groups,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CoreGroup {
    kind: CpuType,
    label_key: &'static str,
    ids: Vec<ChartId>,
}

fn kind_label(kind: CpuType) -> &'static str {
    match kind {
        CpuType::Performance => "cpu.performance_cores",
        CpuType::Efficient => "cpu.efficiency_cores",
        CpuType::LowPower => "cpu.low_power_cores",
        CpuType::Unknown => "common.cores",
    }
}

fn build_groups(ids: &[ChartId], core_types: &[CpuType]) -> Vec<CoreGroup> {
    let mut groups: Vec<CoreGroup> = Vec::new();
    for &id in ids {
        let ChartId::CpuCore(index) = id else {
            continue;
        };
        let kind = core_types.get(index).copied().unwrap_or(CpuType::Unknown);
        if let Some(group) = groups.iter_mut().find(|g| g.kind == kind) {
            group.ids.push(id);
        } else {
            groups.push(CoreGroup {
                kind,
                label_key: kind_label(kind),
                ids: vec![id],
            });
        }
    }
    groups
}

/// Render CPU core cards grouped by hybrid cluster when `core_types` reports
/// more than one core class; otherwise render a single flat grid.
pub(super) fn cpu_core_grid(
    model: Signal<ViewModel>,
    budget: Memo<PerformancePageBudget>,
    ids: Memo<Vec<ChartId>>,
) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    let groups = computed(move || {
        let core_ids = ids.get();
        model.with(|vm| {
            let core_types = vm
                .perf_detail
                .as_ref()
                .map_or(&[][..], |d| d.core_types.as_slice());
            build_groups(&core_ids, core_types)
        })
    });
    let hybrid = computed(move || groups.with(|g| g.len() > 1));
    view()
        .flex_col()
        .min_w_0()
        .w_full()
        .gap(px(grid_budget::GROUP_GAP))
        .child(each(
            move || groups.get(),
            |group: &CoreGroup| (group.label_key, group.ids.len()),
            move |item: ReadSignal<CoreGroup>, _| {
                let label = move || item.with(|g| t(g.label_key).to_owned());
                let count = item.with_untracked(|g| g.ids.len());
                let group_ids = computed(move || item.with(|g| g.ids.clone()));
                let height = move || {
                    let m = read_metrics(metrics);
                    grid_budget::cell_height(m.micro_font.0, hybrid.get())
                };
                view()
                    .flex_col()
                    .min_w_0()
                    .w_full()
                    .gap(px(grid_budget::HEADING_GRID_GAP))
                    .child(when(
                        move || hybrid.get(),
                        move || section_heading(label, Some(count)).px_1(),
                    ))
                    .child(
                        view()
                            .grid()
                            .grid_cols(move || {
                                let min_w = if read_metrics(metrics).scale > 1.2 {
                                    168.0
                                } else {
                                    132.0
                                };
                                let spec = CardRowWidthSpec::plain_grid(min_w, 320.0, 6.0, 4);
                                card_row_columns(budget.get().main_width, spec).max(1) as u16
                            })
                            .gap(px(grid_budget::ROW_GAP))
                            .w_full()
                            .min_w_0()
                            .child(each(
                                move || group_ids.get(),
                                |id: &ChartId| *id,
                                move |cell: ReadSignal<ChartId>, _| {
                                    let id = cell.get_untracked();
                                    view()
                                        .flex_col()
                                        .min_w_0()
                                        .h(move || px(height()))
                                        .flex_shrink_0()
                                        .child(plot_view(model, id, || false))
                                },
                            )),
                    )
            },
        ))
}

#[cfg(test)]
#[path = "../../../tests/headless/core_grid_tests.rs"]
mod tests;
