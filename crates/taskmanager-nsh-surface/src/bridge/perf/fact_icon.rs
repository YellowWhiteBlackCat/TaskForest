//! The one registry that binds a performance fact to its semantic glyph.
//!
//! A reading row's icon is a scan anchor, not decoration: the reader finds
//! the temperature, the clock or the disk by shape before reading the word.
//! The mapping therefore lives in ONE table keyed by the stable fact key
//! the producers already use, so a renderer never guesses a glyph from a
//! label string and two frontends never draw different marks for the same
//! fact.
//!
//! The table is a *registry*, not a switch inside the renderer: the icon is
//! resolved here, at the owner of the fact vocabulary, and travels with the
//! row as typed data.
//!
//! A fact with no entry wears no glyph. That is deliberate: an audit note or
//! a bare presence flag has no distinguishing shape, and a borrowed glyph
//! would lie about what the row is.

use taskmanager_shell::viewmodel::StatRow;
use taskmanager_ui_contract::{FactTone, IconId};

/// The semantic glyph and its scan tone for one fact key.
///
/// The glyph marks the reading and the tint marks its DEVICE FAMILY, so a
/// reader finds the memory numbers by color as well as by shape. Both
/// travel with the row as typed data: a renderer never re-derives either.
#[must_use]
pub fn fact_icon(key: &str) -> Option<(IconId, FactTone)> {
    Some(match key {
        // Load, time and rate.
        "common.utilization"
        | "common.load"
        | "common.up_time"
        | "common.max"
        | "common.avg"
        | "cpu.package_power"
        | "cpu.power_limits"
        | "cpu.power_preference"
        | "common.power" => (IconId::Performance, FactTone::Load),
        // The processor: clocks, cores and its own topology.
        "common.speed"
        | "common.clock"
        | "cpu.base_speed"
        | "cpu.boost"
        | "cpu.boost_max"
        | "cpu.multiplier"
        | "cpu.frequency_bogomips"
        | "common.cores"
        | "common.sockets"
        | "cpu.topology"
        | "cpu.idle_states"
        | "cpu.interrupts"
        | "cpu.msr_readouts"
        | "cpu.msr_readouts_none"
        | "cpu.logical_processors"
        | "common.l1_data_cache"
        | "common.l1_instruction_cache"
        | "common.l2_cache"
        | "common.l3_cache" => (IconId::Cpu, FactTone::Cpu),
        // Heat and throttling.
        "common.temperature"
        | "cpu.thermal_status"
        | "cpu.thermal_throttle"
        | "disk.critical_temp"
        | "disk.temperature_sensor" => (IconId::Alert, FactTone::Health),
        // Work in flight.
        "common.threads" | "cpu.processes" => (IconId::Process, FactTone::Process),
        // Memory.
        "common.memory" | "mem.used" | "mem.total" | "mem.in_use" | "mem.available"
        | "mem.cached" | "mem.buffers" | "mem.swap" | "mem.dirty" | "mem.writeback"
        | "mem.committed" | "mem.nonpaged_pool" | "mem.paged_pool" | "mem.zswap"
        | "mem.zfs_arc" | "mem.zram_ram_used" | "mem.zram_swap" | "mem.usage_rate"
        | "mem.swap_in_rate" | "mem.swap_out_rate" => (IconId::Memory, FactTone::Memory),
        // Shared memory and IPC.
        "mem.shm_segments"
        | "mem.shm_attached"
        | "mem.shm_audit"
        | "mem.shm_cross_audit"
        | "mem.shm_pid"
        | "mem.posix_shm_segments"
        | "mem.msg_queues"
        | "mem.msg_posix"
        | "mem.semaphores"
        | "mem.orphan_ipc"
        | "mem.ipc_saturation"
        | "mem.fd_pool"
        | "mem.file_locks"
        | "mem.compaction_stall"
        | "mem.compression_ratio"
        | "mem.thp_fault_alloc"
        | "mem.oom_risk"
        | "mem.msg_max_bytes"
        | "mem.msg_max_msg_bytes"
        | "mem.msg_max_queues"
        | "mem.slots" => (IconId::Process, FactTone::Process),
        // Storage.
        "common.disk"
        | "disk.read"
        | "disk.write"
        | "disk.iops"
        | "disk.active_time"
        | "disk.response"
        | "disk.queue_depth"
        | "disk.service_time"
        | "disk.capacity"
        | "disk.free"
        | "disk.partitions"
        | "disk.serial"
        | "disk.model"
        | "disk.revision"
        | "disk.removable"
        | "disk.filesystem"
        | "common.type"
        | "disk.discard"
        | "disk.discard_granularity"
        | "disk.merged_requests"
        | "disk.power_on"
        | "disk.power_on_hours"
        | "disk.power_on_format"
        | "disk.smart_health"
        | "disk.smart_status"
        | "disk.available_spare"
        | "disk.spare_warning_clause"
        | "disk.endurance_used"
        | "disk.exceeded_rated_life"
        | "disk.unsafe_shutdowns"
        | "disk.usage_dirs"
        | "disk.usage_files"
        | "disk.usage_idle"
        | "disk.usage_cancelled"
        | "disk.usage_capped"
        | "disk.usage_completed"
        | "disk.usage_failed" => (IconId::Disk, FactTone::Disk),
        // Networking.
        "common.network"
        | "net.rx_rate"
        | "net.tx_rate"
        | "net.receive"
        | "net.send"
        | "net.total_received"
        | "net.total_sent"
        | "net.tx_queue"
        | "net.collisions"
        | "net.errors"
        | "net.dropped"
        | "net.listening_ports"
        | "net.port_conflict"
        | "net.ipv4"
        | "net.ipv6"
        | "net.mac"
        | "net.master"
        | "net.mtu"
        | "net.bssid"
        | "net.channel"
        | "net.channel_width"
        | "net.connection"
        | "net.frequency"
        | "net.link"
        | "net.peer"
        | "net.protocol"
        | "net.wireless_details"
        | "common.signal"
        | "common.adapter" => (IconId::Network, FactTone::Network),
        // The graphics device and its clocks.
        "common.gpu"
        | "gpu.utilization"
        | "gpu.vram"
        | "gpu.vram_used"
        | "gpu.vram_total"
        | "gpu.dedicated_vram"
        | "gpu.shared_vram"
        | "gpu.memory_clock"
        | "gpu.core_clock"
        | "gpu.max_clock"
        | "gpu.pci_slot"
        | "gpu.marketing_name"
        | "gpu.opengl_version"
        | "gpu.vulkan_version"
        | "gpu.mesa_version"
        | "gpu.driver_version"
        | "gpu.vbios_version"
        | "gpu.memory_bus_width"
        | "gpu.memory_bandwidth"
        | "gpu.display_output"
        | "gpu.engines"
        | "gpu.engines_none_reported"
        | "gpu.clients" => (IconId::Gpu, FactTone::Gpu),
        // Fan and thermal control.
        "common.fan" | "fan.rpm" | "fan.pwm" => (IconId::Gpu, FactTone::Gpu),
        // Health, status and driver facts.
        "device.status"
        | "common.battery"
        | "battery.status"
        | "battery.capacity"
        | "battery.health"
        | "battery.power"
        | "battery.voltage"
        | "battery.cycles"
        | "battery.technology"
        | "battery.manufacturer"
        | "battery.time_to_empty"
        | "battery.time_to_full" => (IconId::Health, FactTone::Health),
        "common.driver" | "cpu.cpufreq_driver" | "cpu.cpufreq_governor" => {
            (IconId::Settings, FactTone::Settings)
        }
        "common.virtualization"
        | "cpu.numa_hit_ratio"
        | "cpu.numa_local_memory"
        | "cpu.numa_thrashing"
        | "mem.hardware_reserved" => (IconId::Properties, FactTone::Settings),
        "gpu.power_limit" | "gpu.queue_depth" | "gpu.idle_residency" | "gpu.throttling"
        | "gpu.resets" | "gpu.links" => (IconId::Performance, FactTone::Load),
        _ => return None,
    })
}

