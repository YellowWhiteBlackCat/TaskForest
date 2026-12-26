//! Native CPU and memory telemetry collectors.
//!
//! These collectors own counter-to-rate conversion details that are specific
//! to compute telemetry. The snapshot assembler only schedules them through
//! the corresponding capability traits in `providers`.

use super::*;
use sysinfo::System;
use taskforest_contract::CompositeSourceSnapshot;
use taskforest_core::core::metrics::{
    CpuFrequencySource, CpuScalarObservations, ScalarAvailability, ScalarObservationGroup,
    ScalarObservationSlot, cpu_usage_pct_observation,
};

#[cfg(target_os = "linux")]
use nix::unistd::{SysconfVar, sysconf};

pub(crate) mod cpu_sources;
pub(crate) mod memory_sources;

// Pure zram mm_stat parser seam for the fuzz workspace; reachable only
// through the gated re-export chain up to the crate root (same pattern as
// the procfs parser exports).
#[cfg(feature = "test-support")]
pub use memory_sources::parse_zram_mm_stat;

use cpu_sources::diagnostics::{
    observe_cpu_idle_states, observe_cpu_packages, observe_interrupts, observe_power_limits,
    observe_softirqs,
};
use cpu_sources::{
    bogomips_to_frequency_value, observe_bogomips, observe_cpufreq, observe_rapl,
    observe_temperatures,
};
use memory_sources::{observe_compressed_swap, observe_dmi_memory, observe_meminfo};
mod helpers;

pub(super) use helpers::*;

