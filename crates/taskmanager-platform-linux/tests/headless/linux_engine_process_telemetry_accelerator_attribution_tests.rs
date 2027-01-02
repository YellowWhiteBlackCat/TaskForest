//! Behavior tests for the Linux per-process accelerator attribution seam.

use super::*;
#[cfg(target_os = "linux")]
use taskforest_contract::ProviderFailure;
use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::npu::NpuEngineKind;
use taskforest_core::core::process_telemetry::ProcessGpuEngineClass;

const FDINFO_I915: &str = "\
pos:\t0
flags:\t0100002
drm-driver:\ti915
drm-pdev:\t0000:00:02.0
drm-client-id:\t7
drm-engine-render:\t500000 ns
drm-engine-video:\t1250000 ns
drm-engine-copy:\t0 ns
drm-memory-vram:\t1024 KiB
drm-memory-gtt:\t2048 KiB
drm-memory-system:\t4096 KiB
";

const FDINFO_AMDGPU: &str = "\
drm-driver:\tamdgpu
drm-pdev:\t0000:03:00.0
drm-client-id:\t9
drm-engine-gfx:\t1000000 ns
drm-engine-compute:\t250000 ns
drm-engine-sdma:\t50000 ns
drm-engine-dec:\t25000 ns
drm-engine-enc:\t12500 ns
drm-memory-vram:\t2 MiB
drm-memory-gtt:\t1 MiB
";

const FDINFO_XE: &str = "\
drm-driver:\txe
drm-client-id:\t20
drm-total-system:\t17204 KiB
drm-total-gtt:\t176 KiB
drm-total-busy-rcs:\t750000000 ns
drm-total-cycles-ccs:\t643228675411
";

const FDINFO_XE_CYCLES_ONLY: &str = "\
drm-driver:\txe
drm-client-id:\t20
drm-total-system:\t17204 KiB
drm-total-gtt:\t176 KiB
drm-total-cycles-rcs:\t643228675411
";

#[test]
fn parse_i915_fdinfo_maps_engines_and_memory_categories() {
    let parsed = parse_accelerator_fdinfo(FDINFO_I915, 512);
    assert!(parsed.saw_drm_keys);
    assert!(!parsed.saw_accel_keys);
    assert_eq!(parsed.lines_truncated, 0);
    assert_eq!(parsed.gpu_engines.len(), 3);
    assert_eq!(
        parsed.gpu_engines.get("render").and_then(|c| c.ns),
        Some(500_000)
    );
    assert_eq!(
        parsed.gpu_engines.get("video").and_then(|c| c.ns),
        Some(1_250_000)
    );
    assert_eq!(parsed.gpu_engines.get("copy").and_then(|c| c.ns), Some(0));
    assert!(!parsed.gpu_engines.contains_key("drm-memory-vram"));

    let dedicated = parsed
        .memory
        .get(&AcceleratorMemoryCategory::Dedicated)
        .expect("dedicated memory parsed");
    assert_eq!(dedicated.bytes, 1024 * 1024);
    assert_eq!(dedicated.source, AcceleratorMemorySource::DrmFdinfoMemory);
    let shared = parsed
        .memory
        .get(&AcceleratorMemoryCategory::Shared)
        .expect("shared memory parsed");
    assert_eq!(shared.bytes, 2048 * 1024);
    let system = parsed
        .memory
        .get(&AcceleratorMemoryCategory::System)
        .expect("system memory parsed");
    assert_eq!(system.bytes, 4096 * 1024);
    assert!(
        !parsed
            .memory
            .contains_key(&AcceleratorMemoryCategory::Unknown)
    );

    assert_eq!(
        memory_category_for_region("vram0"),
        AcceleratorMemoryCategory::Dedicated
    );
    assert_eq!(
        memory_category_for_region("gtt"),
        AcceleratorMemoryCategory::Shared
    );
    assert_eq!(
        memory_category_for_region("system"),
        AcceleratorMemoryCategory::System
    );
    assert_eq!(
        memory_category_for_region("cpu"),
        AcceleratorMemoryCategory::Unknown
    );
    assert_eq!(parse_accelerator_memory_bytes("1 KiB"), Some(1_024));
    assert_eq!(
        parse_accelerator_memory_bytes("2 MiB"),
        Some(2 * 1024 * 1024)
    );
    assert_eq!(parse_accelerator_memory_bytes("1 B"), Some(1));
    assert_eq!(parse_accelerator_memory_bytes("1024"), None);
    assert_eq!(parse_accelerator_memory_bytes("1 KiB extra"), None);
    assert_eq!(
        parse_accelerator_memory_bytes("18446744073709551615 GiB"),
        None
    );
}

