//! Bounded, redaction-conscious audit records for dangerous actions.
//!
//! Audit entries carry identity, revision, confirmation level, permission
//! result, backup reference, typed outcome, and rollback availability. They
//! never carry secrets, command lines, or free-form environment detail.

use serde::{Deserialize, Serialize};

use super::gate::PermissionGateOutcome;
use super::model::{DangerousActionKind, DangerousStepFailure, DangerousTarget, RollbackFailure};
use super::validation::DangerousActionError;

/// Maximum number of retained dangerous-action audit entries.
pub const MAX_DANGEROUS_ACTION_AUDIT_ENTRIES: usize = 128;
/// Maximum bounded length of one caller-supplied audit text field.
pub const MAX_DANGEROUS_ACTION_AUDIT_TEXT_CHARS: usize = 256;

/// Audit metadata field that failed bounded validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditField {
    RequestId,
    RequestedBy,
    Reason,
}

/// Caller-supplied audit metadata frozen into a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousActionAudit {
    pub request_id: String,
    pub requested_by: String,
    pub requested_at_ms: u64,
    #[serde(default)]
    pub reason: Option<String>,
}

impl DangerousActionAudit {
    fn validate_text(text: &str, field: AuditField) -> Result<(), DangerousActionError> {
        if text.trim().is_empty()
            || text.trim() != text
            || text.chars().count() > MAX_DANGEROUS_ACTION_AUDIT_TEXT_CHARS
            || text.chars().any(char::is_control)
        {
            Err(DangerousActionError::InvalidAuditField { field })
        } else {
            Ok(())
        }
    }

    /// Validate bounded, control-free audit metadata.
    pub fn validate(&self) -> Result<(), DangerousActionError> {
        Self::validate_text(&self.request_id, AuditField::RequestId)?;
        Self::validate_text(&self.requested_by, AuditField::RequestedBy)?;
        if let Some(reason) = &self.reason {
            Self::validate_text(reason, AuditField::Reason)?;
        }
        Ok(())
    }
}

/// Whether one confirmation or two explicit confirmation steps were bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmationLevel {
    Single,
    Double,
}

/// Typed outcome recorded for one attempt or result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "audit_outcome", rename_all = "snake_case")]
pub enum DangerousAuditOutcome {
    Planned,
    Succeeded,
    PartiallyApplied {
        completed_steps: u32,
        failed_step: u32,
        failure: DangerousStepFailure,
    },
    Failed {
        failed_step: u32,
        failure: DangerousStepFailure,
    },
    Cancelled {
        at_step: u32,
        completed_steps: u32,
    },
    RollbackRestored,
    RollbackFailed {
        failure: RollbackFailure,
    },
}

/// One append-only-style dangerous-action audit record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousActionAuditEntry {
    pub at_ms: u64,
    pub request_id: String,
    pub requested_by: String,
    pub action_kind: DangerousActionKind,
    pub target: DangerousTarget,
    pub snapshot_revision: u64,
    pub backup_reference: Option<String>,
    pub confirmation_level: ConfirmationLevel,
    pub permission: PermissionGateOutcome,
    pub outcome: DangerousAuditOutcome,
    pub rollback_available: bool,
}

/// Bounded audit retention log. New records evict the oldest once the bound
/// is reached, keeping the newest evidence without unbounded memory growth.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousActionAuditLog {
    entries: Vec<DangerousActionAuditEntry>,
}

impl DangerousActionAuditLog {
    /// Create an empty audit log.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Record one entry, retaining at most [`MAX_DANGEROUS_ACTION_AUDIT_ENTRIES`].
    pub fn record(&mut self, entry: DangerousActionAuditEntry) {
        if self.entries.len() >= MAX_DANGEROUS_ACTION_AUDIT_ENTRIES {
            let overflow = self.entries.len() + 1 - MAX_DANGEROUS_ACTION_AUDIT_ENTRIES;
            self.entries.drain(0..overflow);
        }
        self.entries.push(entry);
    }

    /// Retained entries, oldest first.
    #[must_use]
    pub fn entries(&self) -> &[DangerousActionAuditEntry] {
        &self.entries
    }

    /// Number of retained entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no audit entry has been recorded yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
