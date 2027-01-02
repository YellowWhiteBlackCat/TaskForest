//! Versioned Prometheus exporter metric schema, observation and redaction policy.

use taskforest_core::core::DiagnosticEvidenceState;

pub const PROMETHEUS_EXPORTER_SCHEMA_VERSION: u32 = 1;
pub const PROMETHEUS_EXPORTER_SCHEMA_ID: &str = "taskforest.prometheus.v1";
pub const MAX_EXPORTER_SERIES: usize = 128;
pub const MAX_EXPORTER_OUTPUT_BYTES: usize = 64 * 1024;
pub const DEFAULT_EXPORTER_PORT: u16 = 9464;
pub const DEFAULT_EXPORTER_MAX_CONCURRENT_SCRAPES: usize = 2;
pub const MAX_EXPORTER_CONCURRENT_SCRAPES: usize = 8;
pub const MAX_EXPORTER_BEARER_TOKEN_CHARS: usize = 512;

pub const METRIC_EXPORTER_INFO: &str = "taskforest_exporter_info";
pub const METRIC_SNAPSHOT_TIMESTAMP_SECONDS: &str = "taskforest_snapshot_timestamp_seconds";
pub const METRIC_CPU_USAGE_PERCENT: &str = "taskforest_cpu_usage_percent";
pub const METRIC_MEMORY_USED_BYTES: &str = "taskforest_memory_used_bytes";
pub const METRIC_MEMORY_TOTAL_BYTES: &str = "taskforest_memory_total_bytes";
pub const METRIC_SWAP_USED_BYTES: &str = "taskforest_swap_used_bytes";
pub const METRIC_SWAP_TOTAL_BYTES: &str = "taskforest_swap_total_bytes";
pub const METRIC_LOAD_AVERAGE: &str = "taskforest_load_average";
pub const METRIC_DISK_CAPACITY_BYTES: &str = "taskforest_disk_capacity_bytes";
pub const METRIC_DISK_AVAILABLE_BYTES: &str = "taskforest_disk_available_bytes";
pub const METRIC_DISK_READ_BYTES_PER_SECOND: &str = "taskforest_disk_read_bytes_per_second";
pub const METRIC_DISK_WRITE_BYTES_PER_SECOND: &str = "taskforest_disk_write_bytes_per_second";
pub const METRIC_NETWORK_RECEIVE_BYTES_TOTAL: &str = "taskforest_network_receive_bytes_total";
pub const METRIC_NETWORK_TRANSMIT_BYTES_TOTAL: &str = "taskforest_network_transmit_bytes_total";
pub const METRIC_NETWORK_RECEIVE_BYTES_PER_SECOND: &str =
    "taskforest_network_receive_bytes_per_second";
pub const METRIC_NETWORK_TRANSMIT_BYTES_PER_SECOND: &str =
    "taskforest_network_transmit_bytes_per_second";
pub const METRIC_PROCESS_COUNT: &str = "taskforest_process_count";
pub const METRIC_THREAD_COUNT: &str = "taskforest_thread_count";
pub const METRIC_METRIC_UNAVAILABLE: &str = "taskforest_metric_unavailable";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricUnit {
    Info,
    Percent,
    Bytes,
    BytesPerSecond,
    Load,
    Seconds,
    Count,
}

