//! Shared diagnostic-workbench state and schema contracts.

use std::collections::BTreeSet;

use crate::core::DiagnosticSourceIdentity;
use crate::core::SystemSnapshot;
use crate::core::diagnostic_workbench::{
    ALL_SCHEMA_IDS, DiagnosticEvidenceState, DiagnosticSchema, PROCESS_LINEAGE_SCHEMA,
    REDACTION_MANIFEST_SCHEMA, SERVICE_GRAPH_SCHEMA, SMART_TREND_SCHEMA, SNAPSHOT_DIFF_SCHEMA,
    STARTUP_CHAIN_SCHEMA, THERMAL_CORRELATION_SCHEMA, TRACE_SCHEMA,
};
use crate::core::failure::FailureKind;
use crate::core::snapshot_diff::{
    SNAPSHOT_DIFF_SCHEMA_ID, SNAPSHOT_DIFF_SCHEMA_VERSION, SnapshotDiffDocument, SnapshotEndpoint,
    diff_system_snapshots,
};
use crate::core::trace_export::{
    TRACE_EXPORT_SCHEMA_ID, TRACE_EXPORT_SCHEMA_VERSION, build_chrome_trace,
};

#[test]
fn exporter_documents_and_workbench_descriptors_share_schema_identity() {
    assert_eq!(SNAPSHOT_DIFF_SCHEMA.id, SNAPSHOT_DIFF_SCHEMA_ID);
    assert_eq!(SNAPSHOT_DIFF_SCHEMA.version, SNAPSHOT_DIFF_SCHEMA_VERSION);
    assert_eq!(TRACE_SCHEMA.id, TRACE_EXPORT_SCHEMA_ID);
    assert_eq!(TRACE_SCHEMA.version, TRACE_EXPORT_SCHEMA_VERSION);

    let source = DiagnosticSourceIdentity::new("unit-host", "taskforest-test");
    let trace = build_chrome_trace(&source, &[]);
    assert_eq!(trace.other_data["schema"], TRACE_SCHEMA.id);
    assert_eq!(
        trace.other_data["schema_version"],
        TRACE_SCHEMA.version.to_string()
    );
}

#[test]
fn every_diagnostic_capability_has_a_unique_v1_schema() {
    let schemas = [
        SNAPSHOT_DIFF_SCHEMA,
        TRACE_SCHEMA,
        PROCESS_LINEAGE_SCHEMA,
        SERVICE_GRAPH_SCHEMA,
        STARTUP_CHAIN_SCHEMA,
        SMART_TREND_SCHEMA,
        THERMAL_CORRELATION_SCHEMA,
        REDACTION_MANIFEST_SCHEMA,
    ];
    let ids: BTreeSet<&str> = schemas.iter().map(|schema| schema.id).collect();
    assert_eq!(ids.len(), schemas.len());
    assert_eq!(ALL_SCHEMA_IDS.len(), schemas.len());
    for schema in schemas {
        assert_eq!(schema.version, 1);
        assert!(schema.id.starts_with("taskforest."));
        assert!(schema.id.ends_with(".v1"));
        assert_eq!(DiagnosticSchema::new(schema.id, schema.version), schema);
    }
}

#[test]
fn failed_observations_keep_the_four_unavailable_reasons_distinct() {
    assert_eq!(
        DiagnosticEvidenceState::from_failure_kind(FailureKind::PermissionDenied),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        DiagnosticEvidenceState::from_failure_kind(FailureKind::RequiresEscalation),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        DiagnosticEvidenceState::from_failure_kind(FailureKind::Unsupported),
        DiagnosticEvidenceState::Unsupported
    );
    for kind in [
        FailureKind::MissingDependency,
        FailureKind::TimedOut,
        FailureKind::TemporarilyUnavailable,
        FailureKind::ProviderFault,
        FailureKind::Rejected,
    ] {
        assert_eq!(
            DiagnosticEvidenceState::from_failure_kind(kind),
            DiagnosticEvidenceState::ExternalBlocked
        );
    }
    assert_eq!(
        DiagnosticEvidenceState::from_failure_kind(FailureKind::IdentityChanged),
        DiagnosticEvidenceState::MissingObservation
    );

    let states = DiagnosticEvidenceState::ALL;
    let codes: BTreeSet<&str> = states.iter().map(|state| state.stable_code()).collect();
    let keys: BTreeSet<&str> = states.iter().map(|state| state.i18n_key()).collect();
    assert_eq!(codes.len(), states.len());
    assert_eq!(keys.len(), states.len());
    assert_eq!(states.iter().filter(|state| state.is_observed()).count(), 1);
    assert_eq!(
        codes,
        BTreeSet::from([
            "observed",
            "missing_observation",
            "permission_denied",
            "unsupported",
            "external_blocked",
        ])
    );
}

#[test]
fn snapshot_diff_document_uses_the_same_schema_identity() {
    let source = DiagnosticSourceIdentity::new("host", "test");
    let base = SystemSnapshot {
        timestamp_ms: 1,
        ..SystemSnapshot::default()
    };
    let target = SystemSnapshot {
        timestamp_ms: 2,
        ..SystemSnapshot::default()
    };
    let diff = diff_system_snapshots(
        &SnapshotEndpoint::new(&source, &base, &[], None),
        &SnapshotEndpoint::new(&source, &target, &[], None),
    );
    let document = SnapshotDiffDocument::from_diff(diff);
    assert_eq!(document.schema, SNAPSHOT_DIFF_SCHEMA_ID);
    assert_eq!(document.schema_version, SNAPSHOT_DIFF_SCHEMA_VERSION);
    let json: serde_json::Value =
        serde_json::from_str(&document.encode_json().expect("diff encodes")).expect("json");
    assert_eq!(json["schema"], SNAPSHOT_DIFF_SCHEMA.id);
    assert_eq!(json["schema_version"], SNAPSHOT_DIFF_SCHEMA.version);
}
