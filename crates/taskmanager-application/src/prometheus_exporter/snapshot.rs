//! Typed exporter snapshot adapter and deterministic metric-family conversion.

use taskforest_core::core::DiagnosticEvidenceState;
use taskforest_core::core::metrics::{DiskMetrics, NetworkMetrics, SystemSnapshot};

use super::render::{MetricFamily, MetricLabel, MetricSample};
use super::schema::{
    ExporterObservation, MetricSchema, PROMETHEUS_EXPORTER_SCHEMA_ID,
    PROMETHEUS_EXPORTER_SCHEMA_VERSION, SCHEMA_CPU_USAGE_PERCENT, SCHEMA_DISK_AVAILABLE_BYTES,
    SCHEMA_DISK_CAPACITY_BYTES, SCHEMA_DISK_READ_BYTES_PER_SECOND,
    SCHEMA_DISK_WRITE_BYTES_PER_SECOND, SCHEMA_EXPORTER_INFO, SCHEMA_LOAD_AVERAGE,
    SCHEMA_MEMORY_TOTAL_BYTES, SCHEMA_MEMORY_USED_BYTES, SCHEMA_METRIC_UNAVAILABLE,
    SCHEMA_NETWORK_RECEIVE_BYTES_PER_SECOND, SCHEMA_NETWORK_RECEIVE_BYTES_TOTAL,
    SCHEMA_NETWORK_TRANSMIT_BYTES_PER_SECOND, SCHEMA_NETWORK_TRANSMIT_BYTES_TOTAL,
    SCHEMA_PROCESS_COUNT, SCHEMA_SNAPSHOT_TIMESTAMP_SECONDS, SCHEMA_SWAP_TOTAL_BYTES,
    SCHEMA_SWAP_USED_BYTES, SCHEMA_THREAD_COUNT, normalize_unavailable_state,
};

#[derive(Clone, Debug, PartialEq)]
pub struct ExporterDiskSnapshot {
    pub slot: u32,
    pub capacity_bytes: ExporterObservation<u64>,
    pub available_bytes: ExporterObservation<u64>,
    pub read_bytes_per_second: ExporterObservation<u64>,
    pub write_bytes_per_second: ExporterObservation<u64>,
}

