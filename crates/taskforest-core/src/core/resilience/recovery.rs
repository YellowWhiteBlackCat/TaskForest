//! Crash classification and bounded restart recovery (OPS-0905).
//!
//! Persisted run state carries a schema version and two levels of integrity
//! marker: one over the whole envelope and one over each section payload. The
//! recovery pass is a pure function over that persisted state and an explicit
//! caller-supplied [`RestartObservation`]. It classifies the prior run as
//! clean exit, crash, unknown or corrupt, recovers each readable section
//! independently, and records every missing or unreadable section as a typed
//! gap. It never resets history, alerts or configuration to a default and
//! never invents a value: an unrecovered section stays a gap.

use serde::{Deserialize, Serialize};

use super::types::{
    InstanceId, MAX_RECOVERY_AUDIT_ENTRIES, RecoveryAuditKind, RecoveryAuditLog, RecoveryGap,
    RecoveryGapReason, RecoveryOutcome, RecoveryReceipt, RecoverySection, SnapshotId, StaleMarker,
    StaleReason, serialize_digest_hex,
};

/// Schema version understood by this recovery model.
pub const RECOVERY_SCHEMA_VERSION: u32 = 1;

/// Persisted history checkpoint. Counts are facts, never inferred.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryCheckpoint {
    pub sample_count: u64,
    pub latest_sample_at_ms: Option<u64>,
    pub gap_count: u32,
}

/// Persisted alert checkpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertsCheckpoint {
    pub active_alert_count: u32,
    pub acknowledged_count: u32,
    pub last_alert_at_ms: Option<u64>,
}

/// Persisted configuration checkpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigCheckpoint {
    pub schema_version: u32,
    pub revision: u64,
}

/// One persisted section, with its own integrity marker when present.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PersistedSection<T> {
    /// A present payload and the SHA-256 marker computed over it.
    Present {
        payload: T,
        integrity_marker: String,
    },
    /// The section was never persisted.
    Missing,
    /// The section was partially written.
    Truncated,
    /// The section could not be decoded at all.
    Unreadable,
}

impl<T: Serialize> PersistedSection<T> {
    /// Wrap a payload and seal it with its deterministic integrity marker.
    #[must_use]
    pub fn present(payload: T) -> Self {
        let integrity_marker = serialize_digest_hex(&payload);
        Self::Present {
            payload,
            integrity_marker,
        }
    }

    fn is_valid(&self) -> bool {
        match self {
            Self::Present {
                payload,
                integrity_marker,
            } => *integrity_marker == serialize_digest_hex(payload),
            Self::Missing | Self::Truncated | Self::Unreadable => false,
        }
    }
}

/// Complete persisted envelope for a prior run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedRunState {
    pub schema_version: u32,
    pub integrity_marker: String,
    pub clean_shutdown_at_ms: Option<u64>,
    pub history: PersistedSection<HistoryCheckpoint>,
    pub alerts: PersistedSection<AlertsCheckpoint>,
    pub config: PersistedSection<ConfigCheckpoint>,
}

impl PersistedRunState {
    /// Seal a persisted envelope with the marker over its full content.
    #[must_use]
    pub fn seal(
        schema_version: u32,
        clean_shutdown_at_ms: Option<u64>,
        history: PersistedSection<HistoryCheckpoint>,
        alerts: PersistedSection<AlertsCheckpoint>,
        config: PersistedSection<ConfigCheckpoint>,
    ) -> Self {
        let mut state = Self {
            schema_version,
            integrity_marker: String::new(),
            clean_shutdown_at_ms,
            history,
            alerts,
            config,
        };
        state.integrity_marker = state.compute_integrity_marker();
        state
    }

    /// Recompute the envelope marker over the current content.
    #[must_use]
    pub fn compute_integrity_marker(&self) -> String {
        #[derive(Serialize)]
        struct Body<'a> {
            schema_version: u32,
            clean_shutdown_at_ms: Option<u64>,
            history: &'a PersistedSection<HistoryCheckpoint>,
            alerts: &'a PersistedSection<AlertsCheckpoint>,
            config: &'a PersistedSection<ConfigCheckpoint>,
        }
        let body = Body {
            schema_version: self.schema_version,
            clean_shutdown_at_ms: self.clean_shutdown_at_ms,
            history: &self.history,
            alerts: &self.alerts,
            config: &self.config,
        };
        serialize_digest_hex(&body)
    }

    /// Whether the stored envelope marker matches the recomputed marker.
    #[must_use]
    pub fn verify_integrity(&self) -> bool {
        self.integrity_marker == self.compute_integrity_marker()
    }
}

