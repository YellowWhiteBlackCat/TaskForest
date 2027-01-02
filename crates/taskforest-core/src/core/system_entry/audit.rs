//! Bounded, redaction-conscious audit records for system-entry actions.

use serde::{Deserialize, Serialize};

use crate::core::dangerous_actions::{
    ConfirmationLevel, DangerousActionAudit, PrivilegeRequirement,
};

use super::error::SystemEntryFailure;
use super::hotkey::HotkeyChord;
use super::model::{SystemEntryActionKind, SystemEntryPlatform};
use super::registry::TaskManagerEntryLocation;
use super::run_task::RunTaskIdentity;

/// Maximum number of retained system-entry audit entries.
pub const MAX_SYSTEM_ENTRY_AUDIT_ENTRIES: usize = 128;

/// Deterministic, bounded argument digest (FNV-1a over length-prefixed args).
/// Raw argument values are never stored in audit targets.
#[must_use]
pub fn run_task_argument_digest(args: &[String]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for arg in args {
        for byte in (arg.len() as u64).to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        for byte in arg.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("args-{hash:016x}")
}

/// Target identity summary recorded in audit. Run-new-task carries only the
/// executable, argument count/digest/size, never raw argument values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "target_kind", rename_all = "snake_case")]
pub enum SystemEntryAuditTarget {
    TaskManagerEntry {
        location: TaskManagerEntryLocation,
    },
    Hotkey {
        chord: HotkeyChord,
    },
    RunNewTask {
        executable: String,
        argument_count: usize,
        argument_digest: String,
        total_argument_chars: usize,
        identity: RunTaskIdentity,
    },
    ExplorerProcess {
        pid: u32,
        start_token: u64,
        image_name: String,
    },
}

/// Typed audit outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum SystemEntryAuditOutcome {
    Planned,
    Succeeded,
    Failed { failure: SystemEntryFailure },
    Cancelled,
    RollbackRestored,
    RollbackFailed { failure: SystemEntryFailure },
}

/// One append-only-style system-entry audit record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemEntryAuditEntry {
    pub at_ms: u64,
    pub request_id: String,
    pub requested_by: String,
    pub platform: SystemEntryPlatform,
    pub action_kind: SystemEntryActionKind,
    pub target: SystemEntryAuditTarget,
    pub snapshot_revision: u64,
    pub backup_reference: Option<String>,
    pub confirmation_level: ConfirmationLevel,
    pub privilege_requirement: PrivilegeRequirement,
    pub outcome: SystemEntryAuditOutcome,
    pub rollback_available: bool,
}

/// Validated plan metadata required to construct a planned audit entry.
pub(crate) struct SystemEntryAuditSpec {
    pub platform: SystemEntryPlatform,
    pub action_kind: SystemEntryActionKind,
    pub target: SystemEntryAuditTarget,
    pub snapshot_revision: u64,
    pub backup_reference: Option<String>,
    pub privilege_requirement: PrivilegeRequirement,
    pub rollback_available: bool,
}

impl SystemEntryAuditEntry {
    /// Build a planned audit entry from validated request metadata.
    #[must_use]
    pub(crate) fn planned(audit: &DangerousActionAudit, spec: SystemEntryAuditSpec) -> Self {
        Self {
            at_ms: audit.requested_at_ms,
            request_id: audit.request_id.clone(),
            requested_by: audit.requested_by.clone(),
            platform: spec.platform,
            action_kind: spec.action_kind,
            target: spec.target,
            snapshot_revision: spec.snapshot_revision,
            backup_reference: spec.backup_reference,
            confirmation_level: ConfirmationLevel::Single,
            privilege_requirement: spec.privilege_requirement,
            outcome: SystemEntryAuditOutcome::Planned,
            rollback_available: spec.rollback_available,
        }
    }

    /// Clone this entry with a new outcome/time.
    #[must_use]
    pub fn with_outcome(&self, at_ms: u64, outcome: SystemEntryAuditOutcome) -> Self {
        let mut entry = self.clone();
        entry.at_ms = at_ms;
        entry.outcome = outcome;
        entry
    }
}

/// Bounded audit retention log. New records evict the oldest once the bound
/// is reached.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemEntryAuditLog {
    entries: Vec<SystemEntryAuditEntry>,
}

impl SystemEntryAuditLog {
    /// Create an empty audit log.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Record one entry, retaining at most [`MAX_SYSTEM_ENTRY_AUDIT_ENTRIES`].
    pub fn record(&mut self, entry: SystemEntryAuditEntry) {
        if self.entries.len() >= MAX_SYSTEM_ENTRY_AUDIT_ENTRIES {
            let overflow = self.entries.len() + 1 - MAX_SYSTEM_ENTRY_AUDIT_ENTRIES;
            self.entries.drain(0..overflow);
        }
        self.entries.push(entry);
    }

    /// Retained entries, oldest first.
    #[must_use]
    pub fn entries(&self) -> &[SystemEntryAuditEntry] {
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
