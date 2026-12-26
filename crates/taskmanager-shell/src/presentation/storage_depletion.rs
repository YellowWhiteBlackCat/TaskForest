//! Space and inode depletion-countdown presentation shared by every frontend.
//!
//! The core tracker owns the two-sample fold and its typed states; this module
//! only spells the projected countdown, the stable verdict, or the honest
//! collecting state with the owner duration and quantity formatters.

use taskforest_core::core::storage_depletion::{StorageAxisDepletion, StorageDepletionProjection};
use taskmanager_application::i18n::t;

use super::{bytes, duration};

fn axis_text(axis: StorageAxisDepletion, rate_text: impl FnOnce(f64) -> String) -> String {
    match (axis.rate_per_hour, axis.hours_remaining) {
        (Some(rate), Some(hours)) => {
            let seconds = (hours * 3_600.0).max(0.0).round() as u64;
            format!("{} · {}", duration(seconds), rate_text(rate))
        }
        (Some(_), None) => t("health.depletion_stable").to_owned(),
        (None, _) => t("health.depletion_collecting").to_owned(),
    }
}

/// Render one space-axis depletion projection with its byte rate per hour.
#[must_use]
pub fn space_depletion_text(axis: StorageAxisDepletion) -> String {
    axis_text(axis, |rate| {
        format!("{}/h", bytes(rate.max(0.0).round() as u64))
    })
}

/// Render one inode-axis depletion projection with its inode rate per hour.
#[must_use]
pub fn inode_depletion_text(axis: StorageAxisDepletion) -> String {
    axis_text(axis, |rate| format!("{:.1}/h", rate.max(0.0)))
}

/// Localized label/value rows for every observed depletion axis. An axis
/// without a current observation contributes no fabricated row.
#[must_use]
pub fn depletion_rows(projection: &StorageDepletionProjection) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let Some(space) = projection.space {
        rows.push((
            t("health.space_countdown").to_owned(),
            space_depletion_text(space),
        ));
    }
    if let Some(inodes) = projection.inodes {
        rows.push((
            t("health.inode_countdown").to_owned(),
            inode_depletion_text(inodes),
        ));
    }
    rows
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/storage_depletion_tests.rs"]
mod tests;