/// A live reading row whose glyph the registry resolves from its fact key.
///
/// The producer states the key once; the registry owns the glyph, so the
/// icon and the label can never drift apart and no renderer invents a mark.
#[must_use]
pub fn fact_row(key: &str, label: impl Into<String>, value: Option<String>) -> StatRow {
    let mut row = StatRow::text(label, value);
    if let Some((icon, tone)) = fact_icon(key) {
        row = row.with_icon(icon, tone);
    }
    row
}

/// A static fact row whose glyph the registry resolves from its fact key.
#[must_use]
pub fn spec_row(key: &str, label: impl Into<String>, value: Option<String>) -> StatRow {
    let mut row = StatRow::spec(label, value);
    if let Some((icon, tone)) = fact_icon(key) {
        row = row.with_icon(icon, tone);
    }
    row
}

/// A used/total pair row whose glyph the registry resolves from its key.
#[must_use]
pub fn pair_row(key: &str, label: impl Into<String>, value: Option<String>) -> StatRow {
    let mut row = StatRow::pair(label, value);
    if let Some((icon, tone)) = fact_icon(key) {
        row = row.with_icon(icon, tone);
    }
    row
}

#[cfg(test)]
#[path = "../../../tests/headless/perf_fact_icon.rs"]
mod tests;
