//! The shared vocabulary of the diagnostic workbench (UIFRAME-157).
//!
//! The 0.8.0 diagnostic products introduce snapshot differentials, Chrome
//! traces, ancestor timelines, service dependency graphs, startup critical
//! chains, SMART trends, thermal/power/frequency correlation and redaction
//! manifests. Each one can travel through exporters, frontends and parity
//! gates, and a missing or refused source must stay visible instead of
//! collapsing into an empty table, a zeroed metric, or an indistinguishable
//! failure.
//!
//! This module owns the parts of that vocabulary that are facts rather than
//! rendering or feature-registry decisions:
//!
//! - the single [`DiagnosticEvidenceState`] used by every diagnostic chain
//!   ("observed" plus the four honest unavailable reasons the workbench
//!   distinguishes: missing observation, denied permission, unsupported
//!   platform, externally blocked);
//! - [`DiagnosticSchema`] descriptors for every diagnostic export contract.
//!   The descriptors are the one address schema identity lives at, so a future
//!   exporter cannot invent a second id or version for a capability that already
//!   has one.
//!
//! The registry that binds these states and schemas to `FeatureId`, scene
//! tokens, severity and evidence type lives in `taskmanager-ui-contract`;
//! localized labels and renderer-neutral projections live in
//! `taskmanager-application` and `taskmanager-shell`.

use serde::{Deserialize, Serialize};

use crate::core::device_state::{DeviceState, DeviceStatus};
use crate::core::failure::FailureKind;

/// One export-document schema: a stable identifier plus the numeric revision
/// exported beside it. Schemas are facts, so they live here rather than in a
/// renderer or an individual exporter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticSchema {
    pub id: &'static str,
    pub version: u32,
}

impl DiagnosticSchema {
    #[must_use]
    pub const fn new(id: &'static str, version: u32) -> Self {
        Self { id, version }
    }
}

/// Schema descriptor for full-system snapshot differential documents. Reuses
/// the identifier and revision already emitted by
/// [`crate::core::snapshot_diff::SnapshotDiffDocument`].
pub const SNAPSHOT_DIFF_SCHEMA: DiagnosticSchema = DiagnosticSchema::new(
    crate::core::snapshot_diff::SNAPSHOT_DIFF_SCHEMA_ID,
    crate::core::snapshot_diff::SNAPSHOT_DIFF_SCHEMA_VERSION,
);
/// Schema descriptor for Chrome Trace / Perfetto documents. Reuses the
/// identifier and revision already emitted by
/// [`crate::core::trace_export::ChromeTraceDocument`].
pub const TRACE_SCHEMA: DiagnosticSchema = DiagnosticSchema::new(
    crate::core::trace_export::TRACE_EXPORT_SCHEMA_ID,
    crate::core::trace_export::TRACE_EXPORT_SCHEMA_VERSION,
);
/// Schema descriptor for process ancestor-lineage timelines.
pub const PROCESS_LINEAGE_SCHEMA: DiagnosticSchema =
    DiagnosticSchema::new("taskforest.process-lineage.v1", 1);
/// Schema descriptor for cross-platform service dependency graphs.
pub const SERVICE_GRAPH_SCHEMA: DiagnosticSchema =
    DiagnosticSchema::new("taskforest.service-graph.v1", 1);
/// Schema descriptor for cross-platform startup critical chains.
pub const STARTUP_CHAIN_SCHEMA: DiagnosticSchema =
    DiagnosticSchema::new("taskforest.startup-chain.v1", 1);
/// Schema descriptor for SMART health trend observations.
pub const SMART_TREND_SCHEMA: DiagnosticSchema =
    DiagnosticSchema::new("taskforest.smart-trend.v1", 1);
/// Schema descriptor for correlated thermal/power/frequency observations.
pub const THERMAL_CORRELATION_SCHEMA: DiagnosticSchema =
    DiagnosticSchema::new("taskforest.thermal-correlation.v1", 1);
/// Schema descriptor for redaction manifests and compliance receipts.
pub const REDACTION_MANIFEST_SCHEMA: DiagnosticSchema =
    DiagnosticSchema::new("taskforest.redaction-manifest.v1", 1);

/// Every diagnostic export schema the workbench registers, in capability order.
pub const ALL_SCHEMA_IDS: [&str; 8] = [
    SNAPSHOT_DIFF_SCHEMA.id,
    TRACE_SCHEMA.id,
    PROCESS_LINEAGE_SCHEMA.id,
    SERVICE_GRAPH_SCHEMA.id,
    STARTUP_CHAIN_SCHEMA.id,
    SMART_TREND_SCHEMA.id,
    THERMAL_CORRELATION_SCHEMA.id,
    REDACTION_MANIFEST_SCHEMA.id,
];