#[test]
fn parse_xe_fdinfo_separates_busy_ns_cycles_and_total_memory() {
    let parsed = parse_accelerator_fdinfo(FDINFO_XE, 512);
    assert_eq!(
        parsed.gpu_engines.get("rcs").and_then(|c| c.ns),
        Some(750_000_000)
    );
    assert!(
        parsed
            .gpu_engines
            .get("rcs")
            .and_then(|c| c.cycles)
            .is_none()
    );
    assert_eq!(
        parsed.gpu_engines.get("ccs").and_then(|c| c.cycles),
        Some(643_228_675_411)
    );
    assert!(parsed.gpu_engines.get("ccs").and_then(|c| c.ns).is_none());
    // `drm-total-busy-*` and `drm-total-cycles-*` must not leak into memory.
    assert!(
        !parsed
            .memory
            .contains_key(&AcceleratorMemoryCategory::Unknown)
    );
    let system = parsed
        .memory
        .get(&AcceleratorMemoryCategory::System)
        .expect("xe system memory parsed");
    assert_eq!(system.bytes, 17_204 * 1024);
    assert_eq!(system.source, AcceleratorMemorySource::DrmFdinfoTotal);
    let shared = parsed
        .memory
        .get(&AcceleratorMemoryCategory::Shared)
        .expect("xe gtt memory parsed");
    assert_eq!(shared.bytes, 176 * 1024);
    assert_eq!(shared.source, AcceleratorMemorySource::DrmFdinfoTotal);
    assert!(
        !parsed
            .memory
            .contains_key(&AcceleratorMemoryCategory::Dedicated)
    );

    let cycles_only = parse_accelerator_fdinfo(FDINFO_XE_CYCLES_ONLY, 512);
    assert_eq!(
        cycles_only.gpu_engines.get("rcs").and_then(|c| c.cycles),
        Some(643_228_675_411)
    );
    assert!(
        cycles_only
            .gpu_engines
            .get("rcs")
            .and_then(|c| c.ns)
            .is_none()
    );
}

#[test]
fn parse_bounds_lines_and_rejects_malformed_values() {
    let text = "\
drm-engine-render:\t100 ns
drm-engine-video:\t200 ns
drm-engine-copy:\t300 ns
drm-engine-compute:\t400 ns
";
    let bounded = parse_accelerator_fdinfo(text, 2);
    assert_eq!(bounded.lines_truncated, 2);
    assert_eq!(bounded.gpu_engines.len(), 2);
    assert_eq!(
        bounded.gpu_engines.get("render").and_then(|c| c.ns),
        Some(100)
    );
    assert_eq!(
        bounded.gpu_engines.get("video").and_then(|c| c.ns),
        Some(200)
    );
    assert!(!bounded.gpu_engines.contains_key("copy"));
    assert!(!bounded.gpu_engines.contains_key("compute"));

    let malformed = parse_accelerator_fdinfo(
        "\
drm-engine-bad-unit:\t500 bytes
drm-engine-missing-unit:\t500
drm-engine-:\t5 ns
drm-engine-extra:\t5 ns extra
drm-cycles-ok:\t42
",
        64,
    );
    assert!(!malformed.gpu_engines.contains_key("bad-unit"));
    assert!(!malformed.gpu_engines.contains_key("missing-unit"));
    assert!(!malformed.gpu_engines.contains_key(""));
    assert!(!malformed.gpu_engines.contains_key("extra"));
    assert_eq!(
        malformed.gpu_engines.get("ok").and_then(|c| c.cycles),
        Some(42)
    );
    assert!(parse_accelerator_fdinfo("", 16).gpu_engines.is_empty());
}

