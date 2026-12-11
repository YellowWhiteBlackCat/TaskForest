//! GPU system telemetry observation: wraps `Vec<GpuMetrics>` in a
//! freshness-typed domain value with GPU discovery lifecycle
//! (`DeviceLifecycle`) and per-provider runtime state.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::domain::{SystemDomainValue, SystemObservationState};
use super::{ProviderRuntimeState, sorted_provider_states};
use crate::core::metrics::{GpuClientProcess, GpuLinkReadout, GpuResetReadout};
use crate::core::{DeviceId, DeviceLifecycle, FailureKind, GpuMetrics, SourceStatus};

/// GPU observations own GPU discovery lifecycle and runtime provider health.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GpuTelemetryObservation {
    value: SystemDomainValue<Vec<GpuMetrics>>,
    provider_states: Vec<ProviderRuntimeState>,
    device_lifecycles: BTreeMap<DeviceId, DeviceLifecycle>,
    /// GPU client-process inventory collected alongside the device
    /// values. `#[serde(default)]` keeps older payloads decoding as
    /// an empty (uncollected) inventory.
    #[serde(default)]
    gpu_clients: Vec<GpuClientProcess>,
    /// Kernel GPU reset-counter readouts collected alongside the
    /// device values. `#[serde(default)]` keeps older payloads
    /// decoding as an empty (uncollected) inventory.
    #[serde(default)]
    gpu_resets: Vec<GpuResetReadout>,
    /// PCIe link readouts collected alongside the device values.
    #[serde(default)]
    gpu_links: Vec<GpuLinkReadout>,
}

impl GpuTelemetryObservation {
    #[must_use]
    pub fn current(
        value: Vec<GpuMetrics>,
        observed_at_ms: u64,
        sources: Vec<SourceStatus>,
        provider_states: Vec<ProviderRuntimeState>,
        device_lifecycles: BTreeMap<DeviceId, DeviceLifecycle>,
    ) -> Self {
        Self {
            value: SystemDomainValue::current(value, observed_at_ms, sources),
            provider_states: sorted_provider_states(provider_states),
            device_lifecycles,
            gpu_clients: Vec::new(),
            gpu_resets: Vec::new(),
            gpu_links: Vec::new(),
        }
    }

    #[must_use]
    pub fn partial(
        value: Vec<GpuMetrics>,
        observed_at_ms: u64,
        failure: FailureKind,
        sources: Vec<SourceStatus>,
        provider_states: Vec<ProviderRuntimeState>,
        device_lifecycles: BTreeMap<DeviceId, DeviceLifecycle>,
    ) -> Self {
        Self {
            value: SystemDomainValue::partial(value, observed_at_ms, failure, sources),
            provider_states: sorted_provider_states(provider_states),
            device_lifecycles,
            gpu_clients: Vec::new(),
            gpu_resets: Vec::new(),
            gpu_links: Vec::new(),
        }
    }

    #[must_use]
    pub fn stale(
        last_value: Vec<GpuMetrics>,
        last_success_ms: u64,
        failure: FailureKind,
        sources: Vec<SourceStatus>,
        provider_states: Vec<ProviderRuntimeState>,
        device_lifecycles: BTreeMap<DeviceId, DeviceLifecycle>,
    ) -> Self {
        Self {
            value: SystemDomainValue::stale(last_value, last_success_ms, failure, sources),
            provider_states: sorted_provider_states(provider_states),
            device_lifecycles,
            gpu_clients: Vec::new(),
            gpu_resets: Vec::new(),
            gpu_links: Vec::new(),
        }
    }

    #[must_use]
    pub fn unavailable(
        failure: FailureKind,
        sources: Vec<SourceStatus>,
        provider_states: Vec<ProviderRuntimeState>,
        device_lifecycles: BTreeMap<DeviceId, DeviceLifecycle>,
    ) -> Self {
        Self {
            value: SystemDomainValue::unavailable(failure, sources),
            provider_states: sorted_provider_states(provider_states),
            device_lifecycles,
            gpu_clients: Vec::new(),
            gpu_resets: Vec::new(),
            gpu_links: Vec::new(),
        }
    }

    /// Attach the GPU client-process inventory collected with this
    /// observation. Providers without a client lane keep the empty
    /// default.
    #[must_use]
    pub fn with_gpu_clients(mut self, clients: Vec<GpuClientProcess>) -> Self {
        self.gpu_clients = clients;
        self
    }

    /// The GPU client-process inventory carried by this observation
    /// (empty when uncollected).
    #[must_use]
    pub fn gpu_clients(&self) -> &[GpuClientProcess] {
        &self.gpu_clients
    }

    /// Attach the GPU reset-counter readouts collected with this
    /// observation.
    #[must_use]
    pub fn with_gpu_resets(mut self, resets: Vec<GpuResetReadout>) -> Self {
        self.gpu_resets = resets;
        self
    }

    /// The GPU reset-counter readouts carried by this observation
    /// (empty when uncollected).
    #[must_use]
    pub fn gpu_resets(&self) -> &[GpuResetReadout] {
        &self.gpu_resets
    }

    /// Attach the PCIe link readouts collected with this observation.
    #[must_use]
    pub fn with_gpu_links(mut self, links: Vec<GpuLinkReadout>) -> Self {
        self.gpu_links = links;
        self
    }

    /// The PCIe link readouts carried by this observation (empty
    /// when uncollected).
    #[must_use]
    pub fn gpu_links(&self) -> &[GpuLinkReadout] {
        &self.gpu_links
    }

    #[must_use]
    pub const fn state(&self) -> SystemObservationState {
        self.value.state()
    }

    #[must_use]
    pub fn current_value(&self) -> Option<&[GpuMetrics]> {
        self.value.current_value().map(Vec::as_slice)
    }

    #[must_use]
    pub fn last_known_value(&self) -> Option<&[GpuMetrics]> {
        self.value.last_known_value().map(Vec::as_slice)
    }

    #[must_use]
    pub fn sources(&self) -> &[SourceStatus] {
        self.value.sources()
    }

    #[must_use]
    pub fn provider_states(&self) -> &[ProviderRuntimeState] {
        &self.provider_states
    }

    #[must_use]
    pub const fn device_lifecycles(&self) -> &BTreeMap<DeviceId, DeviceLifecycle> {
        &self.device_lifecycles
    }
}
