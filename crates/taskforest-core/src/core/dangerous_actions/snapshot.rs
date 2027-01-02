//! Read-only snapshot rows and exact-identity lookup for dangerous actions.
//!
//! Display names never authorize an action. Selection-by-display-name helpers
//! fail closed with distinct typed refusals for group rows, ambiguous labels,
//! and unique-but-non-authoritative labels so no fuzzy matching path exists.

use serde::{Deserialize, Serialize};

use crate::core::diagnostic_workbench::DiagnosticEvidenceState;

use super::model::{
    DangerousPlatform, ScheduledTaskDescriptor, ScheduledTaskTarget, ServiceRecoveryPolicy,
    ServiceStartupType, ServiceTarget, StartupItemDescriptor, StartupItemTarget,
};
use super::validation::DangerousActionError;

/// One service inventory row. Group/aggregate rows carry `is_group = true`
/// or no exact identity and are never actionable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceInventoryRow {
    pub identity: Option<ServiceTarget>,
    pub is_group: bool,
    pub display_name: String,
    pub state: DiagnosticEvidenceState,
    pub startup_type: Option<ServiceStartupType>,
    pub recovery_policy: Option<ServiceRecoveryPolicy>,
}

/// One startup inventory row. Group rows are not actionable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupItemInventoryRow {
    pub identity: Option<StartupItemTarget>,
    pub is_group: bool,
    pub display_name: String,
    pub state: DiagnosticEvidenceState,
    pub descriptor: Option<StartupItemDescriptor>,
}

/// One scheduled-task inventory row from the PLAT-0905 integration seam.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledTaskInventoryRow {
    pub identity: Option<ScheduledTaskTarget>,
    pub is_group: bool,
    pub display_name: String,
    pub state: DiagnosticEvidenceState,
    pub descriptor: Option<ScheduledTaskDescriptor>,
}

/// Revisioned read-only inventory snapshot that planning binds against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousActionSnapshot {
    pub platform: DangerousPlatform,
    pub revision: u64,
    pub services: Vec<ServiceInventoryRow>,
    pub startup_items: Vec<StartupItemInventoryRow>,
    pub scheduled_tasks: Vec<ScheduledTaskInventoryRow>,
}

impl DangerousActionSnapshot {
    /// Build an empty snapshot at a given platform and revision.
    #[must_use]
    pub const fn new(platform: DangerousPlatform, revision: u64) -> Self {
        Self {
            platform,
            revision,
            services: Vec::new(),
            startup_items: Vec::new(),
            scheduled_tasks: Vec::new(),
        }
    }

    pub(crate) fn service_row(
        &self,
        target: &ServiceTarget,
    ) -> Result<&ServiceInventoryRow, DangerousActionError> {
        let matches: Vec<&ServiceInventoryRow> = self
            .services
            .iter()
            .filter(|row| row.identity.as_ref() == Some(target))
            .collect();
        match matches.len() {
            0 => Err(DangerousActionError::TargetNotFound),
            1 => {
                let row = matches[0];
                if row.is_group {
                    return Err(DangerousActionError::GroupRowNotActionable);
                }
                if row.state != DiagnosticEvidenceState::Observed {
                    return Err(DangerousActionError::SourceUnavailable { state: row.state });
                }
                Ok(row)
            }
            _ => Err(DangerousActionError::AmbiguousTarget),
        }
    }

    pub(crate) fn startup_item_row(
        &self,
        target: &StartupItemTarget,
    ) -> Result<&StartupItemInventoryRow, DangerousActionError> {
        let matches: Vec<&StartupItemInventoryRow> = self
            .startup_items
            .iter()
            .filter(|row| row.identity.as_ref() == Some(target))
            .collect();
        match matches.len() {
            0 => Err(DangerousActionError::TargetNotFound),
            1 => {
                let row = matches[0];
                if row.is_group {
                    return Err(DangerousActionError::GroupRowNotActionable);
                }
                if row.state != DiagnosticEvidenceState::Observed {
                    return Err(DangerousActionError::SourceUnavailable { state: row.state });
                }
                Ok(row)
            }
            _ => Err(DangerousActionError::AmbiguousTarget),
        }
    }

    pub(crate) fn scheduled_task_row(
        &self,
        target: &ScheduledTaskTarget,
    ) -> Result<&ScheduledTaskInventoryRow, DangerousActionError> {
        let matches: Vec<&ScheduledTaskInventoryRow> = self
            .scheduled_tasks
            .iter()
            .filter(|row| row.identity.as_ref() == Some(target))
            .collect();
        match matches.len() {
            0 => Err(DangerousActionError::TargetNotFound),
            1 => {
                let row = matches[0];
                if row.is_group {
                    return Err(DangerousActionError::GroupRowNotActionable);
                }
                if row.state != DiagnosticEvidenceState::Observed {
                    return Err(DangerousActionError::SourceUnavailable { state: row.state });
                }
                Ok(row)
            }
            _ => Err(DangerousActionError::AmbiguousTarget),
        }
    }

    /// Explicitly refuse display-name selection for services.
    ///
    /// This helper exists to make the refusal typed and testable: even a
    /// unique exact display-name match never resolves to an action target,
    /// group rows are rejected, and ambiguous labels are rejected.
    pub fn select_service_by_display_name(
        &self,
        display_name: &str,
    ) -> Result<ServiceTarget, DangerousActionError> {
        let matches: Vec<&ServiceInventoryRow> = self
            .services
            .iter()
            .filter(|row| row.display_name == display_name)
            .collect();
        Self::refuse_display_name_selection(&matches, |row| row.is_group || row.identity.is_none())
    }

    /// Explicitly refuse display-name selection for startup items.
    pub fn select_startup_item_by_display_name(
        &self,
        display_name: &str,
    ) -> Result<StartupItemTarget, DangerousActionError> {
        let matches: Vec<&StartupItemInventoryRow> = self
            .startup_items
            .iter()
            .filter(|row| row.display_name == display_name)
            .collect();
        Self::refuse_display_name_selection(&matches, |row| row.is_group || row.identity.is_none())
    }

    /// Explicitly refuse display-name selection for scheduled tasks.
    pub fn select_scheduled_task_by_display_name(
        &self,
        display_name: &str,
    ) -> Result<ScheduledTaskTarget, DangerousActionError> {
        let matches: Vec<&ScheduledTaskInventoryRow> = self
            .scheduled_tasks
            .iter()
            .filter(|row| row.display_name == display_name)
            .collect();
        Self::refuse_display_name_selection(&matches, |row| row.is_group || row.identity.is_none())
    }

    fn refuse_display_name_selection<R, O>(
        matches: &[&R],
        is_group: impl Fn(&R) -> bool,
    ) -> Result<O, DangerousActionError> {
        if matches.is_empty() {
            return Err(DangerousActionError::TargetNotFound);
        }
        if matches.iter().any(|row| is_group(row)) {
            return Err(DangerousActionError::GroupRowNotActionable);
        }
        if matches.len() > 1 {
            return Err(DangerousActionError::AmbiguousDisplayName);
        }
        Err(DangerousActionError::DisplayNameNotAuthority)
    }
}
