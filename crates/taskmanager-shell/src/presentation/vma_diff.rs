//! Virtual-memory snapshot diff presentation shared by every frontend.
//!
//! The core owner owns the snapshot comparison and its typed baseline/partial
//! states; this module owns the compact localized summary and bounded changed
//! region lines without inventing a diff when only one snapshot exists.

use taskforest_core::core::process_telemetry::{MemoryRegion, VmaPermissions, VmaSnapshotState};
use taskmanager_application::i18n::{more_rows_label, t};

use super::missing_value;

/// Maximum changed-region lines rendered for one comparison before the
/// shared more-rows marker carries the remainder.
pub const MAX_VMA_DIFF_ROWS: usize = 4;

/// Spell one region's permission bits (`rwxp` / `rwxs` shape).
#[must_use]
pub fn vma_permission_code(permissions: VmaPermissions) -> String {
    format!(
        "{}{}{}{}",
        if permissions.readable { 'r' } else { '-' },
        if permissions.writable { 'w' } else { '-' },
        if permissions.executable { 'x' } else { '-' },
        if permissions.shared { 's' } else { 'p' },
    )
}

fn path_label(region: &MemoryRegion) -> String {
    region
        .pathname
        .as_deref()
        .map_or_else(missing_value, |path| path.replace('\n', " "))
}

fn region_label(region: &MemoryRegion) -> String {
    format!(
        "0x{:x}-0x{:x} {} {}",
        region.start,
        region.end,
        vma_permission_code(VmaPermissions::from_region(region)),
        path_label(region)
    )
}

/// Render the comparison header: awaiting a baseline, no observed changes, or
/// the three change counts with an explicit partial marker for truncated
/// snapshots.
#[must_use]
pub fn vma_diff_summary(state: &VmaSnapshotState) -> String {
    let label = t("proc_insights.vma_diff");
    match state {
        VmaSnapshotState::BaselineOnly => {
            format!("{label}: {}", t("proc_insights.vma_diff_baseline"))
        }
        VmaSnapshotState::Compared(diff) => {
            if diff.is_empty() && diff.complete {
                format!("{label}: {}", t("proc_insights.vma_diff_no_changes"))
            } else {
                let mut summary = format!(
                    "{label}: +{} · ~{} · -{}",
                    diff.added.len(),
                    diff.permission_mutations.len(),
                    diff.released.len()
                );
                if !diff.complete {
                    summary.push_str(&format!(" · {}", t("proc_insights.vma_diff_partial")));
                }
                summary
            }
        }
    }
}

/// Render up to four changed-region lines, ordered added, permission
/// mutations, then released, with an explicit more-rows marker for the
/// remainder. A baseline-only state yields no region rows.
#[must_use]
pub fn vma_diff_rows(state: &VmaSnapshotState) -> Vec<String> {
    let VmaSnapshotState::Compared(diff) = state else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for region in &diff.added {
        rows.push(format!("+ {}", region_label(region)));
    }
    for mutation in &diff.permission_mutations {
        rows.push(format!(
            "~ 0x{:x}-0x{:x} {} → {} {}",
            mutation.region.start,
            mutation.region.end,
            vma_permission_code(mutation.previous_permissions),
            vma_permission_code(VmaPermissions::from_region(&mutation.region)),
            path_label(&mutation.region)
        ));
    }
    for region in &diff.released {
        rows.push(format!("- {}", region_label(region)));
    }
    if rows.len() > MAX_VMA_DIFF_ROWS {
        let hidden = rows.len() - MAX_VMA_DIFF_ROWS;
        rows.truncate(MAX_VMA_DIFF_ROWS);
        rows.push(more_rows_label(hidden));
    }
    rows
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/vma_diff_tests.rs"]
mod tests;