/// Gather all CPU telemetry for one tick: per-core + global utilization, live
/// frequency, package temperature, native performance policy, cache layout,
/// and RAPL package power.
pub(super) fn collect_cpu(
    sys: &System,
    prev_rapl: &mut Option<(u64, Instant)>,
    cache: (Option<u64>, Option<u64>, Option<u64>, Option<u64>),
    rapl_max_energy_uj: u64,
    now: Instant,
    now_ms: u64,
) -> CompositeSourceSnapshot<CpuMetrics> {
    let cpus = sys.cpus();
    let global_usage = sys.global_cpu_usage();
    let core_usages: Vec<f32> = cpus.iter().map(|cpu| cpu.usage()).collect();
    let brand = cpus
        .first()
        .map(|cpu| cpu.brand().trim())
        .filter(|brand| !brand.is_empty())
        .map(str::to_string);

    // sysinfo 0.40 reports topology failure as a typed error instead of `None`;
    // an unavailable count stays absent rather than becoming a zero.
    let physical_core_count = System::physical_core_count()
        .ok()
        .filter(|count| *count > 0);
    let sysinfo_status = cpu_sources::sysinfo_status(cpus.len(), physical_core_count.is_some());
    let cpufreq = observe_cpufreq(cpus.len());
    let power_limits = observe_power_limits();
    let bogomips = observe_bogomips();
    let temperatures = observe_temperatures(cpus.len());
    let packages = observe_cpu_packages(cpus.len());
    let idle_states = observe_cpu_idle_states();
    let interrupts = observe_interrupts(cpus.len());
    let softirqs = observe_softirqs(cpus.len());
    let rapl = observe_rapl();
    let sysinfo_frequency_mhz = cpus
        .first()
        .and_then(|cpu| observed_sysinfo_frequency_mhz(cpu.frequency()));
    let (frequency_mhz, frequency_source) =
        cpufreq.current_mhz.or(sysinfo_frequency_mhz).map_or_else(
            || {
                bogomips
                    .value
                    .and_then(bogomips_to_frequency_value)
                    .map_or((None, CpuFrequencySource::Native), |frequency| {
                        (Some(frequency), CpuFrequencySource::BogoMips)
                    })
            },
            |frequency| (Some(frequency), CpuFrequencySource::Native),
        );
    let max_freq_mhz = cpufreq.max_mhz;

    // RAPL is a wrapping monotonic energy counter. A failed read must not seed
    // the next delta or the following successful sample would report a spike.
    let power_observation = observe_rapl_power(
        rapl.energy_uj,
        prev_rapl,
        rapl_max_energy_uj,
        now,
        now_ms,
        &rapl.status,
    );
    let usage_failure = if cpus.is_empty() {
        Some(FailureKind::ProviderFault)
    } else {
        None
    };
    // Value-sanity gate only: zero-window/rollback counter discipline lives in
    // core `counter.rs`; this stops phantom percentages at the sysinfo border.
    let global_usage_observation = usage_failure.map_or_else(
        || cpu_usage_pct_observation(global_usage, now_ms),
        ScalarObservation::unavailable,
    );
    let core_usage_group = usage_failure.map_or_else(
        || usage_group_from_percentages(&core_usages, now_ms),
        ScalarObservationGroup::unavailable,
    );
    let frequency_observation = if cpufreq.current_mhz.is_some() {
        scalar_from_source(cpufreq.current_mhz, &cpufreq.status, now_ms)
    } else if let Some(frequency) = sysinfo_frequency_mhz {
        ScalarObservation::available(frequency, now_ms)
    } else if let Some(frequency) = frequency_mhz {
        scalar_from_source(Some(frequency), &bogomips.status, now_ms)
    } else {
        scalar_from_source(None, &bogomips.status, now_ms)
    };
    let max_frequency_observation = scalar_from_source(max_freq_mhz, &cpufreq.status, now_ms);
    let per_core_frequency_observations = cpufreq
        .per_core_mhz
        .iter()
        .copied()
        .map(|frequency| scalar_from_source(frequency, &cpufreq.status, now_ms))
        .collect::<Vec<_>>();
    let per_core_frequency_group = scalar_group_from_source(
        per_core_frequency_observations.clone(),
        &cpufreq.status,
        now_ms,
    );
    let temperature_observation =
        scalar_from_source(temperatures.package_c, &temperatures.status, now_ms);
    let per_core_temperature_observations = temperatures
        .per_core_c
        .iter()
        .map(|reading| match reading {
            Some(cpu_sources::LogicalCoreTemperature {
                temperature_c,
                provenance: cpu_sources::TemperatureProvenance::DirectlyMeasured,
            }) => scalar_from_source(Some(*temperature_c), &temperatures.status, now_ms),
            Some(cpu_sources::LogicalCoreTemperature {
                temperature_c,
                provenance: cpu_sources::TemperatureProvenance::PhysicalSiblingShared,
            }) => ScalarObservation::partial(*temperature_c, now_ms, FailureKind::Unsupported),
            None => scalar_from_source(None, &temperatures.status, now_ms),
        })
        .collect::<Vec<_>>();
    let per_core_temperature_group = scalar_group_from_source(
        per_core_temperature_observations.clone(),
        &temperatures.status,
        now_ms,
    );
    let scalar_observations = CpuScalarObservations {
        global_usage_pct: global_usage_observation,
        core_usage_group,
        frequency_mhz: frequency_observation,
        max_frequency_mhz: max_frequency_observation,
        per_core_frequency_group,
        temperature_c: temperature_observation,
        per_core_temperature_group,
        power_w: power_observation,
    };

    let (l1d_cache_kb, l1i_cache_kb, l2_cache_kb, l3_cache_kb) = cache;
    let mut sources = vec![
        sysinfo_status,
        cpufreq.status,
        temperatures.status,
        rapl.status,
    ];
    // BogoMIPS is an optional fallback source. Its absence must not degrade a
    // healthy native-frequency CPU domain; once it is actually selected (or is
    // the only remaining frequency source), publish its typed outcome.
    if frequency_source.is_bogomips() || frequency_mhz.is_none() {
        sources.push(bogomips.status);
    }

    let mut metrics = CpuMetrics::from_observations(scalar_observations);
    metrics.brand = brand;
    metrics.frequency_source = frequency_source;
    metrics.temperature_source = temperatures.package_source;
    metrics.physical_cores = physical_core_count;
    metrics.logical_cores = (!cpus.is_empty()).then_some(cpus.len());
    metrics.l1d_cache_kb = l1d_cache_kb;
    metrics.l1i_cache_kb = l1i_cache_kb;
    metrics.l2_cache_kb = l2_cache_kb;
    metrics.l3_cache_kb = l3_cache_kb;
    metrics.performance_policy = CpuPerformancePolicy {
        frequency_implementation: cpufreq.driver,
        active_policy: cpufreq.governor,
        energy_preference: cpufreq.power_preference,
        boost_enabled: cpufreq.boost_enabled,
        boost_max_frequency_mhz: cpufreq.boost_max_frequency_mhz,
        power_limit_1_w: power_limits.0,
        power_limit_2_w: power_limits.1,
        power_time_window_ms: power_limits.2,
    };
    metrics.packages = packages;
    metrics.idle_states = idle_states;
    metrics.interrupts = interrupts;
    metrics.softirqs = softirqs;
    CompositeSourceSnapshot::new(metrics, sources)
}

