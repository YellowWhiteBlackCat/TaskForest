//! Memory system-telemetry domain collector.
//!
//! Owns `LinuxMemoryTelemetryCollector`, which keeps a private sysinfo refresh
//! and used-memory rate baseline separate from other domains.

use std::time::Instant;

use sysinfo::System;
use taskforest_core::{
    FailureKind, MemoryMetrics, MemoryTelemetryObservation, ProviderId, SourceOutcome, SourceStatus,
};

use super::{LinuxSystemDomainCollector, SourceQuality, source_quality, sysinfo_failure};
use crate::engine::collector::compute::{collect_memory, memory_sources};

/// Memory-only Linux collector with a private sysinfo refresh and rate state.
pub(crate) struct LinuxMemoryTelemetryCollector {
    /// `None` when sysinfo could not open its OS handles at construction.
    system: Option<System>,
    construction_failure: Option<FailureKind>,
    previous_used: Option<(u64, Instant)>,
    previous_swap_activity: Option<super::super::compute::SwapActivitySample>,
    last_value: Option<(MemoryMetrics, u64)>,
}

impl LinuxMemoryTelemetryCollector {
    #[must_use]
    pub(crate) fn new() -> Self {
        let (system, construction_failure) = match System::new() {
            Ok(system) => (Some(system), None),
            Err(error) => (None, Some(sysinfo_failure(&error))),
        };
        Self {
            system,
            construction_failure,
            previous_used: None,
            previous_swap_activity: None,
            last_value: None,
        }
    }

    pub(crate) fn observe(&mut self, now: Instant, now_ms: u64) -> MemoryTelemetryObservation {
        <Self as LinuxSystemDomainCollector>::observe(self, now, now_ms)
    }
}

impl Default for LinuxMemoryTelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxSystemDomainCollector for LinuxMemoryTelemetryCollector {
    type Observation = MemoryTelemetryObservation;

    fn observe(&mut self, now: Instant, now_ms: u64) -> Self::Observation {
        let Some(system) = self.system.as_mut() else {
            let failure = self
                .construction_failure
                .unwrap_or(FailureKind::ProviderFault);
            return MemoryTelemetryObservation::unavailable(
                failure,
                vec![SourceStatus {
                    provider: ProviderId::borrowed(memory_sources::SYSINFO_PROVIDER),
                    outcome: SourceOutcome::Unavailable(failure),
                    item_count: 0,
                }],
            );
        };
        system.refresh_memory();
        let mut snapshot = collect_memory(
            system,
            &mut self.previous_used,
            &mut self.previous_swap_activity,
            now,
            now_ms,
        );
        if let Some((previous, _)) = &self.last_value {
            snapshot.value.retain_previous_observations(previous);
        }
        let quality = source_quality(&snapshot.sources);
        match quality {
            SourceQuality::Current => {
                self.last_value = Some((snapshot.value.clone(), now_ms));
                MemoryTelemetryObservation::current(snapshot.value, now_ms, snapshot.sources)
            }
            SourceQuality::Partial(failure) => {
                self.last_value = Some((snapshot.value.clone(), now_ms));
                MemoryTelemetryObservation::partial(
                    snapshot.value,
                    now_ms,
                    failure,
                    snapshot.sources,
                )
            }
            SourceQuality::Unavailable(failure) => self.last_value.as_ref().map_or_else(
                || MemoryTelemetryObservation::unavailable(failure, snapshot.sources.clone()),
                |(last_value, last_success_ms)| {
                    MemoryTelemetryObservation::stale(
                        last_value.clone(),
                        *last_success_ms,
                        failure,
                        snapshot.sources.clone(),
                    )
                },
            ),
        }
    }
}
