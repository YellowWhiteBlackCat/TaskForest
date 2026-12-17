//! Shared projection for the on-demand GPU per-engine request lane.
//!
//! GPU snapshots may expose a best-effort engine list, while the privileged
//! engine-rows lane can provide a fresher, typed answer (or an honest
//! permission/dependency/unsupported state). Keep that state in the same
//! Performance detail rows consumed by both NSH hosts; neither renderer
//! re-resolves the request session or invents a zero-valued engine.

use taskforest_contract::CapabilityId;
use taskforest_core::core::identity::DeviceId;
use taskmanager_application::GpuEngineRowsState;
use taskmanager_application::i18n::t;
use taskmanager_shell::ShellApp;
use taskmanager_shell::presentation::gpu_engine_rows::{
    GpuEngineRowsPresentation, present_gpu_engine_rows,
};
use taskmanager_shell::presentation::observed_percentage;
use taskmanager_shell::viewmodel::StatRow;

/// Append the selected GPU's request-lane rows to its shared detail stats.
/// Existing snapshot rows with the same engine name are replaced by the
/// accepted request payload; stale or non-matching sessions render only their
/// typed status and never borrow another device's rows.
pub(super) fn append_for_gpu(
    shell: &ShellApp,
    stats: &mut Vec<StatRow>,
    device_id: &DeviceId,
) {
    let capability = shell
        .projection()
        .capability_status(&CapabilityId::TELEMETRY_GPU_ENGINES);
    append(
        stats,
        shell.gpu_engine_rows_state(),
        device_id,
        capability,
    );
}

fn append(
    stats: &mut Vec<StatRow>,
    state: &GpuEngineRowsState,
    device_id: &DeviceId,
    capability: Option<taskforest_contract::CapabilityStatus>,
) {
    match present_gpu_engine_rows(state, device_id, capability) {
        GpuEngineRowsPresentation::Active(engines) if engines.is_empty() => {
            upsert_status(stats, t("gpu.engines_none_reported"));
        }
        GpuEngineRowsPresentation::Active(engines) => {
            for engine in engines {
                let value = observed_percentage(Some(engine.utilization_pct));
                let row = StatRow::text(engine.name.clone(), Some(value));
                if let Some(existing) = stats
                    .iter_mut()
                    .find(|row| row.label() == engine.name.as_str())
                {
                    *existing = row;
                } else {
                    stats.push(row);
                }
            }
        }
        presentation => {
            if let Some(key) = presentation.message_key() {
                upsert_status(stats, t(key));
            }
        }
    }
}

fn upsert_status(stats: &mut Vec<StatRow>, value: &str) {
    let label = t("gpu.engines");
    let row = StatRow::text(label, Some(value.to_owned()));
    if let Some(existing) = stats.iter_mut().find(|row| row.label() == label) {
        *existing = row;
    } else {
        stats.push(row);
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/bridge_gpu_engine_rows_tests.rs"]
mod tests;
