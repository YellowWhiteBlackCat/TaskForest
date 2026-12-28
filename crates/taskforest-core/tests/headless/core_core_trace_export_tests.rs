//! Pure behavior for Chrome Trace / Perfetto export.

use crate::core::DiagnosticSourceIdentity;
use crate::core::ScalarObservation;
use crate::core::metrics::{
    DiskMetrics, DiskScalarObservations, GpuMetrics, GpuScalarObservations,
    MemoryOptionalObservations, MemoryScalarObservations, NetworkAdapterType, NetworkMetrics,
    NetworkScalarObservations, NetworkWirelessObservations, SystemSnapshot,
};
use crate::core::process::{ProcessItem, ProcessScalarObservations};
use crate::core::trace_export::{
    CPU_TRACE_TID, ChromeTraceDocument, DISK_TRACE_TID, GPU_TRACE_TID, MAX_TRACE_SAMPLES,
    MEMORY_TRACE_TID, NETWORK_TRACE_TID, PROCESS_TRACE_PID_OFFSET, SYSTEM_TRACE_PID,
    TRACE_EXPORT_SCHEMA_ID, TRACE_EXPORT_SCHEMA_VERSION, TraceSampleRef, build_chrome_trace,
};
use serde_json::Value;

fn snapshot(timestamp_ms: u64, cpu: Option<f32>, memory: Option<u64>) -> SystemSnapshot {
    let mut snapshot = SystemSnapshot {
        timestamp_ms,
        ..SystemSnapshot::default()
    };
    if let Some(cpu) = cpu {
        snapshot.cpu.set_global_usage(cpu, timestamp_ms);
    }
    if let Some(memory) = memory {
        snapshot
            .memory
            .set_used_and_total(memory, 16_000, timestamp_ms);
    }
    snapshot
}

fn process(pid: u32, name: &str, cpu: f32, memory: u64) -> ProcessItem {
    let mut item = ProcessItem::new(pid, name);
    item.apply_scalar_observations(ProcessScalarObservations {
        start_token: ScalarObservation::available(100, 1),
        cpu_percentage: ScalarObservation::available(cpu, 1),
        memory_bytes: ScalarObservation::available(memory, 1),
        threads: ScalarObservation::available(4, 1),
        ..ProcessScalarObservations::default()
    });
    item
}

fn rich_snapshot(timestamp_ms: u64, scale: f32) -> SystemSnapshot {
    let mut snapshot = snapshot(timestamp_ms, None, None);
    let used = (1_024.0 * scale) as u64;
    snapshot.memory.apply_observations(
        MemoryScalarObservations {
            total_bytes: ScalarObservation::available(16_000, timestamp_ms),
            used_bytes: ScalarObservation::available(used, timestamp_ms),
            available_bytes: ScalarObservation::available(16_000 - used, timestamp_ms),
            swap_total_bytes: ScalarObservation::available(512, timestamp_ms),
            swap_used_bytes: ScalarObservation::available(64, timestamp_ms),
            ..MemoryScalarObservations::default()
        },
        MemoryOptionalObservations::default(),
    );
    snapshot.cpu.set_global_usage(10.0 * scale, timestamp_ms);
    let mut disk = DiskMetrics::new("nvme0n1");
    disk.apply_scalar_observations(DiskScalarObservations {
        read_bytes_per_sec: ScalarObservation::available((100.0 * scale) as u64, 1),
        write_bytes_per_sec: ScalarObservation::available((50.0 * scale) as u64, 1),
        active_time_pct: ScalarObservation::available(5.0 * scale, 1),
        ..DiskScalarObservations::default()
    });
    snapshot.disks.push(disk);
    let mut network = NetworkMetrics::new("eth0");
    network.apply_observations(
        NetworkAdapterType::Ethernet,
        NetworkScalarObservations {
            rx_bytes_per_sec: ScalarObservation::available((10.0 * scale) as u64, 1),
            tx_bytes_per_sec: ScalarObservation::available((20.0 * scale) as u64, 1),
            ..NetworkScalarObservations::default()
        },
        NetworkWirelessObservations::default(),
    );
    snapshot.networks.push(network);
    let mut gpu = GpuMetrics::new("gpu0", "brand");
    gpu.apply_scalar_observations(GpuScalarObservations {
        utilization_pct: ScalarObservation::available(30.0 * scale, 1),
        memory_used_bytes: ScalarObservation::available((200.0 * scale) as u64, 1),
        power_w: ScalarObservation::available(12.5 * scale, 1),
        ..GpuScalarObservations::default()
    });
    snapshot.gpu.push(gpu);
    snapshot
}

fn source() -> DiagnosticSourceIdentity {
    DiagnosticSourceIdentity::new("host-a", "taskforest-cli")
}