/// The completeness of one diagnostic observation along a workbench chain.
///
/// `Observed` is the only available state. The remaining variants are the
/// four reasons a diagnostic cannot show a real value, kept distinct so a
/// missing sample, an access refusal, a platform limitation, and an external
/// tool/receipt block are never folded into the same "not available" bucket
/// and never replaced with a zero or an empty graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticEvidenceState {
    /// A real observation is present.
    Observed,
    /// The source was not observed: no sample, no endpoint, or a stale/moved
    /// identity. The fact stays absent; it is not zero.
    MissingObservation,
    /// The data exists but the current identity cannot read it (the permission
    /// model's typed refusal, including the escalation-aware refusal).
    PermissionDenied,
    /// The platform cannot supply this fact at all.
    Unsupported,
    /// An external provider, tool, receipt, or side artifact is unavailable or
    /// failed: a dependency, a timed-out provider, a rejected or faulted
    /// external step. This is not a platform limitation and not a data gap.
    ExternalBlocked,
}

impl DiagnosticEvidenceState {
    /// Every state, in declaration order.
    pub const ALL: [Self; 5] = [
        Self::Observed,
        Self::MissingObservation,
        Self::PermissionDenied,
        Self::Unsupported,
        Self::ExternalBlocked,
    ];

    /// Whether this state carries a real observation.
    #[must_use]
    pub const fn is_observed(self) -> bool {
        matches!(self, Self::Observed)
    }

    /// Stable machine-readable token used by exports and gates.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::MissingObservation => "missing_observation",
            Self::PermissionDenied => "permission_denied",
            Self::Unsupported => "unsupported",
            Self::ExternalBlocked => "external_blocked",
        }
    }

    /// Locale-catalog key owned by this vocabulary.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Observed => "diagnostic.state.observed",
            Self::MissingObservation => "diagnostic.state.missing_observation",
            Self::PermissionDenied => "diagnostic.state.permission_denied",
            Self::Unsupported => "diagnostic.state.unsupported",
            Self::ExternalBlocked => "diagnostic.state.external_blocked",
        }
    }

    /// Fold a core failure kind into the diagnostic-workbench state.
    ///
    /// This mapping is the single place a platform failure becomes a workbench
    /// state. It deliberately keeps the four unavailable reasons distinct:
    /// permission refusals stay permission, a standing platform gap stays
    /// unsupported, and everything that blocks the chain from the outside
    /// (a missing dependency, a timed-out or temporarily unavailable provider,
    /// a provider fault, a rejected request) becomes `ExternalBlocked`.
    /// A changed or detached target has no current observation, so it folds
    /// to `MissingObservation`; the underlying fact was never observed.
    #[must_use]
    pub const fn from_failure_kind(kind: FailureKind) -> Self {
        match kind {
            FailureKind::Unsupported => Self::Unsupported,
            FailureKind::PermissionDenied | FailureKind::RequiresEscalation => {
                Self::PermissionDenied
            }
            FailureKind::MissingDependency
            | FailureKind::TimedOut
            | FailureKind::TemporarilyUnavailable
            | FailureKind::ProviderFault
            | FailureKind::Rejected => Self::ExternalBlocked,
            FailureKind::IdentityChanged => Self::MissingObservation,
        }
    }

    /// Fold a legacy device-health status into the workbench state vocabulary.
    ///
    /// This keeps the shared five-state meaning aligned with existing facet
    /// `DeviceState` values: healthy is observed, a stale/missing observation
    /// stays missing, permission and unsupported map one-to-one, and a missing
    /// tool/dependency is an external block.
    #[must_use]
    pub const fn from_device_status(status: DeviceStatus) -> Self {
        match status {
            DeviceStatus::Healthy => Self::Observed,
            DeviceStatus::Stale => Self::MissingObservation,
            DeviceStatus::PermissionDenied => Self::PermissionDenied,
            DeviceStatus::MissingTool => Self::ExternalBlocked,
            DeviceStatus::Unsupported => Self::Unsupported,
        }
    }

    /// Fold a full device state, using only its status axis.
    #[must_use]
    pub const fn from_device_state(state: DeviceState) -> Self {
        Self::from_device_status(state.status)
    }
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_diagnostic_workbench_tests.rs"]
mod tests;
