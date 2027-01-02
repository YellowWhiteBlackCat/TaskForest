//! Behavior tests for the core per-process accelerator attribution model.

use super::*;
use crate::core::process_telemetry::{ProcessGpuEngineClass, ProcessGpuEngineUsage};

fn identity(pid: u32, start_token: u64) -> ProcessIdentity {
    ProcessIdentity { pid, start_token }
}

fn gpu_engine(name: &str) -> ProcessGpuEngineUsage {
    ProcessGpuEngineUsage::new(
        name,
        ScalarObservation::unavailable(FailureKind::TemporarilyUnavailable),
        ScalarObservation::default(),
        ScalarObservation::default(),
    )
}

#[test]
fn npu_absent_is_typed_unavailable_and_never_zero() {
    let absent = ProcessNpuAttribution::unavailable(DiagnosticEvidenceState::Unsupported);
    assert_eq!(absent.state, DiagnosticEvidenceState::Unsupported);
    assert!(absent.engines.is_empty());

    // Even an "observed" empty list is not a real observation: it degrades to
    // a typed missing observation rather than an observed zero.
    let empty = ProcessNpuAttribution::observed(Vec::new());
    assert_eq!(empty.state, DiagnosticEvidenceState::MissingObservation);
    assert!(empty.engines.is_empty());

    assert_eq!(
        ProcessNpuEngineUsage::kind_from_observed_name("accel-engine-compute"),
        NpuEngineKind::Compute
    );
    assert_eq!(
        ProcessNpuEngineUsage::kind_from_observed_name("matrix"),
        NpuEngineKind::Matrix
    );
    assert_eq!(
        ProcessNpuEngineUsage::kind_from_observed_name("vector"),
        NpuEngineKind::Vector
    );
    assert_eq!(
        ProcessNpuEngineUsage::kind_from_observed_name("video"),
        NpuEngineKind::Video
    );
    assert_eq!(
        ProcessNpuEngineUsage::kind_from_observed_name("copy"),
        NpuEngineKind::Copy
    );
    // Driver-looking names never classify an engine.
    assert_eq!(
        ProcessNpuEngineUsage::kind_from_observed_name("intel_vpu"),
        NpuEngineKind::Unknown
    );
    assert_eq!(
        ProcessNpuEngineUsage::kind_from_observed_name("mystery-engine"),
        NpuEngineKind::Unknown
    );
}

#[test]
fn memory_missing_categories_never_fabricate_zero_or_total() {
    let unavailable =
        AcceleratorMemoryAttribution::unavailable(DiagnosticEvidenceState::PermissionDenied);
    for fact in unavailable.facts() {
        assert_eq!(fact.state, DiagnosticEvidenceState::PermissionDenied);
        assert!(fact.current_bytes().is_none());
        assert_eq!(fact.source, AcceleratorMemorySource::Unspecified);
    }
    assert!(
        unavailable
            .dedicated_shared_total_bytes()
            .current_value()
            .is_none()
    );
    assert_eq!(
        unavailable
            .dedicated_shared_total_bytes()
            .availability()
            .failure(),
        Some(FailureKind::PermissionDenied)
    );

    let only_dedicated = AcceleratorMemoryAttribution::new(
        AcceleratorMemoryFact::observed(
            AcceleratorMemoryCategory::Dedicated,
            1_024,
            AcceleratorMemorySource::DrmFdinfoTotal,
            500,
        ),
        AcceleratorMemoryFact::unavailable(
            AcceleratorMemoryCategory::Shared,
            DiagnosticEvidenceState::MissingObservation,
        ),
        AcceleratorMemoryFact::unavailable(
            AcceleratorMemoryCategory::System,
            DiagnosticEvidenceState::MissingObservation,
        ),
        AcceleratorMemoryFact::unavailable(
            AcceleratorMemoryCategory::Unknown,
            DiagnosticEvidenceState::MissingObservation,
        ),
    );
    assert_eq!(only_dedicated.state, DiagnosticEvidenceState::Observed);
    assert_eq!(
        only_dedicated
            .fact(AcceleratorMemoryCategory::Dedicated)
            .current_bytes(),
        Some(1_024)
    );
    assert_eq!(
        only_dedicated
            .fact(AcceleratorMemoryCategory::Shared)
            .current_bytes(),
        None
    );
    // A dedicated-only observation must not become a dedicated+shared total.
    assert!(
        only_dedicated
            .dedicated_shared_total_bytes()
            .current_value()
            .is_none()
    );
    assert_eq!(
        only_dedicated
            .dedicated_shared_total_bytes()
            .availability()
            .failure(),
        Some(FailureKind::TemporarilyUnavailable)
    );

    let both = AcceleratorMemoryAttribution::new(
        AcceleratorMemoryFact::observed(
            AcceleratorMemoryCategory::Dedicated,
            1_024,
            AcceleratorMemorySource::DrmFdinfoTotal,
            500,
        ),
        AcceleratorMemoryFact::observed(
            AcceleratorMemoryCategory::Shared,
            2_048,
            AcceleratorMemorySource::DrmFdinfoMemory,
            600,
        ),
        AcceleratorMemoryFact::unavailable(
            AcceleratorMemoryCategory::System,
            DiagnosticEvidenceState::MissingObservation,
        ),
        AcceleratorMemoryFact::unavailable(
            AcceleratorMemoryCategory::Unknown,
            DiagnosticEvidenceState::MissingObservation,
        ),
    );
    let total = both.dedicated_shared_total_bytes();
    assert_eq!(total.current_value(), Some(&3_072_u64));
    assert_eq!(total.last_success_ms(), Some(600));
    // Fixed category order is part of the projection contract.
    let order: Vec<AcceleratorMemoryCategory> =
        both.facts().iter().map(|fact| fact.category).collect();
    assert_eq!(order, AcceleratorMemoryCategory::ALL.to_vec());
}