/// Gather the memory breakdown and the signed used-memory delta rate for one
/// tick. Static DMI facts and dynamic `/proc/meminfo` values are assembled into
/// the shared memory model here, inside the native adapter.
pub(crate) struct MemoryCollectionState<'a> {
    pub(crate) previous_used: &'a mut Option<(u64, Instant)>,
    pub(crate) previous_swap_activity: &'a mut Option<SwapActivitySample>,
    pub(crate) previous_direct_scan: &'a mut Option<VmstatCounterSample>,
    pub(crate) previous_compact_stall: &'a mut Option<VmstatCounterSample>,
    pub(crate) previous_thp_fault_alloc: &'a mut Option<VmstatCounterSample>,
    pub(crate) now: Instant,
    pub(crate) now_ms: u64,
}

pub(super) fn collect_memory(
    sys: &System,
    state: MemoryCollectionState<'_>,
) -> CompositeSourceSnapshot<MemoryMetrics> {
    let MemoryCollectionState {
        previous_used: prev_mem_used,
        previous_swap_activity: prev_swap_activity,
        previous_direct_scan: prev_direct_scan,
        previous_compact_stall: prev_compact_stall,
        previous_thp_fault_alloc: prev_thp_fault_alloc,
        now,
        now_ms,
    } = state;
    let meminfo = observe_meminfo();
    let dmi = observe_dmi_memory();
    let compressed_swap = observe_compressed_swap();
    let module_and_compression = memory_sources::assemble_module_and_compression_observations(
        &dmi,
        &compressed_swap,
        now_ms,
    );
    let sysinfo_status = memory_sources::sysinfo_status();
    let mem_total = sys.total_memory();
    let mem_available = sys.available_memory();
    let mem_used = sys.used_memory();
    let (bytes_per_sec, new_prev) = delta_rate(*prev_mem_used, mem_used, now);
    *prev_mem_used = new_prev;
    let mem_used_rate_mbps = bytes_per_sec.map(|rate| (rate / 1_048_576.0) as f32);
    let swap_activity = read_swap_activity();
    let page_size = linux_page_size();
    let (swap_in_rate, next_swap) = swap_rate(
        *prev_swap_activity,
        swap_activity,
        now,
        now_ms,
        page_size,
        |values| values.0,
    );
    let (swap_out_rate, _) = swap_rate(
        *prev_swap_activity,
        swap_activity,
        now,
        now_ms,
        page_size,
        |values| values.1,
    );
    *prev_swap_activity = next_swap;
    let (direct_scan_obs, next_direct_scan) = vmstat_counter_rate(
        *prev_direct_scan,
        read_vmstat_counter("pgscan_direct"),
        now,
        now_ms,
    );
    *prev_direct_scan = next_direct_scan;
    let (compaction_obs, next_compaction) = vmstat_counter_rate(
        *prev_compact_stall,
        read_vmstat_counter("compact_stall"),
        now,
        now_ms,
    );
    *prev_compact_stall = next_compaction;
    let (thp_fault_obs, next_thp_fault) = vmstat_counter_rate(
        *prev_thp_fault_alloc,
        read_vmstat_counter("thp_fault_alloc"),
        now,
        now_ms,
    );
    *prev_thp_fault_alloc = next_thp_fault;
    let scalar_observations = MemoryScalarObservations {
        total_bytes: ScalarObservation::available(mem_total, now_ms),
        used_bytes: ScalarObservation::available(mem_used, now_ms),
        available_bytes: ScalarObservation::available(mem_available, now_ms),
        swap_total_bytes: ScalarObservation::available(sys.total_swap(), now_ms),
        swap_used_bytes: ScalarObservation::available(sys.used_swap(), now_ms),
        used_rate_mib_per_sec: mem_used_rate_mbps.map_or_else(
            || ScalarObservation::unavailable(FailureKind::TemporarilyUnavailable),
            |rate| ScalarObservation::available(rate, now_ms),
        ),
        swap_in_bytes_per_sec: swap_in_rate,
        swap_out_bytes_per_sec: swap_out_rate,
        direct_scan_pages_per_sec: direct_scan_obs,
        compaction_stall_per_sec: compaction_obs,
        thp_fault_alloc_per_sec: thp_fault_obs,
    };
    let optional_observations = MemoryOptionalObservations {
        composition: MemoryCompositionObservations {
            cached_bytes: optional_from_source(
                meminfo.fields.get("Cached").copied(),
                &meminfo.status,
                now_ms,
            ),
            buffers_bytes: optional_from_source(
                meminfo.fields.get("Buffers").copied(),
                &meminfo.status,
                now_ms,
            ),
            active_bytes: optional_from_source(
                meminfo.fields.get("Active").copied(),
                &meminfo.status,
                now_ms,
            ),
            inactive_bytes: optional_from_source(
                meminfo.fields.get("Inactive").copied(),
                &meminfo.status,
                now_ms,
            ),
            dirty_bytes: optional_from_source(
                meminfo.fields.get("Dirty").copied(),
                &meminfo.status,
                now_ms,
            ),
            writeback_bytes: optional_from_source(
                meminfo.fields.get("Writeback").copied(),
                &meminfo.status,
                now_ms,
            ),
            free_bytes: optional_from_source(
                meminfo.fields.get("MemFree").copied(),
                &meminfo.status,
                now_ms,
            ),
            reclaimable_bytes: optional_from_source(
                meminfo.fields.get("SReclaimable").copied(),
                &meminfo.status,
                now_ms,
            ),
            // OpenZFS publishes its ARC size as an optional `Zfs:` line.
            // Absent on non-ZFS hosts, it must stay a typed absence rather
            // than a failure; a malformed value is dropped by the parser.
            zfs_arc_bytes: optional_from_source(
                meminfo.fields.get("Zfs").copied(),
                &meminfo.status,
                now_ms,
            ),
            // Windows kernel pool accounting has no Linux provider source.
            paged_pool_bytes: OptionalObservation::unavailable(FailureKind::Unsupported),
            nonpaged_pool_bytes: OptionalObservation::unavailable(FailureKind::Unsupported),
        },
        // Linux `MemTotal - MemAvailable` is memory currently in use, not
        // firmware/device-reserved capacity. No exact provider is wired.
        hardware_reserved_bytes: OptionalObservation::unavailable(FailureKind::Unsupported),
        modules: module_and_compression.0,
        virtual_memory_commit: VirtualMemoryCommitObservations {
            committed_bytes: optional_from_source(
                meminfo.fields.get("Committed_AS").copied(),
                &meminfo.status,
                now_ms,
            ),
            limit_bytes: optional_from_source(
                meminfo.fields.get("CommitLimit").copied(),
                &meminfo.status,
                now_ms,
            ),
        },
        compression: module_and_compression.1,
    };
    let memory = MemoryMetrics::from_observations(scalar_observations, optional_observations);

    CompositeSourceSnapshot::new(
        memory,
        vec![
            sysinfo_status,
            meminfo.status,
            dmi.status,
            compressed_swap.status,
        ],
    )
}
#[cfg(test)]
#[path = "../../../tests/headless/engine/collector/compute.rs"]
mod tests;