#[test]
fn classify_target_distinguishes_gpu_and_npu_and_ignores_other_fds() {
    assert_eq!(
        classify_accelerator_target("/dev/dri/renderD128"),
        Some(AcceleratorDescriptorKind::Gpu)
    );
    assert_eq!(
        classify_accelerator_target("/dev/dri/card0"),
        Some(AcceleratorDescriptorKind::Gpu)
    );
    assert_eq!(
        classify_accelerator_target("/dev/dri/by-path/pci-0000:03:00.0-render"),
        Some(AcceleratorDescriptorKind::Gpu)
    );
    assert_eq!(
        classify_accelerator_target("/dev/accel/accel0"),
        Some(AcceleratorDescriptorKind::Npu)
    );
    assert_eq!(classify_accelerator_target("/dev/null"), None);
    assert_eq!(classify_accelerator_target("socket:[4242]"), None);
}

#[test]
fn io_error_mapping_keeps_unavailable_reasons_distinct() {
    assert_eq!(
        evidence_state_for_io_error(&io::Error::from(io::ErrorKind::PermissionDenied)),
        DiagnosticEvidenceState::PermissionDenied
    );
    assert_eq!(
        evidence_state_for_io_error(&io::Error::from(io::ErrorKind::NotFound)),
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(
        evidence_state_for_io_error(&io::Error::from(io::ErrorKind::Unsupported)),
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        evidence_state_for_io_error(&io::Error::from(io::ErrorKind::TimedOut)),
        DiagnosticEvidenceState::ExternalBlocked
    );
}

#[cfg(target_os = "linux")]
fn fixture_root(label: &str) -> std::path::PathBuf {
    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-accel-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create fixture root");
    root
}

#[cfg(target_os = "linux")]
fn stat_line(starttime: u64) -> String {
    format!("42 (app) S 1 2 3 4 5 6 7 8 9 10 100 50 0 0 20 0 1 0 {starttime}")
}

#[cfg(target_os = "linux")]
fn write_proc_identity(proc_root: &std::path::Path, pid: u32, start_token: u64) {
    let pid_dir = proc_root.join(pid.to_string());
    std::fs::create_dir_all(&pid_dir).expect("create pid dir");
    std::fs::write(pid_dir.join("stat"), stat_line(start_token)).expect("write stat fixture");
}

#[cfg(target_os = "linux")]
fn link_fd(proc_dir: &std::path::Path, fd: u32, target: &str) {
    use std::os::unix::fs::symlink;
    let fd_dir = proc_dir.join("fd");
    std::fs::create_dir_all(&fd_dir).expect("create fd dir");
    symlink(target, fd_dir.join(fd.to_string())).expect("symlink fd");
}

#[cfg(target_os = "linux")]
fn write_fdinfo(proc_dir: &std::path::Path, fd: u32, body: &str) {
    let dir = proc_dir.join("fdinfo");
    std::fs::create_dir_all(&dir).expect("create fdinfo dir");
    std::fs::write(dir.join(fd.to_string()), body).expect("write fdinfo fixture");
}

#[cfg(target_os = "linux")]
fn identity(pid: u32, start_token: u64) -> ProcessIdentity {
    ProcessIdentity { pid, start_token }
}

#[cfg(target_os = "linux")]
#[test]
fn collect_i915_gpu_engines_memory_rates_and_absent_npu() {
    let root = fixture_root("i915");
    write_proc_identity(&root, 42, 777);
    let proc_dir = root.join("42");
    link_fd(&proc_dir, 3, "/dev/dri/renderD128");
    write_fdinfo(&proc_dir, 3, FDINFO_I915);

    let mut collector = ProcessAcceleratorAttributionCollector::default();
    let limits = AcceleratorAttributionLimits::default();
    let process = collector
        .collect_pinned(&root, identity(42, 777), 5_000, &limits)
        .expect("identity matches");
    assert_eq!(process.identity, identity(42, 777));
    assert_eq!(process.state, DiagnosticEvidenceState::Observed);
    assert_eq!(process.gpu_engines.state, DeviceState::healthy(5_000));
    let names: Vec<&str> = process
        .gpu_engines
        .engines
        .iter()
        .map(|engine| engine.name.as_str())
        .collect();
    assert_eq!(names, vec!["copy", "render", "video"]);
    let render = process
        .gpu_engines
        .engines
        .iter()
        .find(|engine| engine.name == "render")
        .expect("render engine");
    assert_eq!(render.engine_class(), ProcessGpuEngineClass::Render3D);
    assert_eq!(render.engine_time_ns.current_value(), Some(&500_000_u64));
    // First sighting is a typed cold-start gap, never a fabricated zero.
    assert!(render.usage_pct.current_value().is_none());
    assert_eq!(
        render.usage_pct.availability().failure(),
        Some(FailureKind::TemporarilyUnavailable)
    );
    let video = process
        .gpu_engines
        .engines
        .iter()
        .find(|engine| engine.name == "video")
        .expect("video engine");
    assert_eq!(video.engine_class(), ProcessGpuEngineClass::VideoDecode);

    let memory = &process.memory;
    assert_eq!(memory.state, DiagnosticEvidenceState::Observed);
    assert_eq!(
        memory
            .fact(AcceleratorMemoryCategory::Dedicated)
            .current_bytes(),
        Some(1024 * 1024)
    );
    assert_eq!(
        memory
            .fact(AcceleratorMemoryCategory::Shared)
            .current_bytes(),
        Some(2048 * 1024)
    );
    assert_eq!(
        memory
            .fact(AcceleratorMemoryCategory::System)
            .current_bytes(),
        Some(4096 * 1024)
    );
    assert_eq!(
        memory.fact(AcceleratorMemoryCategory::Unknown).state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert_eq!(
        memory.fact(AcceleratorMemoryCategory::Dedicated).source,
        AcceleratorMemorySource::DrmFdinfoMemory
    );
    assert_eq!(
        memory.dedicated_shared_total_bytes().current_value(),
        Some(&(3072 * 1024))
    );
    assert_eq!(process.npu.state, DiagnosticEvidenceState::Unsupported);
    assert!(process.npu.engines.is_empty());
    assert!(!process.truncation.is_truncated());

    // Second tick converts the cumulative delta into a typed rate.
    let updated = FDINFO_I915.replace(
        "drm-engine-render:\t500000 ns",
        "drm-engine-render:\t500500000 ns",
    );
    write_fdinfo(&proc_dir, 3, &updated);
    let second = collector
        .collect_pinned(&root, identity(42, 777), 6_000, &limits)
        .expect("identity matches");
    let render_second = second
        .gpu_engines
        .engines
        .iter()
        .find(|engine| engine.name == "render")
        .expect("render engine");
    assert_eq!(
        render_second.usage_pct.current_value().copied(),
        Some(50.0_f32)
    );

    std::fs::remove_dir_all(&root).expect("cleanup fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn collect_xe_cycles_never_fabricates_usage_or_dedicated_memory() {
    let root = fixture_root("xe");
    write_proc_identity(&root, 42, 777);
    let proc_dir = root.join("42");
    link_fd(&proc_dir, 4, "/dev/dri/renderD128");
    write_fdinfo(&proc_dir, 4, FDINFO_XE_CYCLES_ONLY);

    let mut collector = ProcessAcceleratorAttributionCollector::default();
    let process = collector
        .collect_pinned(
            &root,
            identity(42, 777),
            5_000,
            &AcceleratorAttributionLimits::default(),
        )
        .expect("identity matches");
    let rcs = process
        .gpu_engines
        .engines
        .iter()
        .find(|engine| engine.name == "rcs")
        .expect("rcs engine");
    assert_eq!(rcs.engine_class(), ProcessGpuEngineClass::Render3D);
    assert!(rcs.engine_time_ns.current_value().is_none());
    assert_eq!(
        rcs.engine_cycles.current_value(),
        Some(&643_228_675_411_u64)
    );
    assert!(rcs.usage_pct.current_value().is_none());
    assert_eq!(
        rcs.usage_pct.availability().failure(),
        Some(FailureKind::TemporarilyUnavailable)
    );

    let memory = &process.memory;
    assert_eq!(
        memory
            .fact(AcceleratorMemoryCategory::System)
            .current_bytes(),
        Some(17_204 * 1024)
    );
    assert_eq!(
        memory
            .fact(AcceleratorMemoryCategory::Shared)
            .current_bytes(),
        Some(176 * 1024)
    );
    assert_eq!(
        memory.fact(AcceleratorMemoryCategory::Dedicated).state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert!(
        memory
            .fact(AcceleratorMemoryCategory::Dedicated)
            .current_bytes()
            .is_none()
    );
    // Dedicated is missing, so the dedicated+shared total is not fabricated.
    assert!(
        memory
            .dedicated_shared_total_bytes()
            .current_value()
            .is_none()
    );
    assert_eq!(
        memory.fact(AcceleratorMemoryCategory::System).source,
        AcceleratorMemorySource::DrmFdinfoTotal
    );

    std::fs::remove_dir_all(&root).expect("cleanup fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn collect_amd_engine_classes_and_memory_sum() {
    let root = fixture_root("amd");
    write_proc_identity(&root, 42, 777);
    let proc_dir = root.join("42");
    link_fd(&proc_dir, 5, "/dev/dri/renderD129");
    write_fdinfo(&proc_dir, 5, FDINFO_AMDGPU);

    let mut collector = ProcessAcceleratorAttributionCollector::default();
    let process = collector
        .collect_pinned(
            &root,
            identity(42, 777),
            5_000,
            &AcceleratorAttributionLimits::default(),
        )
        .expect("identity matches");
    let class_for = |name: &str| {
        process
            .gpu_engines
            .engines
            .iter()
            .find(|engine| engine.name == name)
            .map(|engine| engine.engine_class())
    };
    assert_eq!(class_for("gfx"), Some(ProcessGpuEngineClass::Render3D));
    assert_eq!(class_for("compute"), Some(ProcessGpuEngineClass::Compute));
    assert_eq!(class_for("sdma"), Some(ProcessGpuEngineClass::Copy));
    assert_eq!(class_for("dec"), Some(ProcessGpuEngineClass::VideoDecode));
    assert_eq!(class_for("enc"), Some(ProcessGpuEngineClass::VideoEncode));
    assert_eq!(
        process
            .memory
            .fact(AcceleratorMemoryCategory::Dedicated)
            .current_bytes(),
        Some(2 * 1024 * 1024)
    );
    assert_eq!(
        process
            .memory
            .fact(AcceleratorMemoryCategory::Shared)
            .current_bytes(),
        Some(1024 * 1024)
    );
    assert_eq!(
        process
            .memory
            .dedicated_shared_total_bytes()
            .current_value(),
        Some(&(3 * 1024 * 1024))
    );
    assert_eq!(
        process.memory.fact(AcceleratorMemoryCategory::System).state,
        DiagnosticEvidenceState::MissingObservation
    );

    std::fs::remove_dir_all(&root).expect("cleanup fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn engine_class_uses_observed_key_names_not_driver_name() {
    let root = fixture_root("no-driver-guess");
    write_proc_identity(&root, 42, 777);
    let proc_dir = root.join("42");
    link_fd(&proc_dir, 3, "/dev/dri/renderD128");
    write_fdinfo(
        &proc_dir,
        3,
        "drm-driver:\ti915\ndrm-engine-mystery:\t100 ns\ndrm-engine-render:\t200 ns\n",
    );
    let mut collector = ProcessAcceleratorAttributionCollector::default();
    let process = collector
        .collect_pinned(
            &root,
            identity(42, 777),
            5_000,
            &AcceleratorAttributionLimits::default(),
        )
        .expect("identity matches");
    let class_for = |name: &str| {
        process
            .gpu_engines
            .engines
            .iter()
            .find(|engine| engine.name == name)
            .map(|engine| engine.engine_class())
    };
    assert_eq!(class_for("mystery"), Some(ProcessGpuEngineClass::Unknown));
    assert_eq!(class_for("render"), Some(ProcessGpuEngineClass::Render3D));
    std::fs::remove_dir_all(&root).expect("cleanup fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn collect_npu_accel_fdinfo_observed_and_absent_or_unrecognized_typed() {
    let root = fixture_root("npu");
    write_proc_identity(&root, 42, 777);
    let proc_dir = root.join("42");
    link_fd(&proc_dir, 8, "/dev/accel/accel0");
    write_fdinfo(
        &proc_dir,
        8,
        "accel-engine-matrix:\t100 ns\naccel-engine-compute:\t500 ns\n",
    );
    let mut collector = ProcessAcceleratorAttributionCollector::default();
    let limits = AcceleratorAttributionLimits::default();
    let process = collector
        .collect_pinned(&root, identity(42, 777), 5_000, &limits)
        .expect("identity matches");
    assert_eq!(process.npu.state, DiagnosticEvidenceState::Observed);
    let names: Vec<&str> = process
        .npu
        .engines
        .iter()
        .map(|engine| engine.name.as_str())
        .collect();
    assert_eq!(names, vec!["compute", "matrix"]);
    let compute = &process.npu.engines[0];
    assert_eq!(compute.kind, NpuEngineKind::Compute);
    assert_eq!(compute.engine_time_ns.current_value(), Some(&500_u64));
    assert!(compute.utilization_pct.current_value().is_none());
    assert_eq!(
        compute.utilization_pct.availability().failure(),
        Some(FailureKind::TemporarilyUnavailable)
    );
    // No GPU descriptor: the GPU facet is an honest healthy empty.
    assert_eq!(process.gpu_engines.state, DeviceState::healthy(5_000));
    assert!(process.gpu_engines.engines.is_empty());

    // Standard DRM engine keys under /dev/accel/ are recognized too.
    let root_standard = fixture_root("npu-standard");
    write_proc_identity(&root_standard, 42, 777);
    let proc_dir_standard = root_standard.join("42");
    link_fd(&proc_dir_standard, 8, "/dev/accel/accel0");
    write_fdinfo(
        &proc_dir_standard,
        8,
        "drm-driver:\tintel_vpu\ndrm-engine-compute:\t400 ns\n",
    );
    let mut collector_standard = ProcessAcceleratorAttributionCollector::default();
    let standard = collector_standard
        .collect_pinned(&root_standard, identity(42, 777), 5_000, &limits)
        .expect("identity matches");
    assert_eq!(standard.npu.state, DiagnosticEvidenceState::Observed);
    assert_eq!(standard.npu.engines.len(), 1);
    assert_eq!(standard.npu.engines[0].kind, NpuEngineKind::Compute);

    // Accel descriptor without recognized engine keys is MissingObservation.
    let root_empty = fixture_root("npu-no-engines");
    write_proc_identity(&root_empty, 42, 777);
    let proc_dir_empty = root_empty.join("42");
    link_fd(&proc_dir_empty, 8, "/dev/accel/accel0");
    write_fdinfo(
        &proc_dir_empty,
        8,
        "drm-driver:\tintel_vpu\ndrm-client-id:\t1\n",
    );
    let mut collector_empty = ProcessAcceleratorAttributionCollector::default();
    let unrecognized = collector_empty
        .collect_pinned(&root_empty, identity(42, 777), 5_000, &limits)
        .expect("identity matches");
    assert_eq!(
        unrecognized.npu.state,
        DiagnosticEvidenceState::MissingObservation
    );
    assert!(unrecognized.npu.engines.is_empty());

    std::fs::remove_dir_all(&root).expect("cleanup fixture");
    std::fs::remove_dir_all(&root_standard).expect("cleanup fixture");
    std::fs::remove_dir_all(&root_empty).expect("cleanup fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn collect_absent_fd_is_stale_while_observed_empty_fd_is_healthy_empty() {
    let root = fixture_root("empty-vs-stale");
    write_proc_identity(&root, 42, 777);
    let proc_dir = root.join("42");
    let mut collector = ProcessAcceleratorAttributionCollector::default();
    let limits = AcceleratorAttributionLimits::default();

    // No fd directory: vanished/stale process, not an observed empty.
    let stale = collector
        .collect_pinned(&root, identity(42, 777), 1_000, &limits)
        .expect("identity matches");
    assert_eq!(stale.state, DiagnosticEvidenceState::MissingObservation);
    assert_eq!(stale.gpu_engines.state.status, DeviceStatus::Stale);
    assert!(stale.gpu_engines.engines.is_empty());

    // Live process with an observed empty fd directory: healthy empty GPU,
    // typed-unavailable NPU/memory, never fabricated zeros.
    std::fs::create_dir_all(proc_dir.join("fd")).expect("create fd dir");
    let healthy_empty = collector
        .collect_pinned(&root, identity(42, 777), 2_000, &limits)
        .expect("identity matches");
    assert_eq!(healthy_empty.gpu_engines.state, DeviceState::healthy(2_000));
    assert!(healthy_empty.gpu_engines.engines.is_empty());
    assert_eq!(healthy_empty.state, DiagnosticEvidenceState::Observed);
    assert_eq!(
        healthy_empty.npu.state,
        DiagnosticEvidenceState::Unsupported
    );
    assert_eq!(
        healthy_empty.memory.state,
        DiagnosticEvidenceState::MissingObservation
    );
    for fact in healthy_empty.memory.facts() {
        assert!(fact.current_bytes().is_none());
    }
    assert!(
        healthy_empty
            .memory
            .dedicated_shared_total_bytes()
            .current_value()
            .is_none()
    );

    std::fs::remove_dir_all(&root).expect("cleanup fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn collect_bounds_lines_bytes_descriptors_and_processes() {
    // Line bound.
    let root_lines = fixture_root("bound-lines");
    write_proc_identity(&root_lines, 42, 777);
    let proc_lines = root_lines.join("42");
    link_fd(&proc_lines, 3, "/dev/dri/renderD128");
    write_fdinfo(
        &proc_lines,
        3,
        "drm-engine-a:\t1 ns\ndrm-engine-b:\t2 ns\ndrm-engine-c:\t3 ns\ndrm-engine-d:\t4 ns\n",
    );
    let mut collector = ProcessAcceleratorAttributionCollector::default();
    let limits = AcceleratorAttributionLimits {
        max_fdinfo_lines: 2,
        ..Default::default()
    };
    let bounded_lines = collector
        .collect_pinned(&root_lines, identity(42, 777), 1_000, &limits)
        .expect("identity matches");
    assert_eq!(bounded_lines.truncation.fdinfo_lines_truncated, 2);
    let names: Vec<&str> = bounded_lines
        .gpu_engines
        .engines
        .iter()
        .map(|engine| engine.name.as_str())
        .collect();
    assert_eq!(names, vec!["a", "b"]);

    // Byte bound.
    let root_bytes = fixture_root("bound-bytes");
    write_proc_identity(&root_bytes, 42, 777);
    let proc_bytes = root_bytes.join("42");
    link_fd(&proc_bytes, 3, "/dev/dri/renderD128");
    write_fdinfo(
        &proc_bytes,
        3,
        "drm-engine-render:\t100 ns\ndrm-engine-video:\t200 ns\n",
    );
    let mut collector_bytes = ProcessAcceleratorAttributionCollector::default();
    let byte_limits = AcceleratorAttributionLimits {
        max_fdinfo_bytes: 16,
        ..Default::default()
    };
    let bounded_bytes = collector_bytes
        .collect_pinned(&root_bytes, identity(42, 777), 1_000, &byte_limits)
        .expect("identity matches");
    assert!(bounded_bytes.truncation.fdinfo_bytes_truncated);
    assert!(bounded_bytes.gpu_engines.engines.is_empty());

    // Descriptor bound.
    let root_fds = fixture_root("bound-fds");
    write_proc_identity(&root_fds, 42, 777);
    let proc_fds = root_fds.join("42");
    link_fd(&proc_fds, 3, "/dev/dri/renderD128");
    write_fdinfo(&proc_fds, 3, "drm-engine-render:\t100 ns\n");
    link_fd(&proc_fds, 4, "/dev/dri/renderD129");
    write_fdinfo(&proc_fds, 4, "drm-engine-video:\t200 ns\n");
    let mut collector_fds = ProcessAcceleratorAttributionCollector::default();
    let fd_limits = AcceleratorAttributionLimits {
        max_descriptors_per_process: 1,
        ..Default::default()
    };
    let bounded_fds = collector_fds
        .collect_pinned(&root_fds, identity(42, 777), 1_000, &fd_limits)
        .expect("identity matches");
    assert_eq!(bounded_fds.truncation.descriptors_truncated, 1);
    let names: Vec<&str> = bounded_fds
        .gpu_engines
        .engines
        .iter()
        .map(|engine| engine.name.as_str())
        .collect();
    assert_eq!(names, vec!["render"]);

    // Process bound over a fixture proc root.
    let root_procs = fixture_root("bound-procs");
    write_proc_identity(&root_procs, 42, 1);
    write_proc_identity(&root_procs, 43, 2);
    std::fs::create_dir_all(root_procs.join("42/fd")).expect("fd 42");
    std::fs::create_dir_all(root_procs.join("43/fd")).expect("fd 43");
    let mut collector_procs = ProcessAcceleratorAttributionCollector::default();
    let process_limits = AcceleratorAttributionLimits {
        max_processes: 1,
        ..Default::default()
    };
    let collection = collect_accelerator_attribution_from_proc_root(
        &mut collector_procs,
        &root_procs,
        1_000,
        &process_limits,
    );
    assert_eq!(collection.state, DiagnosticEvidenceState::Observed);
    assert_eq!(collection.processes.len(), 1);
    assert_eq!(collection.processes[0].identity.pid, 42);
    assert_eq!(collection.truncated_processes, 1);

    std::fs::remove_dir_all(&root_lines).expect("cleanup lines");
    std::fs::remove_dir_all(&root_bytes).expect("cleanup bytes");
    std::fs::remove_dir_all(&root_fds).expect("cleanup fds");
    std::fs::remove_dir_all(&root_procs).expect("cleanup procs");
}

#[cfg(target_os = "linux")]
#[test]
fn collect_identity_mismatch_is_rejected() {
    let root = fixture_root("identity");
    write_proc_identity(&root, 42, 999);
    let mut collector = ProcessAcceleratorAttributionCollector::default();
    let limits = AcceleratorAttributionLimits::default();
    let mismatch = collector.collect_pinned(&root, identity(42, 111), 1_000, &limits);
    assert_eq!(mismatch, Err(ProviderFailure::IdentityChanged));

    // Matching identity succeeds through the same pinned seam.
    write_proc_identity(&root, 42, 111);
    std::fs::create_dir_all(root.join("42/fd")).expect("create fd dir");
    let snapshot = collector
        .collect_from_root(&root, 42, 1_000)
        .expect("pinned collection succeeds");
    assert_eq!(snapshot.identity, identity(42, 111));
    assert_eq!(snapshot.value.identity, identity(42, 111));

    std::fs::remove_dir_all(&root).expect("cleanup fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn collect_aggregates_sorted_engines_and_maps_io_error() {
    let root = fixture_root("aggregate");
    write_proc_identity(&root, 42, 777);
    let proc_dir = root.join("42");
    link_fd(&proc_dir, 3, "/dev/dri/renderD128");
    write_fdinfo(
        &proc_dir,
        3,
        "drm-engine-video:\t100 ns\ndrm-engine-render:\t200 ns\n",
    );
    link_fd(&proc_dir, 4, "/dev/dri/renderD129");
    write_fdinfo(&proc_dir, 4, "drm-engine-render:\t50 ns\n");
    let mut collector = ProcessAcceleratorAttributionCollector::default();
    let process = collector
        .collect_pinned(
            &root,
            identity(42, 777),
            1_000,
            &AcceleratorAttributionLimits::default(),
        )
        .expect("identity matches");
    let names: Vec<&str> = process
        .gpu_engines
        .engines
        .iter()
        .map(|engine| engine.name.as_str())
        .collect();
    assert_eq!(names, vec!["render", "video"]);
    let render = &process.gpu_engines.engines[0];
    assert_eq!(render.engine_time_ns.current_value(), Some(&250_u64));
    assert!(render.engine_cycles.current_value().is_none());

    // A read failure on an accelerator fdinfo is a typed IO error, not an
    // observed empty.
    let root_io = fixture_root("io-error");
    write_proc_identity(&root_io, 42, 777);
    let proc_io = root_io.join("42");
    link_fd(&proc_io, 3, "/dev/dri/renderD128");
    std::fs::create_dir_all(proc_io.join("fdinfo/3")).expect("dir as fdinfo");
    let mut collector_io = ProcessAcceleratorAttributionCollector::default();
    let io_process = collector_io
        .collect_pinned(
            &root_io,
            identity(42, 777),
            1_000,
            &AcceleratorAttributionLimits::default(),
        )
        .expect("identity matches");
    assert_eq!(io_process.gpu_engines.state.status, DeviceStatus::Stale);
    assert_eq!(
        io_process.memory.state,
        DiagnosticEvidenceState::ExternalBlocked
    );
    assert!(
        io_process
            .memory
            .fact(AcceleratorMemoryCategory::Dedicated)
            .current_bytes()
            .is_none()
    );

    std::fs::remove_dir_all(&root).expect("cleanup fixture");
    std::fs::remove_dir_all(&root_io).expect("cleanup io fixture");
}