/// Liveness of the prior run's owning process as observed by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PriorOwnerLiveness {
    /// The prior owner is still observed live.
    Live,
    /// The prior owner is observed not live.
    NotLive,
    /// Liveness could not be determined.
    Unknown,
}

/// Explicit evidence supplied by the caller at restart time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestartObservation {
    pub instance_id: InstanceId,
    pub snapshot_id: SnapshotId,
    pub at_ms: u64,
    pub prior_owner_liveness: PriorOwnerLiveness,
    pub observed_config_revision: Option<u64>,
}

/// Why the persisted envelope was classified corrupt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CorruptReason {
    /// The envelope integrity marker did not match its content.
    IntegrityMismatch,
    /// The schema version is not the one this model understands.
    UnsupportedSchemaVersion { found: u32, expected: u32 },
}

/// Recovery of one section: either the recovered payload or a typed gap.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectionRecovery<T> {
    /// The section's payload and marker validated and were recovered.
    Recovered(T),
    /// The section could not be recovered; the reason is preserved.
    Gap(RecoveryGapReason),
}

/// Recovered portion of the prior run plus its typed gaps and stale markers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveredState {
    pub history: SectionRecovery<HistoryCheckpoint>,
    pub alerts: SectionRecovery<AlertsCheckpoint>,
    pub config: SectionRecovery<ConfigCheckpoint>,
    pub gaps: Vec<RecoveryGap>,
    pub stale_markers: Vec<StaleMarker>,
}

/// Complete outcome of one recovery pass: classification, recovered state,
/// bounded receipt and bounded audit log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryResult {
    pub outcome: RecoveryOutcome,
    pub corrupt_reason: Option<CorruptReason>,
    pub state: RecoveredState,
    pub receipt: RecoveryReceipt,
    pub audit: RecoveryAuditLog,
}

