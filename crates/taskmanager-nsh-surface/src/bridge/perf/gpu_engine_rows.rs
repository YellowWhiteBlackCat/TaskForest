//! Shared projection for the on-demand GPU per-engine request lane.
//!
//! GPU snapshots may expose a best-effort engine list, while the privileged
//! engine-rows lane can provide a fresher, typed answer (or an honest
//! permission/dependency/unsupported state). Keep that state in the same
//! Performance detail rows consumed by both NSH hosts; neither renderer
//! re-resolves the request session or invents a zero-valued engine.

use taskforest_contract::{CapabilityId, CapabilityStatus};
use taskforest_core::core::identity::DeviceId;
use taskmanager_application::{AppPage, GpuEngineRowsState};
use taskmanager_application::i18n::t;
use taskmanager_shell::{ShellApp, queue_effect};
use taskmanager_shell::presentation::gpu_engine_rows::{
    GpuEngineRowsPresentation, present_gpu_engine_rows,
};
use taskmanager_shell::presentation::observed_percentage;
use taskmanager_shell::viewmodel::StatRow;

use crate::bridge::{Session, ViewModel};

pub use taskmanager_shell::presentation::gpu_engine_rows::GpuEngineRowsAction;

/// The pure action fold shared by the Settings permission row and the
/// Performance entry. No renderer decides whether a request is safe.
#[must_use]
pub(crate) fn action_for(
    state: &GpuEngineRowsState,
    device_id: &DeviceId,
    capability: Option<CapabilityStatus>,
) -> GpuEngineRowsAction {
    present_gpu_engine_rows(state, device_id, capability).action()
}

/// Resolve the selected GPU from the same Session owner used by both NSH hosts.
fn selected_gpu_device(session: &Session) -> Option<DeviceId> {
    let key = session.selected_device.as_deref()?;
    let id = key.strip_prefix("gpu:")?;
    session
        .shell
        .projection()
        .snapshot
        .as_ref()?
        .gpu
        .iter()
        .find(|gpu| gpu.device_id == id)
        .map(|gpu| DeviceId::new(gpu.device_id.clone()))
}

/// Derive the current typed action from the shell's request/capability state.
pub(crate) fn action_for_gpu(shell: &ShellApp, device_id: &str) -> GpuEngineRowsAction {
    let device = DeviceId::new(device_id.to_owned());
    action_for(
        shell.gpu_engine_rows_state(),
        &device,
        shell
            .projection()
            .capability_status(&CapabilityId::TELEMETRY_GPU_ENGINES),
    )
}

impl Session {
    /// Return the one action currently safe for the selected GPU request lane.
    #[must_use]
    pub fn gpu_engine_rows_action(&self) -> GpuEngineRowsAction {
        selected_gpu_device(self).map_or(GpuEngineRowsAction::None, |device| {
            action_for_gpu(&self.shell, device.as_str())
        })
    }

    /// Toggle the selected GPU's typed request lane. The provider remains
    /// untouched here; queueing crosses the existing PlatformEffect seam.
    pub fn toggle_gpu_engine_rows(&mut self) -> bool {
        if self.shell.page() != AppPage::Performance || !self.base_page_owns_input() {
            return false;
        }
        let action = self.gpu_engine_rows_action();
        let Some(device) = selected_gpu_device(self) else {
            return false;
        };
        match action {
            GpuEngineRowsAction::Disable => {
                self.shell.close_gpu_engine_rows_request();
                true
            }
            GpuEngineRowsAction::Enable
            | GpuEngineRowsAction::Reauthorize
            | GpuEngineRowsAction::Recheck => {
                let Some(platform) = self.platform.as_mut() else {
                    return false;
                };
                queue_effect(
                    &mut self.shell,
                    platform,
                    ShellApp::request_gpu_engine_rows(device),
                );
                true
            }
            GpuEngineRowsAction::None => false,
        }
    }
}

impl ViewModel {
    /// Performance action projected once for both point and cell hosts.
    #[must_use]
    pub fn gpu_engine_rows_action(&self) -> Option<GpuEngineRowsAction> {
        self.perf_detail
            .as_ref()
            .and_then(|detail| detail.gpu_engine_action)
            .filter(|action| *action != GpuEngineRowsAction::None)
    }
}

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
