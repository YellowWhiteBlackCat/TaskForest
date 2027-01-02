//! NSH competitive-parity workbench surface over the shared 0.9 registry.
//!
//! The panel binds the single [`taskmanager_ui_contract::PARITY_WORKBENCH`]
//! registry, the shared localized capability/domain/evidence-kind labels and
//! the planned platform posture matrix. Runtime observations arrive only as
//! [`ParityCapabilityProjection`] values reported by a shared producer; until
//! one arrives each capability renders its honest typed unavailable summary and
//! never fabricates a source, detail or zero.

use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskmanager_application::parity_workbench::{
    ParityCapability, ParityCapabilityProjection, ParityDomain,
};
use taskmanager_shell::presentation::{parity_platform_matrix_rows, parity_projection_rows};

use super::{LocalBar, Session};

/// One interaction the workbench panel dispatches through the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkbenchAction {
    Select(ParityCapability),
    Previous,
    Next,
    OpenDiagnostic,
    OpenFileOccupation,
    OpenPortBrowser,
}

/// The bounded projection of one parity capability for the workbench panel.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkbenchCapabilityView {
    pub capability: ParityCapability,
    pub domain: ParityDomain,
    /// Shared presentation rows for this capability's typed projection:
    /// exactly one summary row when unavailable, source/detail only when
    /// observed.
    pub rows: Vec<String>,
    /// Planned platform posture rows. These are contract scope, not runtime
    /// delivery evidence.
    pub platform_rows: Vec<String>,
}

/// Mutable workbench state owned by one session.
#[derive(Debug, Default)]
pub(super) struct WorkbenchState {
    selected: usize,
    projections: Vec<ParityCapabilityProjection>,
}

impl WorkbenchState {
    pub(super) fn projection(
        &self,
        capability: ParityCapability,
    ) -> Option<ParityCapabilityProjection> {
        self.projections
            .iter()
            .find(|item| item.capability == capability)
            .cloned()
    }
}

/// The complete workbench view shown by the panel.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkbenchView {
    pub capabilities: Vec<WorkbenchCapabilityView>,
    pub selected: usize,
}

impl WorkbenchView {
    #[must_use]
    pub fn selected_capability(&self) -> Option<&WorkbenchCapabilityView> {
        self.capabilities.get(self.selected)
    }
}

impl Session {
    /// Open the workbench inspector. Any currently open local panel is
    /// replaced, mirroring the single frontend-local bar slot.
    pub fn open_workbench(&mut self) {
        let _ = self.show_bar(LocalBar::Workbench);
    }

    pub fn close_workbench(&mut self) {
        if self.local_bar == LocalBar::Workbench {
            self.close_bar(LocalBar::Workbench);
        }
    }

    /// Record one shared parity observation for the open workbench. A later
    /// projection for the same capability replaces the previous one; an
    /// unavailable projection carries no source or detail by construction.
    pub fn report_parity_projection(&mut self, projection: ParityCapabilityProjection) {
        if let Some(existing) = self
            .workbench
            .projections
            .iter_mut()
            .find(|item| item.capability == projection.capability)
        {
            *existing = projection;
        } else {
            self.workbench.projections.push(projection);
        }
    }

    pub fn workbench_action(&mut self, action: WorkbenchAction) {
        if self.local_bar != LocalBar::Workbench || self.confirmation_active() {
            return;
        }
        match action {
            WorkbenchAction::Select(capability) => {
                if let Some(index) = ParityCapability::ALL
                    .iter()
                    .position(|item| *item == capability)
                {
                    self.workbench.selected = index;
                }
            }
            WorkbenchAction::Previous => {
                let count = ParityCapability::ALL.len();
                self.workbench.selected = (self.workbench.selected + count - 1) % count;
            }
            WorkbenchAction::Next => {
                let count = ParityCapability::ALL.len();
                self.workbench.selected = (self.workbench.selected + 1) % count;
            }
            WorkbenchAction::OpenDiagnostic => self.open_diagnostic(),
            WorkbenchAction::OpenFileOccupation => self.open_file_occupation(),
            WorkbenchAction::OpenPortBrowser => self.open_port_browser(),
        }
    }

    /// Fold the open workbench's registered capabilities and the reported
    /// projections into the panel view. Missing projections stay typed
    /// unavailable instead of being rendered as an empty table or zero.
    pub(super) fn workbench_view(&self) -> WorkbenchView {
        let capabilities: Vec<WorkbenchCapabilityView> = ParityCapability::ALL
            .iter()
            .map(|capability| {
                let projection = self
                    .workbench_capability_projection(*capability)
                    .unwrap_or_else(|| {
                        ParityCapabilityProjection::unavailable(
                            *capability,
                            DiagnosticEvidenceState::MissingObservation,
                        )
                    });
                WorkbenchCapabilityView {
                    capability: *capability,
                    domain: capability.domain(),
                    rows: parity_projection_rows(&projection),
                    platform_rows: parity_platform_matrix_rows(*capability),
                }
            })
            .collect();
        let selected = self
            .workbench
            .selected
            .min(capabilities.len().saturating_sub(1));
        WorkbenchView {
            capabilities,
            selected,
        }
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_workbench_tests.rs"]
mod tests;