fn event<'a>(
    document: &'a ChromeTraceDocument,
    name: &str,
    ts: u64,
) -> &'a crate::core::trace_export::ChromeTraceEvent {
    document
        .trace_events
        .iter()
        .find(|event| event.name == name && event.ts == ts)
        .unwrap_or_else(|| panic!("missing event {name} at ts {ts}"))
}

fn value_of(event: &crate::core::trace_export::ChromeTraceEvent) -> f64 {
    event
        .args
        .as_ref()
        .and_then(|args| args.get("value"))
        .and_then(Value::as_f64)
        .expect("counter value")
}

#[test]
fn chrome_trace_golden_covers_system_process_metadata_and_json_schema() {
    let base = rich_snapshot(1_000, 1.0);
    let next = rich_snapshot(2_000, 2.0);
    let base_processes = [process(42, "demo", 2.5, 100)];
    let next_processes = [process(42, "demo", 3.5, 120)];
    let samples = [
        TraceSampleRef::new(1_000, &base, &base_processes),
        TraceSampleRef::new(2_000, &next, &next_processes),
    ];
    let document = build_chrome_trace(&source(), &samples);

    assert_eq!(document.display_time_unit, "ms");
    assert_eq!(document.other_data["schema"], TRACE_EXPORT_SCHEMA_ID);
    assert_eq!(
        document.other_data["schema_version"],
        TRACE_EXPORT_SCHEMA_VERSION.to_string()
    );
    assert_eq!(document.other_data["host"], "host-a");
    assert_eq!(document.other_data["collector"], "taskforest-cli");
    assert_eq!(document.other_data["sample_count"], "2");
    assert_eq!(document.other_data["origin_timestamp_ms"], "1000");
    assert_eq!(document.other_data["clock_regressions"], "0");
    assert_eq!(document.other_data["truncated"], "false");

    // Metadata events: source identity, five system lanes, process lane.
    let metadata: Vec<_> = document
        .trace_events
        .iter()
        .filter(|event| event.ph == "M")
        .collect();
    assert!(metadata.iter().any(|event| {
        event.name == "process_name"
            && event.pid == SYSTEM_TRACE_PID
            && event.args.as_ref().and_then(|args| args.get("name")) == Some(&Value::from("host-a"))
    }));
    assert!(metadata.iter().any(|event| {
        event.name == "process_labels"
            && event.args.as_ref().and_then(|args| args.get("labels"))
                == Some(&Value::from(
                    "schema=taskforest.trace.v1;collector=taskforest-cli",
                ))
    }));
    for tid in [
        CPU_TRACE_TID,
        MEMORY_TRACE_TID,
        DISK_TRACE_TID,
        NETWORK_TRACE_TID,
        GPU_TRACE_TID,
    ] {
        assert!(
            metadata
                .iter()
                .any(|event| event.name == "thread_name" && event.tid == tid)
        );
    }
    let lane = PROCESS_TRACE_PID_OFFSET + 42;
    assert!(metadata.iter().any(|event| {
        event.name == "process_name"
            && event.pid == lane
            && event.args.as_ref().and_then(|args| args.get("name"))
                == Some(&Value::from("demo (pid 42)"))
    }));

    // 1st sample at origin ts=0; 2nd sample 1000 ms later = 1_000_000 us.
    let cpu0 = event(&document, "cpu.usage_pct", 0);
    assert_eq!(
        (cpu0.cat, cpu0.ph, cpu0.pid, cpu0.tid),
        ("cpu", "C", SYSTEM_TRACE_PID, CPU_TRACE_TID)
    );
    assert_eq!(value_of(cpu0), 10.0);
    let cpu1 = event(&document, "cpu.usage_pct", 1_000_000);
    assert_eq!(value_of(cpu1), 20.0);
    assert_eq!(value_of(event(&document, "memory.used_bytes", 0)), 1024.0);
    assert_eq!(
        value_of(event(&document, "memory.swap_used_bytes", 0)),
        64.0
    );
    assert_eq!(
        value_of(event(&document, "disk.nvme0n1.active_pct", 0)),
        5.0
    );
    assert_eq!(
        value_of(event(&document, "disk.nvme0n1.read_bytes_per_sec", 0)),
        100.0
    );
    assert_eq!(
        value_of(event(
            &document,
            "disk.nvme0n1.write_bytes_per_sec",
            1_000_000
        )),
        100.0
    );
    assert_eq!(
        value_of(event(&document, "net.eth0.rx_bytes_per_sec", 0)),
        10.0
    );
    assert_eq!(
        value_of(event(&document, "net.eth0.tx_bytes_per_sec", 1_000_000)),
        40.0
    );
    assert_eq!(
        value_of(event(&document, "gpu.gpu0.utilization_pct", 0)),
        30.0
    );
    assert_eq!(
        value_of(event(&document, "gpu.gpu0.memory_used_bytes", 0)),
        200.0
    );
    let process_cpu = event(&document, "process.cpu_pct", 0);
    assert_eq!((process_cpu.pid, process_cpu.tid), (lane, 0));
    assert_eq!(value_of(process_cpu), 2.5);
    assert_eq!(
        value_of(event(&document, "process.memory_bytes", 1_000_000)),
        120.0
    );
    assert_eq!(value_of(event(&document, "process.threads", 0)), 4.0);

    // JSON stays externally parseable with the Chrome Trace field names.
    let encoded = document.encode_json().expect("trace encodes");
    let json: Value = serde_json::from_str(&encoded).expect("trace json parses");
    assert_eq!(json["displayTimeUnit"], "ms");
    assert_eq!(json["otherData"]["schema"], "taskforest.trace.v1");
    let events = json["traceEvents"].as_array().expect("events array");
    assert!(events.iter().all(|event| {
        event.get("name").is_some()
            && event.get("ph").is_some()
            && event.get("ts").is_some()
            && event.get("pid").is_some()
            && event.get("tid").is_some()
    }));
    let counter = events
        .iter()
        .find(|event| event["name"] == "cpu.usage_pct" && event["ts"] == 0)
        .expect("counter row");
    assert_eq!(counter["ph"], "C");
    assert_eq!(counter["args"]["value"], 10.0);
}

