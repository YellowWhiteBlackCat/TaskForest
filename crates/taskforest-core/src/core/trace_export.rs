//! Chrome Trace Event / Perfetto JSON export over recorded system samples.
//!
//! Pure and bounded: callers supply sample timestamps, snapshots, and process
//! sets; this module never reads a clock and performs no I/O. Each observed
//! metric becomes a Chrome Trace counter event (`ph: "C"`) or an explicit gap
//! interval (`ph: "X"`, category `missing`) when a previously observed metric
//! has no observation; a missing value is never exported as zero. Metadata
//! events (`ph: "M"`) carry the schema version and source identity, and
//! timestamps are monotonic microseconds relative to the first sample.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Value, json};

use crate::core::metrics::SystemSnapshot;
use crate::core::process::ProcessItem;

/// Stable identifier of the exported trace document schema.
pub const TRACE_EXPORT_SCHEMA_ID: &str = "taskforest.trace.v1";
/// Numeric schema revision mirrored into the document header.
pub const TRACE_EXPORT_SCHEMA_VERSION: u32 = 1;
/// Maximum samples folded into one document.
pub const MAX_TRACE_SAMPLES: usize = 4096;
/// Maximum CPU cores exported per sample.
pub const MAX_TRACE_CORES: usize = 256;
/// Maximum disks exported per sample.
pub const MAX_TRACE_DISKS: usize = 32;
/// Maximum network interfaces exported per sample.
pub const MAX_TRACE_NETWORKS: usize = 32;
/// Maximum GPUs exported per sample.
pub const MAX_TRACE_GPUS: usize = 16;
/// Maximum processes exported per sample.
pub const MAX_TRACE_PROCESSES: usize = 256;
/// Hard event-count ceiling; overflow sets `otherData.truncated=true`.
pub const MAX_TRACE_EVENTS: usize = 50_000;

/// Reserved Chrome Trace process id for system-wide metrics.
pub const SYSTEM_TRACE_PID: u32 = 1;
/// Thread lane for CPU metrics.
pub const CPU_TRACE_TID: u32 = 1;
/// Thread lane for memory metrics.
pub const MEMORY_TRACE_TID: u32 = 2;
/// Thread lane for disk metrics.
pub const DISK_TRACE_TID: u32 = 3;
/// Thread lane for network metrics.
pub const NETWORK_TRACE_TID: u32 = 4;
/// Thread lane for GPU metrics.
pub const GPU_TRACE_TID: u32 = 5;
/// Offset applied to an OS pid to form a process lane; avoids the system pid.
pub const PROCESS_TRACE_PID_OFFSET: u32 = 2;

/// Stable identity of the host and collector that produced a trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceSourceIdentity {
    pub host: String,
    pub collector: String,
}

impl TraceSourceIdentity {
    #[must_use]
    pub fn new(host: impl Into<String>, collector: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            collector: collector.into(),
        }
    }
}

/// One recorded observation fed into [`build_chrome_trace`].
#[derive(Clone, Copy, Debug)]
pub struct TraceSampleRef<'a> {
    pub timestamp_ms: u64,
    pub snapshot: &'a SystemSnapshot,
    pub processes: &'a [ProcessItem],
}

impl<'a> TraceSampleRef<'a> {
    #[must_use]
    pub const fn new(
        timestamp_ms: u64,
        snapshot: &'a SystemSnapshot,
        processes: &'a [ProcessItem],
    ) -> Self {
        Self {
            timestamp_ms,
            snapshot,
            processes,
        }
    }
}

/// One Chrome Trace Event Format record.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ChromeTraceEvent {
    pub name: String,
    pub cat: &'static str,
    pub ph: &'static str,
    /// Microseconds since the trace origin (the first sample timestamp).
    pub ts: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dur: Option<u64>,
    pub pid: u32,
    pub tid: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<Value>,
}

/// Chrome Trace Event document with TaskForest schema/source metadata.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ChromeTraceDocument {
    #[serde(rename = "traceEvents")]
    pub trace_events: Vec<ChromeTraceEvent>,
    #[serde(rename = "displayTimeUnit")]
    pub display_time_unit: &'static str,
    #[serde(rename = "otherData")]
    pub other_data: BTreeMap<String, String>,
}