impl MetricUnit {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Percent => "percent",
            Self::Bytes => "bytes",
            Self::BytesPerSecond => "bytes_per_second",
            Self::Load => "load",
            Self::Seconds => "seconds",
            Self::Count => "count",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricType {
    Gauge,
    Counter,
}

impl MetricType {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Gauge => "gauge",
            Self::Counter => "counter",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SensitiveFieldClass {
    ProcessArgs,
    Paths,
    Usernames,
    WifiSsid,
    IpAddress,
    MacAddress,
    Hostnames,
}

impl SensitiveFieldClass {
    pub const ALL: [Self; 7] = [
        Self::ProcessArgs,
        Self::Paths,
        Self::Usernames,
        Self::WifiSsid,
        Self::IpAddress,
        Self::MacAddress,
        Self::Hostnames,
    ];

    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::ProcessArgs => "process_args",
            Self::Paths => "paths",
            Self::Usernames => "usernames",
            Self::WifiSsid => "wifi_ssid",
            Self::IpAddress => "ip_address",
            Self::MacAddress => "mac_address",
            Self::Hostnames => "hostnames",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelClass {
    Safe,
    Sensitive(SensitiveFieldClass),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelPolicy {
    pub name: &'static str,
    pub class: LabelClass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetricSchema {
    pub name: &'static str,
    pub help: &'static str,
    pub unit: MetricUnit,
    pub metric_type: MetricType,
    pub labels: &'static [LabelPolicy],
}

const NO_LABELS: &[LabelPolicy] = &[];
const INFO_LABELS: &[LabelPolicy] = &[
    LabelPolicy {
        name: "schema",
        class: LabelClass::Safe,
    },
    LabelPolicy {
        name: "version",
        class: LabelClass::Safe,
    },
];
const WINDOW_LABELS: &[LabelPolicy] = &[LabelPolicy {
    name: "window",
    class: LabelClass::Safe,
}];
const DEVICE_LABELS: &[LabelPolicy] = &[LabelPolicy {
    name: "device",
    class: LabelClass::Safe,
}];
const UNAVAILABLE_LABELS: &[LabelPolicy] = &[
    LabelPolicy {
        name: "metric",
        class: LabelClass::Safe,
    },
    LabelPolicy {
        name: "subject",
        class: LabelClass::Safe,
    },
    LabelPolicy {
        name: "reason",
        class: LabelClass::Safe,
    },
];

const fn gauge(
    name: &'static str,
    help: &'static str,
    unit: MetricUnit,
    labels: &'static [LabelPolicy],
) -> MetricSchema {
    MetricSchema {
        name,
        help,
        unit,
        metric_type: MetricType::Gauge,
        labels,
    }
}

const fn counter(
    name: &'static str,
    help: &'static str,
    unit: MetricUnit,
    labels: &'static [LabelPolicy],
) -> MetricSchema {
    MetricSchema {
        name,
        help,
        unit,
        metric_type: MetricType::Counter,
        labels,
    }
}

pub static SCHEMA_EXPORTER_INFO: MetricSchema = gauge(
    METRIC_EXPORTER_INFO,
    "Exporter schema identity; value is always 1.",
    MetricUnit::Info,
    INFO_LABELS,
);
pub static SCHEMA_SNAPSHOT_TIMESTAMP_SECONDS: MetricSchema = gauge(
    METRIC_SNAPSHOT_TIMESTAMP_SECONDS,
    "Unix timestamp of the exported snapshot in seconds.",
    MetricUnit::Seconds,
    NO_LABELS,
);
pub static SCHEMA_CPU_USAGE_PERCENT: MetricSchema = gauge(
    METRIC_CPU_USAGE_PERCENT,
    "Aggregate CPU utilization in percent.",
    MetricUnit::Percent,
    NO_LABELS,
);
pub static SCHEMA_MEMORY_USED_BYTES: MetricSchema = gauge(
    METRIC_MEMORY_USED_BYTES,
    "Observed used memory in bytes.",
    MetricUnit::Bytes,
    NO_LABELS,
);
pub static SCHEMA_MEMORY_TOTAL_BYTES: MetricSchema = gauge(
    METRIC_MEMORY_TOTAL_BYTES,
    "Observed total memory in bytes.",
    MetricUnit::Bytes,
    NO_LABELS,
);
pub static SCHEMA_SWAP_USED_BYTES: MetricSchema = gauge(
    METRIC_SWAP_USED_BYTES,
    "Observed used swap in bytes.",
    MetricUnit::Bytes,
    NO_LABELS,
);
pub static SCHEMA_SWAP_TOTAL_BYTES: MetricSchema = gauge(
    METRIC_SWAP_TOTAL_BYTES,
    "Observed total swap in bytes.",
    MetricUnit::Bytes,
    NO_LABELS,
);
pub static SCHEMA_LOAD_AVERAGE: MetricSchema = gauge(
    METRIC_LOAD_AVERAGE,
    "Host load average by window.",
    MetricUnit::Load,
    WINDOW_LABELS,
);
pub static SCHEMA_DISK_CAPACITY_BYTES: MetricSchema = gauge(
    METRIC_DISK_CAPACITY_BYTES,
    "Disk capacity in bytes by synthetic device slot.",
    MetricUnit::Bytes,
    DEVICE_LABELS,
);
pub static SCHEMA_DISK_AVAILABLE_BYTES: MetricSchema = gauge(
    METRIC_DISK_AVAILABLE_BYTES,
    "Disk available bytes by synthetic device slot.",
    MetricUnit::Bytes,
    DEVICE_LABELS,
);
pub static SCHEMA_DISK_READ_BYTES_PER_SECOND: MetricSchema = gauge(
    METRIC_DISK_READ_BYTES_PER_SECOND,
    "Disk read throughput in bytes per second.",
    MetricUnit::BytesPerSecond,
    DEVICE_LABELS,
);
pub static SCHEMA_DISK_WRITE_BYTES_PER_SECOND: MetricSchema = gauge(
    METRIC_DISK_WRITE_BYTES_PER_SECOND,
    "Disk write throughput in bytes per second.",
    MetricUnit::BytesPerSecond,
    DEVICE_LABELS,
);
pub static SCHEMA_NETWORK_RECEIVE_BYTES_TOTAL: MetricSchema = counter(
    METRIC_NETWORK_RECEIVE_BYTES_TOTAL,
    "Cumulative received bytes by synthetic interface slot.",
    MetricUnit::Bytes,
    DEVICE_LABELS,
);
pub static SCHEMA_NETWORK_TRANSMIT_BYTES_TOTAL: MetricSchema = counter(
    METRIC_NETWORK_TRANSMIT_BYTES_TOTAL,
    "Cumulative transmitted bytes by synthetic interface slot.",
    MetricUnit::Bytes,
    DEVICE_LABELS,
);
pub static SCHEMA_NETWORK_RECEIVE_BYTES_PER_SECOND: MetricSchema = gauge(
    METRIC_NETWORK_RECEIVE_BYTES_PER_SECOND,
    "Network receive throughput in bytes per second.",
    MetricUnit::BytesPerSecond,
    DEVICE_LABELS,
);
pub static SCHEMA_NETWORK_TRANSMIT_BYTES_PER_SECOND: MetricSchema = gauge(
    METRIC_NETWORK_TRANSMIT_BYTES_PER_SECOND,
    "Network transmit throughput in bytes per second.",
    MetricUnit::BytesPerSecond,
    DEVICE_LABELS,
);
pub static SCHEMA_PROCESS_COUNT: MetricSchema = gauge(
    METRIC_PROCESS_COUNT,
    "Provider-observed process count.",
    MetricUnit::Count,
    NO_LABELS,
);
pub static SCHEMA_THREAD_COUNT: MetricSchema = gauge(
    METRIC_THREAD_COUNT,
    "Provider-observed execution thread count.",
    MetricUnit::Count,
    NO_LABELS,
);
pub static SCHEMA_METRIC_UNAVAILABLE: MetricSchema = gauge(
    METRIC_METRIC_UNAVAILABLE,
    "Typed unavailable state for an omitted metric; value is always 1.",
    MetricUnit::Info,
    UNAVAILABLE_LABELS,
);

/// The single versioned exporter metric schema, in canonical order.
pub static PROMETHEUS_METRIC_SCHEMA: &[&MetricSchema] = &[
    &SCHEMA_EXPORTER_INFO,
    &SCHEMA_SNAPSHOT_TIMESTAMP_SECONDS,
    &SCHEMA_CPU_USAGE_PERCENT,
    &SCHEMA_MEMORY_USED_BYTES,
    &SCHEMA_MEMORY_TOTAL_BYTES,
    &SCHEMA_SWAP_USED_BYTES,
    &SCHEMA_SWAP_TOTAL_BYTES,
    &SCHEMA_LOAD_AVERAGE,
    &SCHEMA_DISK_CAPACITY_BYTES,
    &SCHEMA_DISK_AVAILABLE_BYTES,
    &SCHEMA_DISK_READ_BYTES_PER_SECOND,
    &SCHEMA_DISK_WRITE_BYTES_PER_SECOND,
    &SCHEMA_NETWORK_RECEIVE_BYTES_TOTAL,
    &SCHEMA_NETWORK_TRANSMIT_BYTES_TOTAL,
    &SCHEMA_NETWORK_RECEIVE_BYTES_PER_SECOND,
    &SCHEMA_NETWORK_TRANSMIT_BYTES_PER_SECOND,
    &SCHEMA_PROCESS_COUNT,
    &SCHEMA_THREAD_COUNT,
    &SCHEMA_METRIC_UNAVAILABLE,
];

#[must_use]
pub fn metric_schema(name: &str) -> Option<&'static MetricSchema> {
    PROMETHEUS_METRIC_SCHEMA
        .iter()
        .copied()
        .find(|schema| schema.name == name)
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExporterObservation<T> {
    Observed(T),
    Unavailable(DiagnosticEvidenceState),
}

impl<T> ExporterObservation<T> {
    #[must_use]
    pub const fn observed(value: T) -> Self {
        Self::Observed(value)
    }

    #[must_use]
    pub const fn unavailable(state: DiagnosticEvidenceState) -> Self {
        Self::Unavailable(state)
    }

    #[must_use]
    pub fn from_option(value: Option<T>, state: DiagnosticEvidenceState) -> Self {
        match value {
            Some(value) => Self::Observed(value),
            None => Self::Unavailable(normalize_unavailable_state(state)),
        }
    }

    #[must_use]
    pub const fn state(&self) -> DiagnosticEvidenceState {
        match self {
            Self::Observed(_) => DiagnosticEvidenceState::Observed,
            Self::Unavailable(state) => *state,
        }
    }

    #[must_use]
    pub const fn value(&self) -> Option<&T> {
        match self {
            Self::Observed(value) => Some(value),
            Self::Unavailable(_) => None,
        }
    }

    #[must_use]
    pub const fn is_observed(&self) -> bool {
        matches!(self, Self::Observed(_))
    }
}

pub(super) const fn normalize_unavailable_state(
    state: DiagnosticEvidenceState,
) -> DiagnosticEvidenceState {
    if state.is_observed() {
        DiagnosticEvidenceState::MissingObservation
    } else {
        state
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ExporterRedactionPolicy {
    include_process_args: bool,
    include_paths: bool,
    include_usernames: bool,
    include_ssid: bool,
    include_ip_addresses: bool,
    include_mac_addresses: bool,
    include_hostnames: bool,
}

impl ExporterRedactionPolicy {
    #[must_use]
    pub const fn default_excludes_sensitive() -> Self {
        Self {
            include_process_args: false,
            include_paths: false,
            include_usernames: false,
            include_ssid: false,
            include_ip_addresses: false,
            include_mac_addresses: false,
            include_hostnames: false,
        }
    }

    #[must_use]
    pub const fn allows(self, class: SensitiveFieldClass) -> bool {
        match class {
            SensitiveFieldClass::ProcessArgs => self.include_process_args,
            SensitiveFieldClass::Paths => self.include_paths,
            SensitiveFieldClass::Usernames => self.include_usernames,
            SensitiveFieldClass::WifiSsid => self.include_ssid,
            SensitiveFieldClass::IpAddress => self.include_ip_addresses,
            SensitiveFieldClass::MacAddress => self.include_mac_addresses,
            SensitiveFieldClass::Hostnames => self.include_hostnames,
        }
    }

    #[must_use]
    pub const fn allows_label_class(self, class: LabelClass) -> bool {
        match class {
            LabelClass::Safe => true,
            LabelClass::Sensitive(field) => self.allows(field),
        }
    }
}