#[test]
fn missing_observation_emits_explicit_gap_and_never_zero() {
    let base = snapshot(1_000, Some(10.0), Some(1_024));
    let next = snapshot(2_000, Some(20.0), None);
    let samples = [
        TraceSampleRef::new(1_000, &base, &[]),
        TraceSampleRef::new(2_000, &next, &[]),
    ];
    let document = build_chrome_trace(&source(), &samples);

    let gap = event(&document, "gap.memory.used_bytes", 0);
    assert_eq!((gap.cat, gap.ph), ("missing", "X"));
    assert_eq!((gap.pid, gap.tid), (SYSTEM_TRACE_PID, MEMORY_TRACE_TID));
    assert_eq!(gap.dur, Some(1_000_000));
    assert_eq!(
        gap.args.as_ref().and_then(|a| a.get("state")),
        Some(&Value::from("unobserved"))
    );

    // The second sample's missing memory must not fabricate a zero counter.
    assert!(
        !document
            .trace_events
            .iter()
            .any(|event| event.name == "memory.used_bytes" && event.ts == 1_000_000)
    );

    // A metric first observed on the second sample also reports its leading gap.
    let only_late = snapshot(1_000, None, Some(1_024));
    let with_cpu = snapshot(2_000, Some(20.0), Some(1_024));
    let samples = [
        TraceSampleRef::new(1_000, &only_late, &[]),
        TraceSampleRef::new(2_000, &with_cpu, &[]),
    ];
    let document = build_chrome_trace(&source(), &samples);
    let leading = event(&document, "gap.cpu.usage_pct", 0);
    assert_eq!(leading.dur, Some(1_000_000));
}

#[test]
fn clock_regression_is_clamped_to_a_monotonic_timeline() {
    let first = snapshot(1_000, Some(10.0), None);
    let regressed = snapshot(900, Some(15.0), None);
    let later = snapshot(1_500, Some(20.0), None);
    let samples = [
        TraceSampleRef::new(1_000, &first, &[]),
        TraceSampleRef::new(900, &regressed, &[]),
        TraceSampleRef::new(1_500, &later, &[]),
    ];
    let document = build_chrome_trace(&source(), &samples);
    assert_eq!(document.other_data["clock_regressions"], "1");
    let timestamps: Vec<u64> = document
        .trace_events
        .iter()
        .filter(|event| event.name == "cpu.usage_pct")
        .map(|event| event.ts)
        .collect();
    assert_eq!(timestamps, vec![0, 0, 500_000]);
    assert!(timestamps.windows(2).all(|pair| pair[0] <= pair[1]));
}

#[test]
fn sample_bound_truncates_document_and_reports_it() {
    let snapshot = snapshot(0, None, None);
    let mut timestamps = Vec::with_capacity(MAX_TRACE_SAMPLES + 1);
    for index in 0..=MAX_TRACE_SAMPLES {
        timestamps.push(index as u64);
    }
    let samples: Vec<_> = timestamps
        .iter()
        .map(|timestamp| TraceSampleRef::new(*timestamp, &snapshot, &[]))
        .collect();
    let document = build_chrome_trace(&source(), &samples);
    assert_eq!(
        document.other_data["sample_count"],
        MAX_TRACE_SAMPLES.to_string()
    );
    assert_eq!(document.other_data["truncated"], "true");
    assert_eq!(document.trace_events.len(), 7);
}