/// Classify and recover a prior run from persisted state and explicit evidence.
/// The function is pure and deterministic; it performs no I/O.
#[must_use]
pub fn recover_prior_run(
    persisted: &PersistedRunState,
    observation: &RestartObservation,
) -> RecoveryResult {
    let mut audit = RecoveryAuditLog::fixed(MAX_RECOVERY_AUDIT_ENTRIES);
    let _ = audit.record(
        observation.at_ms,
        RecoveryAuditKind::RecoveryStarted,
        "recovery pass started",
    );

    let schema_ok = persisted.schema_version == RECOVERY_SCHEMA_VERSION;
    let integrity_ok = persisted.verify_integrity();

    let corrupt_reason = if !schema_ok {
        Some(CorruptReason::UnsupportedSchemaVersion {
            found: persisted.schema_version,
            expected: RECOVERY_SCHEMA_VERSION,
        })
    } else if !integrity_ok {
        Some(CorruptReason::IntegrityMismatch)
    } else {
        None
    };
    if let Some(reason) = &corrupt_reason {
        let _ = audit.record(
            observation.at_ms,
            RecoveryAuditKind::IntegrityCheckFailed,
            format!("persisted run state classified corrupt: {reason:?}"),
        );
    }

    let outcome = match &corrupt_reason {
        Some(_) => RecoveryOutcome::Corrupt,
        None if persisted.clean_shutdown_at_ms.is_some() => RecoveryOutcome::CleanExit,
        None => match observation.prior_owner_liveness {
            PriorOwnerLiveness::NotLive => RecoveryOutcome::Crashed,
            PriorOwnerLiveness::Live | PriorOwnerLiveness::Unknown => RecoveryOutcome::Unknown,
        },
    };

    let mut gaps = Vec::new();
    let history = recover_section(
        RecoverySection::History,
        &persisted.history,
        observation.at_ms,
        &mut audit,
        &mut gaps,
    );
    let alerts = recover_section(
        RecoverySection::Alerts,
        &persisted.alerts,
        observation.at_ms,
        &mut audit,
        &mut gaps,
    );
    let config = recover_section(
        RecoverySection::Config,
        &persisted.config,
        observation.at_ms,
        &mut audit,
        &mut gaps,
    );

    let last_known_revision = match &config {
        SectionRecovery::Recovered(checkpoint) => checkpoint.revision,
        SectionRecovery::Gap(_) => 0,
    };
    let mut stale_markers = Vec::new();
    if observation.prior_owner_liveness == PriorOwnerLiveness::Live {
        push_stale(
            &mut stale_markers,
            StaleReason::OwnerStale,
            last_known_revision,
            "prior owner observed live during restart recovery",
            observation.at_ms,
            &mut audit,
        );
    }
    if let Some(observed_revision) = observation.observed_config_revision
        && observed_revision > last_known_revision
    {
        push_stale(
            &mut stale_markers,
            StaleReason::RevisionAdvanced,
            last_known_revision,
            format!("observed config revision {observed_revision} is newer"),
            observation.at_ms,
            &mut audit,
        );
    }
    if matches!(corrupt_reason, Some(CorruptReason::IntegrityMismatch)) {
        push_stale(
            &mut stale_markers,
            StaleReason::IntegrityRetry,
            last_known_revision,
            "envelope integrity mismatch; recovered sections need re-read",
            observation.at_ms,
            &mut audit,
        );
    }

    let recovered_sections = [
        history.is_recovered(),
        alerts.is_recovered(),
        config.is_recovered(),
    ]
    .into_iter()
    .filter(|recovered| *recovered)
    .count();
    let receipt = RecoveryReceipt {
        instance_id: observation.instance_id.clone(),
        outcome,
        recovered_sections,
        gap_count: gaps.len(),
        stale_marker_count: stale_markers.len(),
        audit_snapshot_id: observation.snapshot_id.clone(),
        at_ms: observation.at_ms,
    };
    let _ = audit.record(
        observation.at_ms,
        RecoveryAuditKind::RecoveryCompleted,
        format!("recovery completed with {recovered_sections} recovered section(s)"),
    );

    RecoveryResult {
        outcome,
        corrupt_reason,
        state: RecoveredState {
            history,
            alerts,
            config,
            gaps,
            stale_markers,
        },
        receipt,
        audit,
    }
}

impl<T> SectionRecovery<T> {
    fn is_recovered(&self) -> bool {
        matches!(self, Self::Recovered(_))
    }
}

fn recover_section<T: Serialize + Clone>(
    section: RecoverySection,
    persisted: &PersistedSection<T>,
    at_ms: u64,
    audit: &mut RecoveryAuditLog,
    gaps: &mut Vec<RecoveryGap>,
) -> SectionRecovery<T> {
    if persisted.is_valid()
        && let PersistedSection::Present { payload, .. } = persisted
    {
        let _ = audit.record(
            at_ms,
            RecoveryAuditKind::SectionRecovered,
            format!("{section:?} section recovered"),
        );
        return SectionRecovery::Recovered(payload.clone());
    }
    let reason = match persisted {
        PersistedSection::Present { .. } => RecoveryGapReason::IntegrityMismatch,
        PersistedSection::Missing => RecoveryGapReason::Missing,
        PersistedSection::Truncated => RecoveryGapReason::Truncated,
        PersistedSection::Unreadable => RecoveryGapReason::Unreadable,
    };
    let _ = audit.record(
        at_ms,
        RecoveryAuditKind::GapRecorded,
        format!("{section:?} section gap: {reason:?}"),
    );
    gaps.push(RecoveryGap {
        section,
        reason,
        detail: format!("{section:?} section not recovered: {reason:?}"),
    });
    SectionRecovery::Gap(reason)
}

fn push_stale(
    stale_markers: &mut Vec<StaleMarker>,
    reason: StaleReason,
    last_known_revision: u64,
    detail: impl Into<String>,
    at_ms: u64,
    audit: &mut RecoveryAuditLog,
) {
    let detail = detail.into();
    let _ = audit.record(at_ms, RecoveryAuditKind::StaleRecorded, detail.clone());
    stale_markers.push(StaleMarker {
        reason,
        last_known_revision,
        detail,
    });
}