#[test]
fn memory_unavailable_normalizes_observed_state() {
    let fact = AcceleratorMemoryFact::unavailable(
        AcceleratorMemoryCategory::Dedicated,
        DiagnosticEvidenceState::Observed,
    );
    assert_eq!(fact.state, DiagnosticEvidenceState::MissingObservation);
    assert!(fact.current_bytes().is_none());
    assert_eq!(
        failure_kind_for_state(DiagnosticEvidenceState::Observed),
        None
    );
    assert_eq!(
        failure_kind_for_state(DiagnosticEvidenceState::Unsupported),
        Some(FailureKind::Unsupported)
    );
    assert_eq!(
        failure_kind_for_state(DiagnosticEvidenceState::ExternalBlocked),
        Some(FailureKind::ProviderFault)
    );
}

#[test]
fn process_new_sorts_bounds_and_derives_state() {
    let mut gpu_engines = Vec::new();
    for index in 0..70 {
        gpu_engines.push(gpu_engine(&format!("engine-{index:02}")));
    }
    gpu_engines.reverse();
    let gpu = ProcessGpuEngines {
        state: DeviceState::healthy(1_000),
        engines: gpu_engines,
    };
    let mut npu_engines = Vec::new();
    for index in 0..66 {
        npu_engines.push(ProcessNpuEngineUsage::new(
            format!("npu-{index:02}"),
            ScalarObservation::unavailable(FailureKind::TemporarilyUnavailable),
            ScalarObservation::available(index as u64, 1_000),
            ScalarObservation::default(),
        ));
    }
    npu_engines.reverse();
    let (npu, npu_excess) = ProcessNpuAttribution::bounded(npu_engines);
    assert_eq!(npu_excess, 2);
    assert_eq!(npu.engines.len(), MAX_ACCELERATOR_ENGINES_PER_PROCESS);
    assert_eq!(npu.engines[0].name, "npu-00");

    let memory =
        AcceleratorMemoryAttribution::unavailable(DiagnosticEvidenceState::MissingObservation);
    let truncation = AcceleratorAttributionTruncation {
        npu_engines_truncated: npu_excess,
        ..AcceleratorAttributionTruncation::default()
    };
    let process = ProcessAcceleratorAttribution::new(identity(42, 7), gpu, npu, memory, truncation);
    assert_eq!(process.state, DiagnosticEvidenceState::Observed);
    assert_eq!(
        process.gpu_engines.engines.len(),
        MAX_ACCELERATOR_ENGINES_PER_PROCESS
    );
    assert_eq!(process.gpu_engines.engines[0].name, "engine-00");
    assert_eq!(process.truncation.gpu_engines_truncated, 6);
    assert_eq!(process.truncation.npu_engines_truncated, 2);
    assert!(process.truncation.is_truncated());
    assert!(process.has_observed_accelerator());
    assert_eq!(
        process
            .gpu_engines
            .engines
            .iter()
            .find(|engine| engine.name == "engine-00")
            .map(ProcessGpuEngineUsage::engine_class),
        Some(ProcessGpuEngineClass::Unknown)
    );
}