impl ExporterDiskSnapshot {
    #[must_use]
    pub fn from_metrics(slot: u32, disk: &DiskMetrics) -> Self {
        Self {
            slot,
            capacity_bytes: observation_u64(disk.current_capacity_bytes()),
            available_bytes: observation_u64(disk.current_available_bytes()),
            read_bytes_per_second: observation_u64(disk.current_read_bytes_per_sec()),
            write_bytes_per_second: observation_u64(disk.current_write_bytes_per_sec()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExporterNetworkSnapshot {
    pub slot: u32,
    pub total_rx_bytes: ExporterObservation<u64>,
    pub total_tx_bytes: ExporterObservation<u64>,
    pub rx_bytes_per_second: ExporterObservation<u64>,
    pub tx_bytes_per_second: ExporterObservation<u64>,
}

impl ExporterNetworkSnapshot {
    #[must_use]
    pub fn from_metrics(slot: u32, network: &NetworkMetrics) -> Self {
        Self {
            slot,
            total_rx_bytes: observation_u64(network.current_total_rx_bytes()),
            total_tx_bytes: observation_u64(network.current_total_tx_bytes()),
            rx_bytes_per_second: observation_u64(network.current_rx_bytes_per_sec()),
            tx_bytes_per_second: observation_u64(network.current_tx_bytes_per_sec()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExporterLoadAverage {
    pub one_minute: ExporterObservation<f32>,
    pub five_minutes: ExporterObservation<f32>,
    pub fifteen_minutes: ExporterObservation<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExporterSnapshot {
    pub timestamp_ms: Option<u64>,
    pub cpu_usage_percent: ExporterObservation<f32>,
    pub memory_used_bytes: ExporterObservation<u64>,
    pub memory_total_bytes: ExporterObservation<u64>,
    pub swap_used_bytes: ExporterObservation<u64>,
    pub swap_total_bytes: ExporterObservation<u64>,
    pub load_average: ExporterLoadAverage,
    pub disks: Vec<ExporterDiskSnapshot>,
    pub networks: Vec<ExporterNetworkSnapshot>,
    pub process_count: ExporterObservation<u64>,
    pub thread_count: ExporterObservation<u64>,
}

impl ExporterSnapshot {
    #[must_use]
    pub fn from_system_snapshot(snapshot: &SystemSnapshot) -> Self {
        let load = snapshot.load_average.as_ref();
        let disks = snapshot
            .disks
            .iter()
            .enumerate()
            .map(|(index, disk)| ExporterDiskSnapshot::from_metrics(index as u32, disk))
            .collect();
        let networks = snapshot
            .networks
            .iter()
            .enumerate()
            .map(|(index, network)| ExporterNetworkSnapshot::from_metrics(index as u32, network))
            .collect();
        let process_count = if snapshot.processes == 0 {
            ExporterObservation::unavailable(DiagnosticEvidenceState::MissingObservation)
        } else {
            ExporterObservation::observed(snapshot.processes as u64)
        };
        Self {
            timestamp_ms: (snapshot.timestamp_ms > 0).then_some(snapshot.timestamp_ms),
            cpu_usage_percent: observation_f32(snapshot.cpu.current_global_usage_pct()),
            memory_used_bytes: observation_u64(snapshot.memory.current_used_bytes()),
            memory_total_bytes: observation_u64(snapshot.memory.current_total_bytes()),
            swap_used_bytes: observation_u64(snapshot.memory.current_swap_used_bytes()),
            swap_total_bytes: observation_u64(snapshot.memory.current_swap_total_bytes()),
            load_average: ExporterLoadAverage {
                one_minute: observation_f32(load.map(|l| l.one_minute)),
                five_minutes: observation_f32(load.map(|l| l.five_minutes)),
                fifteen_minutes: observation_f32(load.map(|l| l.fifteen_minutes)),
            },
            disks,
            networks,
            process_count,
            thread_count: observation_u64(snapshot.threads.map(|value| value as u64)),
        }
    }
}

impl Default for ExporterSnapshot {
    fn default() -> Self {
        let missing = DiagnosticEvidenceState::MissingObservation;
        Self {
            timestamp_ms: None,
            cpu_usage_percent: ExporterObservation::unavailable(missing),
            memory_used_bytes: ExporterObservation::unavailable(missing),
            memory_total_bytes: ExporterObservation::unavailable(missing),
            swap_used_bytes: ExporterObservation::unavailable(missing),
            swap_total_bytes: ExporterObservation::unavailable(missing),
            load_average: ExporterLoadAverage {
                one_minute: ExporterObservation::unavailable(missing),
                five_minutes: ExporterObservation::unavailable(missing),
                fifteen_minutes: ExporterObservation::unavailable(missing),
            },
            disks: Vec::new(),
            networks: Vec::new(),
            process_count: ExporterObservation::unavailable(missing),
            thread_count: ExporterObservation::unavailable(missing),
        }
    }
}

fn observation_u64(value: Option<u64>) -> ExporterObservation<u64> {
    ExporterObservation::from_option(value, DiagnosticEvidenceState::MissingObservation)
}

fn observation_f32(value: Option<f32>) -> ExporterObservation<f32> {
    match value.filter(|sample| sample.is_finite()) {
        Some(value) => ExporterObservation::Observed(value),
        None => ExporterObservation::Unavailable(DiagnosticEvidenceState::MissingObservation),
    }
}

trait MetricScalar: Copy {
    fn to_finite_f64(self) -> Option<f64>;
}

impl MetricScalar for f32 {
    fn to_finite_f64(self) -> Option<f64> {
        let value = f64::from(self);
        value.is_finite().then_some(value)
    }
}

impl MetricScalar for f64 {
    fn to_finite_f64(self) -> Option<f64> {
        self.is_finite().then_some(self)
    }
}

impl MetricScalar for u64 {
    fn to_finite_f64(self) -> Option<f64> {
        Some(self as f64)
    }
}

fn push_unavailable(
    unavailable: &mut Vec<MetricSample>,
    metric: &'static str,
    subject: &str,
    state: DiagnosticEvidenceState,
) {
    unavailable.push(
        MetricSample::new(1.0)
            .with_label("metric", metric)
            .with_label("subject", subject)
            .with_label("reason", normalize_unavailable_state(state).stable_code()),
    );
}

fn push_observation<T: MetricScalar>(
    families: &mut Vec<MetricFamily>,
    unavailable: &mut Vec<MetricSample>,
    schema: &'static MetricSchema,
    subject: &str,
    labels: Vec<MetricLabel>,
    observation: &ExporterObservation<T>,
) {
    match observation {
        ExporterObservation::Observed(value) => match value.to_finite_f64() {
            Some(value) => {
                let sample = MetricSample { labels, value };
                if let Some(family) = families
                    .iter_mut()
                    .find(|family| family.schema.name == schema.name)
                {
                    family.samples.push(sample);
                } else {
                    families.push(MetricFamily::new(schema, vec![sample]));
                }
            }
            None => push_unavailable(
                unavailable,
                schema.name,
                subject,
                DiagnosticEvidenceState::MissingObservation,
            ),
        },
        ExporterObservation::Unavailable(state) => {
            push_unavailable(unavailable, schema.name, subject, *state);
        }
    }
}

fn push_labeled_observation<T: MetricScalar>(
    families: &mut Vec<MetricFamily>,
    unavailable: &mut Vec<MetricSample>,
    schema: &'static MetricSchema,
    subject: &str,
    label_name: &'static str,
    label_value: &str,
    observation: &ExporterObservation<T>,
) {
    push_observation(
        families,
        unavailable,
        schema,
        subject,
        vec![MetricLabel::new(label_name, label_value)],
        observation,
    );
}

/// Convert a typed exporter snapshot into deterministic metric families.
///
/// Only schema-declared, redaction-safe labels are produced. Unavailable or
/// non-finite observations become `taskforest_metric_unavailable` samples
/// rather than zero-valued series.
#[must_use]
pub fn snapshot_metric_families(snapshot: &ExporterSnapshot) -> Vec<MetricFamily> {
    let mut families = Vec::new();
    let mut unavailable = Vec::new();
    families.push(MetricFamily::new(
        &SCHEMA_EXPORTER_INFO,
        vec![
            MetricSample::new(1.0)
                .with_label("schema", PROMETHEUS_EXPORTER_SCHEMA_ID)
                .with_label("version", PROMETHEUS_EXPORTER_SCHEMA_VERSION.to_string()),
        ],
    ));
    let timestamp = match snapshot.timestamp_ms {
        Some(milliseconds) => ExporterObservation::Observed(milliseconds as f64 / 1000.0),
        None => ExporterObservation::Unavailable(DiagnosticEvidenceState::MissingObservation),
    };
    push_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_SNAPSHOT_TIMESTAMP_SECONDS,
        "host",
        Vec::new(),
        &timestamp,
    );
    push_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_CPU_USAGE_PERCENT,
        "host",
        Vec::new(),
        &snapshot.cpu_usage_percent,
    );
    push_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_MEMORY_USED_BYTES,
        "host",
        Vec::new(),
        &snapshot.memory_used_bytes,
    );
    push_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_MEMORY_TOTAL_BYTES,
        "host",
        Vec::new(),
        &snapshot.memory_total_bytes,
    );
    push_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_SWAP_USED_BYTES,
        "host",
        Vec::new(),
        &snapshot.swap_used_bytes,
    );
    push_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_SWAP_TOTAL_BYTES,
        "host",
        Vec::new(),
        &snapshot.swap_total_bytes,
    );
    push_labeled_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_LOAD_AVERAGE,
        "host.load_1m",
        "window",
        "1m",
        &snapshot.load_average.one_minute,
    );
    push_labeled_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_LOAD_AVERAGE,
        "host.load_5m",
        "window",
        "5m",
        &snapshot.load_average.five_minutes,
    );
    push_labeled_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_LOAD_AVERAGE,
        "host.load_15m",
        "window",
        "15m",
        &snapshot.load_average.fifteen_minutes,
    );
    for disk in &snapshot.disks {
        let device = format!("disk_{}", disk.slot);
        let subject = format!("disk:{}", disk.slot);
        for (schema, subject_suffix, field) in [
            (
                &SCHEMA_DISK_CAPACITY_BYTES,
                "capacity",
                &disk.capacity_bytes,
            ),
            (
                &SCHEMA_DISK_AVAILABLE_BYTES,
                "available",
                &disk.available_bytes,
            ),
            (
                &SCHEMA_DISK_READ_BYTES_PER_SECOND,
                "read",
                &disk.read_bytes_per_second,
            ),
            (
                &SCHEMA_DISK_WRITE_BYTES_PER_SECOND,
                "write",
                &disk.write_bytes_per_second,
            ),
        ] {
            let subject_token = format!("{subject}.{subject_suffix}");
            push_labeled_observation(
                &mut families,
                &mut unavailable,
                schema,
                &subject_token,
                "device",
                &device,
                field,
            );
        }
    }
    for network in &snapshot.networks {
        let device = format!("iface_{}", network.slot);
        let subject = format!("network:{}", network.slot);
        for (schema, subject_suffix, field) in [
            (
                &SCHEMA_NETWORK_RECEIVE_BYTES_TOTAL,
                "rx_total",
                &network.total_rx_bytes,
            ),
            (
                &SCHEMA_NETWORK_TRANSMIT_BYTES_TOTAL,
                "tx_total",
                &network.total_tx_bytes,
            ),
            (
                &SCHEMA_NETWORK_RECEIVE_BYTES_PER_SECOND,
                "rx_rate",
                &network.rx_bytes_per_second,
            ),
            (
                &SCHEMA_NETWORK_TRANSMIT_BYTES_PER_SECOND,
                "tx_rate",
                &network.tx_bytes_per_second,
            ),
        ] {
            let subject_token = format!("{subject}.{subject_suffix}");
            push_labeled_observation(
                &mut families,
                &mut unavailable,
                schema,
                &subject_token,
                "device",
                &device,
                field,
            );
        }
    }
    push_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_PROCESS_COUNT,
        "host",
        Vec::new(),
        &snapshot.process_count,
    );
    push_observation(
        &mut families,
        &mut unavailable,
        &SCHEMA_THREAD_COUNT,
        "host",
        Vec::new(),
        &snapshot.thread_count,
    );
    if !unavailable.is_empty() {
        families.push(MetricFamily::new(&SCHEMA_METRIC_UNAVAILABLE, unavailable));
    }
    families
}