impl ChromeTraceDocument {
    /// Pretty-print the document as JSON suitable for chrome://tracing and
    /// Perfetto. Serialization fails only if a future field breaks the
    /// serde contract; callers report that error instead of panicking.
    pub fn encode_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SlotKey {
    pid: u32,
    tid: u32,
    category: &'static str,
    name: String,
}

#[derive(Default)]
struct TraceAccumulator {
    body: Vec<ChromeTraceEvent>,
    seen_processes: BTreeMap<u32, String>,
    truncated: bool,
}

impl TraceAccumulator {
    fn push(&mut self, event: ChromeTraceEvent) {
        if self.body.len() < MAX_TRACE_EVENTS {
            self.body.push(event);
        } else {
            self.truncated = true;
        }
    }

    fn counter(&mut self, key: &SlotKey, ts_us: u64, value: f64) {
        self.push(ChromeTraceEvent {
            name: key.name.clone(),
            cat: key.category,
            ph: "C",
            ts: ts_us,
            dur: None,
            pid: key.pid,
            tid: key.tid,
            args: Some(json!({ "value": value })),
        });
    }

    fn gap(&mut self, key: &SlotKey, start_us: u64, dur_us: u64) {
        self.push(ChromeTraceEvent {
            name: format!("gap.{}", key.name),
            cat: "missing",
            ph: "X",
            ts: start_us,
            dur: Some(dur_us),
            pid: key.pid,
            tid: key.tid,
            args: Some(json!({ "state": "unobserved" })),
        });
    }
}

fn metadata_event(name: &str, args: Value) -> ChromeTraceEvent {
    ChromeTraceEvent {
        name: name.to_owned(),
        cat: "metadata",
        ph: "M",
        ts: 0,
        dur: None,
        pid: SYSTEM_TRACE_PID,
        tid: 0,
        args: Some(args),
    }
}

fn thread_name_event(tid: u32, name: &str) -> ChromeTraceEvent {
    ChromeTraceEvent {
        name: "thread_name".to_owned(),
        cat: "metadata",
        ph: "M",
        ts: 0,
        dur: None,
        pid: SYSTEM_TRACE_PID,
        tid,
        args: Some(json!({ "name": name })),
    }
}

fn insert_slot(
    slots: &mut BTreeMap<SlotKey, f64>,
    pid: u32,
    tid: u32,
    category: &'static str,
    name: String,
    value: Option<f64>,
) {
    if let Some(value) = value.filter(|value| value.is_finite()) {
        slots.insert(
            SlotKey {
                pid,
                tid,
                category,
                name,
            },
            value,
        );
    }
}

fn disk_label(disk: &crate::core::metrics::DiskMetrics) -> &str {
    if disk.name.is_empty() {
        disk.device_id.as_str()
    } else {
        disk.name.as_str()
    }
}

fn gpu_label(gpu: &crate::core::metrics::GpuMetrics) -> &str {
    if gpu.device_id.is_empty() {
        gpu.brand.as_str()
    } else {
        gpu.device_id.as_str()
    }
}

fn collect_system_slots(snapshot: &SystemSnapshot, slots: &mut BTreeMap<SlotKey, f64>) {
    insert_slot(
        slots,
        SYSTEM_TRACE_PID,
        CPU_TRACE_TID,
        "cpu",
        "cpu.usage_pct".to_owned(),
        snapshot.cpu.current_global_usage_pct().map(f64::from),
    );
    let cores = snapshot.cpu.current_core_usage_len().min(MAX_TRACE_CORES);
    for index in 0..cores {
        insert_slot(
            slots,
            SYSTEM_TRACE_PID,
            CPU_TRACE_TID,
            "cpu",
            format!("cpu.core.{index}.usage_pct"),
            snapshot.cpu.current_core_usage_pct(index).map(f64::from),
        );
    }
    insert_slot(
        slots,
        SYSTEM_TRACE_PID,
        CPU_TRACE_TID,
        "cpu",
        "cpu.frequency_mhz".to_owned(),
        snapshot.cpu.current_frequency_mhz().map(|v| v as f64),
    );
    insert_slot(
        slots,
        SYSTEM_TRACE_PID,
        MEMORY_TRACE_TID,
        "memory",
        "memory.used_bytes".to_owned(),
        snapshot.memory.current_used_bytes().map(|v| v as f64),
    );
    insert_slot(
        slots,
        SYSTEM_TRACE_PID,
        MEMORY_TRACE_TID,
        "memory",
        "memory.swap_used_bytes".to_owned(),
        snapshot.memory.current_swap_used_bytes().map(|v| v as f64),
    );
    for disk in snapshot.disks.iter().take(MAX_TRACE_DISKS) {
        let label = disk_label(disk);
        insert_slot(
            slots,
            SYSTEM_TRACE_PID,
            DISK_TRACE_TID,
            "disk",
            format!("disk.{label}.active_pct"),
            disk.current_active_time_pct().map(f64::from),
        );
        insert_slot(
            slots,
            SYSTEM_TRACE_PID,
            DISK_TRACE_TID,
            "disk",
            format!("disk.{label}.read_bytes_per_sec"),
            disk.current_read_bytes_per_sec().map(|v| v as f64),
        );
        insert_slot(
            slots,
            SYSTEM_TRACE_PID,
            DISK_TRACE_TID,
            "disk",
            format!("disk.{label}.write_bytes_per_sec"),
            disk.current_write_bytes_per_sec().map(|v| v as f64),
        );
    }
    for network in snapshot.networks.iter().take(MAX_TRACE_NETWORKS) {
        let label = &network.interface_name;
        insert_slot(
            slots,
            SYSTEM_TRACE_PID,
            NETWORK_TRACE_TID,
            "net",
            format!("net.{label}.rx_bytes_per_sec"),
            network.current_rx_bytes_per_sec().map(|v| v as f64),
        );
        insert_slot(
            slots,
            SYSTEM_TRACE_PID,
            NETWORK_TRACE_TID,
            "net",
            format!("net.{label}.tx_bytes_per_sec"),
            network.current_tx_bytes_per_sec().map(|v| v as f64),
        );
    }
    for gpu in snapshot.gpu.iter().take(MAX_TRACE_GPUS) {
        let label = gpu_label(gpu);
        insert_slot(
            slots,
            SYSTEM_TRACE_PID,
            GPU_TRACE_TID,
            "gpu",
            format!("gpu.{label}.utilization_pct"),
            gpu.current_utilization_pct().map(f64::from),
        );
        insert_slot(
            slots,
            SYSTEM_TRACE_PID,
            GPU_TRACE_TID,
            "gpu",
            format!("gpu.{label}.memory_used_bytes"),
            gpu.current_memory_used_bytes().map(|v| v as f64),
        );
        insert_slot(
            slots,
            SYSTEM_TRACE_PID,
            GPU_TRACE_TID,
            "gpu",
            format!("gpu.{label}.power_w"),
            gpu.current_power_w().map(f64::from),
        );
    }
}

fn collect_sample_slots(
    snapshot: &SystemSnapshot,
    processes: &[ProcessItem],
    seen_processes: &mut BTreeMap<u32, String>,
) -> BTreeMap<SlotKey, f64> {
    let mut slots = BTreeMap::new();
    collect_system_slots(snapshot, &mut slots);
    for process in processes.iter().take(MAX_TRACE_PROCESSES) {
        let cpu = process.current_cpu_percentage().map(f64::from);
        let memory = process.current_memory_bytes().map(|v| v as f64);
        let threads = process.current_threads().map(f64::from);
        if cpu.is_none() && memory.is_none() && threads.is_none() {
            continue;
        }
        let lane = PROCESS_TRACE_PID_OFFSET.saturating_add(process.pid);
        seen_processes
            .entry(lane)
            .or_insert_with(|| format!("{} (pid {})", process.name, process.pid));
        insert_slot(
            &mut slots,
            lane,
            0,
            "process",
            "process.cpu_pct".to_owned(),
            cpu,
        );
        insert_slot(
            &mut slots,
            lane,
            0,
            "process",
            "process.memory_bytes".to_owned(),
            memory,
        );
        insert_slot(
            &mut slots,
            lane,
            0,
            "process",
            "process.threads".to_owned(),
            threads,
        );
    }
    slots
}

fn normalized_timestamps(samples: &[TraceSampleRef<'_>]) -> (u64, Vec<u64>, u64) {
    let mut origin = 0u64;
    let mut last = 0u64;
    let mut regressions = 0u64;
    let mut timestamps = Vec::with_capacity(samples.len());
    for (index, sample) in samples.iter().enumerate() {
        if index == 0 {
            origin = sample.timestamp_ms;
            last = sample.timestamp_ms;
        } else if sample.timestamp_ms < last {
            regressions = regressions.saturating_add(1);
        } else {
            last = sample.timestamp_ms;
        }
        timestamps.push(last);
    }
    (origin, timestamps, regressions)
}

fn emit_gap_intervals(
    accumulator: &mut TraceAccumulator,
    sample_maps: &[BTreeMap<SlotKey, f64>],
    timestamps_ms: &[u64],
    origin_ms: u64,
) {
    let universe: BTreeSet<SlotKey> = sample_maps
        .iter()
        .flat_map(|map| map.keys().filter(|key| key.category != "process").cloned())
        .collect();
    let Some(last_ms) = timestamps_ms.last().copied() else {
        return;
    };
    for key in &universe {
        let mut missing_start: Option<u64> = None;
        for (index, map) in sample_maps.iter().enumerate() {
            let current_ms = timestamps_ms[index];
            if map.contains_key(key) {
                if let Some(start_ms) = missing_start.take() {
                    emit_gap(accumulator, key, origin_ms, start_ms, current_ms);
                }
            } else if missing_start.is_none() {
                let start_ms = if index == 0 {
                    current_ms
                } else {
                    timestamps_ms[index - 1]
                };
                missing_start = Some(start_ms);
            }
        }
        if let Some(start_ms) = missing_start {
            emit_gap(accumulator, key, origin_ms, start_ms, last_ms);
        }
    }
}

fn emit_gap(
    accumulator: &mut TraceAccumulator,
    key: &SlotKey,
    origin_ms: u64,
    start_ms: u64,
    end_ms: u64,
) {
    if end_ms <= start_ms {
        return;
    }
    let start_us = start_ms.saturating_sub(origin_ms).saturating_mul(1000);
    let dur_us = end_ms.saturating_sub(start_ms).saturating_mul(1000);
    accumulator.gap(key, start_us, dur_us);
}

/// Build a bounded Chrome Trace document from recorded samples.
#[must_use]
pub fn build_chrome_trace(
    source: &TraceSourceIdentity,
    samples: &[TraceSampleRef<'_>],
) -> ChromeTraceDocument {
    let included = &samples[..samples.len().min(MAX_TRACE_SAMPLES)];
    let (origin_ms, timestamps_ms, clock_regressions) = normalized_timestamps(included);
    let mut accumulator = TraceAccumulator::default();
    let mut sample_maps = Vec::with_capacity(included.len());
    for (index, sample) in included.iter().enumerate() {
        let slots = collect_sample_slots(
            sample.snapshot,
            sample.processes,
            &mut accumulator.seen_processes,
        );
        let ts_us = timestamps_ms[index]
            .saturating_sub(origin_ms)
            .saturating_mul(1000);
        for (key, value) in &slots {
            accumulator.counter(key, ts_us, *value);
        }
        sample_maps.push(slots);
    }
    emit_gap_intervals(&mut accumulator, &sample_maps, &timestamps_ms, origin_ms);

    let mut events = vec![
        metadata_event("process_name", json!({ "name": source.host })),
        metadata_event(
            "process_labels",
            json!({
                "labels": format!(
                    "schema={};collector={}",
                    TRACE_EXPORT_SCHEMA_ID, source.collector
                )
            }),
        ),
        thread_name_event(CPU_TRACE_TID, "CPU"),
        thread_name_event(MEMORY_TRACE_TID, "Memory"),
        thread_name_event(DISK_TRACE_TID, "Disk"),
        thread_name_event(NETWORK_TRACE_TID, "Network"),
        thread_name_event(GPU_TRACE_TID, "GPU"),
    ];
    for (lane, label) in &accumulator.seen_processes {
        events.push(ChromeTraceEvent {
            name: "process_name".to_owned(),
            cat: "metadata",
            ph: "M",
            ts: 0,
            dur: None,
            pid: *lane,
            tid: 0,
            args: Some(json!({ "name": label })),
        });
    }
    let mut body = accumulator.body;
    body.sort_by_key(|event| event.ts);
    events.extend(body);

    let mut other_data = BTreeMap::new();
    other_data.insert("schema".to_owned(), TRACE_EXPORT_SCHEMA_ID.to_owned());
    other_data.insert(
        "schema_version".to_owned(),
        TRACE_EXPORT_SCHEMA_VERSION.to_string(),
    );
    other_data.insert("host".to_owned(), source.host.clone());
    other_data.insert("collector".to_owned(), source.collector.clone());
    other_data.insert("sample_count".to_owned(), included.len().to_string());
    other_data.insert("origin_timestamp_ms".to_owned(), origin_ms.to_string());
    other_data.insert(
        "clock_regressions".to_owned(),
        clock_regressions.to_string(),
    );
    let truncated = accumulator.truncated || samples.len() > included.len();
    other_data.insert("truncated".to_owned(), truncated.to_string());

    ChromeTraceDocument {
        trace_events: events,
        display_time_unit: "ms",
        other_data,
    }
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_trace_export_tests.rs"]
mod tests;