#[test]
fn unavailable_process_has_no_rows_and_typed_states() {
    let process = ProcessAcceleratorAttribution::unavailable(
        identity(9, 11),
        DiagnosticEvidenceState::PermissionDenied,
        2_000,
    );
    assert_eq!(process.state, DiagnosticEvidenceState::PermissionDenied);
    assert_eq!(
        process.gpu_engines.state.status,
        DeviceStatus::PermissionDenied
    );
    assert!(process.gpu_engines.engines.is_empty());
    assert_eq!(process.npu.state, DiagnosticEvidenceState::PermissionDenied);
    assert!(process.npu.engines.is_empty());
    assert_eq!(
        process.memory.state,
        DiagnosticEvidenceState::PermissionDenied
    );
    assert!(!process.has_observed_accelerator());
}

#[test]
fn collection_sorts_bounds_and_round_trips() {
    let late = ProcessAcceleratorAttribution::unavailable(
        identity(9, 90),
        DiagnosticEvidenceState::MissingObservation,
        1_000,
    );
    let early = ProcessAcceleratorAttribution::unavailable(
        identity(3, 30),
        DiagnosticEvidenceState::MissingObservation,
        1_000,
    );
    let collection = AcceleratorAttributionCollection::observed(1_000, vec![late, early], 4);
    assert_eq!(collection.state, DiagnosticEvidenceState::Observed);
    assert_eq!(collection.truncated_processes, 4);
    let order: Vec<u32> = collection
        .processes
        .iter()
        .map(|process| process.identity.pid)
        .collect();
    assert_eq!(order, vec![3, 9]);
    assert!(collection.process(identity(9, 90)).is_some());
    assert!(collection.process(identity(9, 91)).is_none());

    let mut many = Vec::new();
    for pid in 0..(MAX_ACCELERATOR_ATTRIBUTION_PROCESSES as u32 + 2) {
        many.push(ProcessAcceleratorAttribution::unavailable(
            identity(pid, 1),
            DiagnosticEvidenceState::MissingObservation,
            1_000,
        ));
    }
    let bounded = AcceleratorAttributionCollection::observed(1_000, many, 0);
    assert_eq!(
        bounded.processes.len(),
        MAX_ACCELERATOR_ATTRIBUTION_PROCESSES
    );
    assert_eq!(bounded.truncated_processes, 2);
    assert_eq!(bounded.processes[0].identity.pid, 0);

    let unavailable = AcceleratorAttributionCollection::unavailable(
        DiagnosticEvidenceState::PermissionDenied,
        2_000,
    );
    assert_eq!(unavailable.state, DiagnosticEvidenceState::PermissionDenied);
    assert!(unavailable.is_empty());
}

#[test]
fn accelerator_attribution_round_trips_through_serde() {
    let gpu = ProcessGpuEngines {
        state: DeviceState::healthy(5_000),
        engines: vec![ProcessGpuEngineUsage::new(
            "render",
            ScalarObservation::unavailable(FailureKind::TemporarilyUnavailable),
            ScalarObservation::available(500_000, 5_000),
            ScalarObservation::default(),
        )],
    };
    let npu = ProcessNpuAttribution::observed(vec![ProcessNpuEngineUsage::new(
        "compute",
        ScalarObservation::unavailable(FailureKind::TemporarilyUnavailable),
        ScalarObservation::available(250_000, 5_000),
        ScalarObservation::default(),
    )]);
    let memory = AcceleratorMemoryAttribution::new(
        AcceleratorMemoryFact::observed(
            AcceleratorMemoryCategory::Dedicated,
            4_096,
            AcceleratorMemorySource::DrmFdinfoTotal,
            5_000,
        ),
        AcceleratorMemoryFact::unavailable(
            AcceleratorMemoryCategory::Shared,
            DiagnosticEvidenceState::MissingObservation,
        ),
        AcceleratorMemoryFact::unavailable(
            AcceleratorMemoryCategory::System,
            DiagnosticEvidenceState::MissingObservation,
        ),
        AcceleratorMemoryFact::unavailable(
            AcceleratorMemoryCategory::Unknown,
            DiagnosticEvidenceState::MissingObservation,
        ),
    );
    let process = ProcessAcceleratorAttribution::new(
        identity(77, 12),
        gpu,
        npu,
        memory,
        AcceleratorAttributionTruncation::default(),
    );
    let encoded = serde_json::to_string(&process).expect("process serializes");
    let decoded: ProcessAcceleratorAttribution =
        serde_json::from_str(&encoded).expect("process deserializes");
    assert_eq!(decoded, process);
    assert_eq!(
        decoded.gpu_engines.engines[0].engine_class(),
        ProcessGpuEngineClass::Render3D
    );
    assert_eq!(decoded.npu.engines[0].kind, NpuEngineKind::Compute);
    assert_eq!(
        decoded
            .memory
            .fact(AcceleratorMemoryCategory::Dedicated)
            .current_bytes(),
        Some(4_096)
    );
}
