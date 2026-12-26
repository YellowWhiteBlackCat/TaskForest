//! Deterministic system and hardware snapshot fixtures.

use taskforest_core::core::device_state::DeviceState;
use taskforest_core::core::hardware::HardwareInfo;
use taskforest_core::core::identity::DeviceGeneration;
use taskforest_core::core::metrics::{
    CpuIdleState, CpuInterruptSnapshot, CpuMetrics, CpuPackageMetrics, CpuPerformancePolicy,
    CpuScalarObservations, CpuSoftirqSnapshot, GpuClientProcess, GpuGraphicsApi, GpuLinkReadout,
    GpuMetrics, GpuResetReadout, GpuScalarObservations, ListeningSocket,
    MemoryCompositionObservations, MemoryCompressionObservations, MemoryMetrics,
    MemoryModuleObservations, MemoryOptionalObservations, MemoryScalarObservations,
    OptionalObservation, PosixShmSegment, ScalarObservation, ScalarObservationGroup,
    SharedMemoryCrossAudit, SharedMemoryCrossReference, SharedMemoryMappingKind, SoftirqVector,
    SystemLoadAverage, SystemSnapshot, SysvShmSegment, VirtualMemoryCommitObservations,
};
use taskforest_core::core::power::{
    SleepInhibitAudit, SleepInhibitor, SleepInhibitorMode, sleep_inhibit_audit,
};
use taskforest_core::core::process_telemetry::{ConnectionAddressFamily, ConnectionTransport};

use super::cpu_topology::{
    core_usage_seed, cpu_types_seed, demo_cpu_topology, per_core_frequency_seed,
    per_core_temperature_seed,
};
use super::dynamic;

const GIB: u64 = 1024 * 1024 * 1024;

use taskforest_core::core::units::BYTES_PER_MIB;

pub(super) fn snapshot() -> SystemSnapshot {
    let mut cpu = CpuMetrics::from_observations(CpuScalarObservations {
        global_usage_pct: ScalarObservation::available(37.4, 1_785_292_800_000),
        core_usage_group: ScalarObservationGroup::available(core_usage_seed(), 1_785_292_800_000),
        per_core_frequency_group: ScalarObservationGroup::available(
            per_core_frequency_seed(),
            1_785_292_800_000,
        ),
        per_core_temperature_group: ScalarObservationGroup::available(
            per_core_temperature_seed(),
            1_785_292_800_000,
        ),
        frequency_mhz: ScalarObservation::available(3_284, 1_785_292_800_000),
        temperature_c: ScalarObservation::available(54.0, 1_785_292_800_000),
        ..Default::default()
    });
    cpu.brand = Some("Intel(R) Core(TM) Ultra 7 358H".into());
    cpu.physical_cores = Some(demo_cpu_topology().physical_cores());
    cpu.logical_cores = Some(demo_cpu_topology().logical_cores());
    cpu.performance_policy = CpuPerformancePolicy {
        frequency_implementation: Some("intel_pstate".into()),
        active_policy: Some("powersave".into()),
        energy_preference: Some("balance_performance".into()),
        boost_enabled: Some(true),
        boost_max_frequency_mhz: Some(4_800),
        power_limit_1_w: Some(89.0),
        power_limit_2_w: Some(95.0),
        power_time_window_ms: Some(55_000),
    };
    cpu.packages = vec![CpuPackageMetrics {
        package_id: 0,
        numa_node_id: Some(0),
        numa_node_ids: vec![0],
        logical_core_ids: (0..cpu.logical_cores.unwrap_or_default()).collect(),
        chiplet_ids: vec![0],
        smt_threads_per_core: Some(2),
        smt_sibling_groups: vec![(0..2).collect()],
        physical_core_count: cpu.physical_cores,
        local_memory_bytes: Some(32 * GIB),
        numa_hit_ratio_pct: Some(99.8),
        is_throttled: Some(false),
        package_throttle_count: Some(0),
        core_throttle_count: Some(0),
        thermal_margin_c: Some(46.0),
        temperature_c: Some(54.0),
        power_w: Some(18.8),
        frequency_mhz: Some(3_284),
    }];
    cpu.idle_states = vec![
        CpuIdleState {
            name: "C1".into(),
            description: Some("C1-HLT".into()),
            residency_us: Some(611_700_000),
            residency_pct: Some(12.5),
            usage_count: Some(611_700),
            latency_us: Some(1),
            disabled: Some(false),
        },
        CpuIdleState {
            name: "C10".into(),
            description: Some("深度空闲".into()),
            residency_us: Some(4_300_000_000),
            residency_pct: Some(82.5),
            usage_count: Some(4_300_000),
            latency_us: Some(200),
            disabled: Some(false),
        },
    ];
    cpu.interrupts = Some(CpuInterruptSnapshot {
        total: Some(2_350_000),
        per_logical_cpu: (0..cpu.logical_cores.unwrap_or_default())
            .map(|index| 80_000 + u64::from((index % 4) as u8) * 10_000)
            .collect(),
    });
    let logical = cpu.logical_cores.unwrap_or_default();
    cpu.softirqs = Some(CpuSoftirqSnapshot {
        per_kind: vec![
            SoftirqVector {
                kind: "TIMER".into(),
                per_logical_cpu: (0..logical)
                    .map(|index| 20_000 + u64::from((index % 3) as u8) * 5_000)
                    .collect(),
            },
            SoftirqVector {
                kind: "NET_RX".into(),
                per_logical_cpu: (0..logical)
                    .map(|index| if index == 2 { 1_500_000 } else { 5_000 })
                    .collect(),
            },
        ],
    });
    SystemSnapshot {
        timestamp_ms: 1_785_292_800_000,
        cpu,
        memory: MemoryMetrics::from_observations(
            MemoryScalarObservations {
                total_bytes: ScalarObservation::available(32 * GIB, 1_785_292_800_000),
                used_bytes: ScalarObservation::available(
                    12 * GIB + 640 * BYTES_PER_MIB,
                    1_785_292_800_000,
                ),
                available_bytes: ScalarObservation::available(
                    19 * GIB + 384 * BYTES_PER_MIB,
                    1_785_292_800_000,
                ),
                swap_total_bytes: ScalarObservation::available(8 * GIB, 1_785_292_800_000),
                swap_used_bytes: ScalarObservation::available(
                    620 * BYTES_PER_MIB,
                    1_785_292_800_000,
                ),
                used_rate_mib_per_sec: ScalarObservation::available(180.2, 1_785_292_800_000),
                ..Default::default()
            },
            MemoryOptionalObservations {
                composition: MemoryCompositionObservations {
                    cached_bytes: OptionalObservation::present(7 * GIB, 1_785_292_800_000),
                    buffers_bytes: OptionalObservation::present(
                        24 * BYTES_PER_MIB,
                        1_785_292_800_000,
                    ),
                    dirty_bytes: OptionalObservation::present(
                        96 * BYTES_PER_MIB,
                        1_785_292_800_000,
                    ),
                    writeback_bytes: OptionalObservation::present(
                        12 * BYTES_PER_MIB,
                        1_785_292_800_000,
                    ),
                    paged_pool_bytes: OptionalObservation::present(
                        640 * BYTES_PER_MIB,
                        1_785_292_800_000,
                    ),
                    nonpaged_pool_bytes: OptionalObservation::present(
                        128 * BYTES_PER_MIB,
                        1_785_292_800_000,
                    ),
                    free_bytes: OptionalObservation::present(
                        12 * GIB + 384 * BYTES_PER_MIB,
                        1_785_292_800_000,
                    ),
                    ..Default::default()
                },
                hardware_reserved_bytes: OptionalObservation::present(
                    128 * BYTES_PER_MIB,
                    1_785_292_800_000,
                ),
                modules: MemoryModuleObservations {
                    speed_mhz: OptionalObservation::present(5600, 1_785_292_800_000),
                    slots_used: OptionalObservation::present(2, 1_785_292_800_000),
                    slots_total: OptionalObservation::present(2, 1_785_292_800_000),
                    module_type: OptionalObservation::present("DDR5".into(), 1_785_292_800_000),
                    form_factor: OptionalObservation::present("SODIMM".into(), 1_785_292_800_000),
                    ..Default::default()
                },
                virtual_memory_commit: VirtualMemoryCommitObservations {
                    committed_bytes: OptionalObservation::present(
                        18 * GIB + 800 * BYTES_PER_MIB,
                        1_785_292_800_000,
                    ),
                    limit_bytes: OptionalObservation::present(78 * GIB, 1_785_292_800_000),
                },
                compression: MemoryCompressionObservations {
                    compressed_swap_used_bytes: OptionalObservation::present(
                        8 * GIB + 600 * BYTES_PER_MIB,
                        1_785_292_800_000,
                    ),
                    compressed_swap_capacity_bytes: OptionalObservation::present(
                        30 * GIB + 900 * BYTES_PER_MIB,
                        1_785_292_800_000,
                    ),
                    compressed_swap_original_bytes: OptionalObservation::present(
                        8 * GIB,
                        1_785_292_800_000,
                    ),
                    compressed_swap_compressed_bytes: OptionalObservation::present(
                        2 * GIB,
                        1_785_292_800_000,
                    ),
                    compressed_swap_memory_used_bytes: OptionalObservation::present(
                        2 * GIB,
                        1_785_292_800_000,
                    ),
                    compressed_swap_cache_enabled: OptionalObservation::present(
                        false,
                        1_785_292_800_000,
                    ),
                    compressed_memory_used_bytes: OptionalObservation::default(),
                },
            },
        ),
        disks: dynamic::disks(),
        networks: dynamic::networks(),
        gpu: vec![{
            let mut gpu = GpuMetrics::new("gpu:demo:xe", "Intel Graphics (xe)");
            gpu.device_state = DeviceState::healthy(1_785_292_800_000);
            gpu.driver = Some("xe".into());
            gpu.vbios_version = Some("101.0.0.0".into());
            gpu.graphics_api = Some(GpuGraphicsApi {
                opengl_version: Some("4.6".into()),
                vulkan_version: Some("1.4.304".into()),
                mesa_version: Some("25.1.4".into()),
            });
            gpu.device_generation = DeviceGeneration::new(1);
            gpu.apply_scalar_observations(GpuScalarObservations {
                utilization_pct: ScalarObservation::available(18.0, 1_785_292_800_000),
                idle_residency_pct: ScalarObservation::available(78.0, 1_785_292_800_000),
                temperature_c: ScalarObservation::available(48.0, 1_785_292_800_000),
                frequency_mhz: ScalarObservation::available(900, 1_785_292_800_000),
                ..Default::default()
            });
            gpu
        }],
        telemetry_sources: Vec::new(),
        provider_states: Vec::new(),
        device_lifecycles: Default::default(),
        uptime_secs: 6 * 3600 + 42 * 60,
        processes: 347,
        threads: Some(2_816),
        pressure: None,
        load_average: SystemLoadAverage::from_raw(2.4, 1.8, 1.2, 8),
        listening_sockets: vec![
            ListeningSocket {
                transport: ConnectionTransport::Tcp,
                family: ConnectionAddressFamily::Ipv4,
                local: std::net::SocketAddr::from(([0, 0, 0, 0], 8080)).into(),
                pid: Some(4242),
                process_name: Some("telemetry-main".into()),
            },
            ListeningSocket {
                transport: ConnectionTransport::Tcp,
                family: ConnectionAddressFamily::Ipv4,
                local: std::net::SocketAddr::from(([0, 0, 0, 0], 8080)).into(),
                pid: Some(7777),
                process_name: Some("other-daemon".into()),
            },
            ListeningSocket {
                transport: ConnectionTransport::Udp,
                family: ConnectionAddressFamily::Ipv4,
                local: std::net::SocketAddr::from(([0, 0, 0, 0], 5353)).into(),
                pid: None,
                process_name: None,
            },
        ],
        sysv_shm_segments: vec![
            SysvShmSegment {
                id: 327_681,
                key: 0x1234,
                perms: 0o600,
                size_bytes: 4 * 1024 * 1024,
                creator_pid: Some(4242),
                last_pid: Some(4242),
                attached_count: 2,
            },
            SysvShmSegment {
                id: 327_682,
                key: 0,
                perms: 0o644,
                size_bytes: 1024 * 1024,
                creator_pid: None,
                last_pid: Some(7777),
                attached_count: 0,
            },
        ],
        posix_shm_segments: vec![
            PosixShmSegment {
                name: "metrics-ring".into(),
                perms: 0o666,
                size_bytes: 2 * 1024 * 1024,
            },
            PosixShmSegment {
                name: "private-cache".into(),
                perms: 0o600,
                size_bytes: 512 * 1024,
            },
        ],
        gpu_clients: vec![
            GpuClientProcess {
                pid: 4242,
                process_name: Some("telemetry-main".into()),
                device: Some("/dev/dri/renderD128".into()),
                client_id: Some("7".into()),
                memory_bytes: Some(256 * 1024 * 1024),
            },
            GpuClientProcess {
                pid: 7777,
                process_name: Some("other-daemon".into()),
                device: Some("/dev/dri/renderD128".into()),
                client_id: None,
                memory_bytes: None,
            },
        ],
        gpu_resets: vec![
            GpuResetReadout {
                device: "card0".into(),
                source: "reset_count".into(),
                count: 2,
            },
            GpuResetReadout {
                device: "card0".into(),
                source: "gpu_reset_count".into(),
                count: 2,
            },
        ],
        gpu_links: vec![
            GpuLinkReadout {
                device: "card0".into(),
                link_speed: Some("16.0 GT/s PCIe".into()),
                link_width: Some("x16".into()),
                max_link_speed: Some("16.0 GT/s PCIe".into()),
                max_link_width: Some("x16".into()),
            },
            GpuLinkReadout {
                device: "card1".into(),
                link_speed: None,
                link_width: Some("x8".into()),
                max_link_speed: Some("8.0 GT/s PCIe".into()),
                max_link_width: Some("x16".into()),
            },
        ],
        fd_pool: Some(taskforest_core::core::metrics::FdPoolReadout {
            allocated: 18_432,
            unused: 128,
            max: 1_048_576,
        }),
        disk_discards: vec![
            taskforest_core::core::metrics::DiskDiscardReadout {
                device: "nvme0n1".into(),
                granularity_bytes: 512,
                max_bytes: 2_199_023_255_040,
            },
            taskforest_core::core::metrics::DiskDiscardReadout {
                device: "sdb".into(),
                granularity_bytes: 0,
                max_bytes: 0,
            },
        ],
        msg_queues: taskforest_core::core::metrics::MessageQueueInventory {
            sysv: vec![
                taskforest_core::core::metrics::SysvMessageQueue {
                    key: 0x5a5a_0001,
                    id: 917_504,
                    perms: 0o600,
                    bytes: 512,
                    depth: 2,
                    last_sender_pid: Some(4242),
                    last_receiver_pid: None,
                    creator_uid: 1000,
                },
                taskforest_core::core::metrics::SysvMessageQueue {
                    key: 0,
                    id: 983_040,
                    perms: 0o644,
                    bytes: 0,
                    depth: 0,
                    last_sender_pid: None,
                    last_receiver_pid: None,
                    creator_uid: 0,
                },
            ],
            posix_names: vec!["telemetry-events".into()],
            max_queues: Some(32_000),
            max_bytes: Some(16_384),
            max_msg_bytes: Some(8192),
        },
        semaphores: taskforest_core::core::metrics::SemaphoreInventory {
            sysv: vec![taskforest_core::core::metrics::SysvSemaphoreSet {
                key: 0x5a5a_0010,
                id: 917_504,
                perms: 0o600,
                count: 3,
                creator_uid: 1000,
            }],
            posix_names: vec!["telemetry-lock".into()],
            posix_consumers: Some(Vec::new()),
        },
        file_locks: vec![
            taskforest_core::core::metrics::FileLockReadout {
                lock_type: "POSIX".into(),
                lock_class: "ADVISORY".into(),
                mode: "WRITE".into(),
                pid: 4242,
                device_inode: "00:23:20391520".into(),
                start: 0,
                end: None,
            },
            taskforest_core::core::metrics::FileLockReadout {
                lock_type: "FLOCK".into(),
                lock_class: "ADVISORY".into(),
                mode: "READ".into(),
                pid: 7777,
                device_inode: "00:2a:1048576".into(),
                start: 4096,
                end: Some(8191),
            },
        ],
        shared_memory_cross_audit: shared_memory_cross_audit_seed(),
        sleep_inhibitors: Some(sleep_inhibit_seed()),
        usb_runtime_pm: Some(usb_runtime_pm_seed()),
        display_backlights: Some(display_backlight_seed()),
    }
}

fn display_backlight_seed() -> taskforest_core::core::power::DisplayBacklightAudit {
    use taskforest_core::core::power::{DisplayBacklightReading, display_backlight_audit};
    display_backlight_audit(vec![DisplayBacklightReading {
        device: "intel_backlight".into(),
        connector: Some("eDP-1".into()),
        brightness: 171,
        actual_brightness: Some(171),
        max_brightness: 496,
        bl_power: Some(0),
        backlight_type: Some("raw".into()),
        scale: Some("unknown".into()),
    }])
}

fn usb_runtime_pm_seed() -> taskforest_core::core::power::UsbRuntimePmAudit {
    use taskforest_core::core::power::{
        UsbRuntimePmControl, UsbRuntimePmDevice, UsbRuntimePmStatus, usb_runtime_pm_audit,
    };
    let device = |bus_id: &str,
                  vendor_id: &str,
                  product_id: &str,
                  product: &str,
                  control,
                  status,
                  delay_ms: i64| UsbRuntimePmDevice {
        bus_id: bus_id.into(),
        vendor_id: Some(vendor_id.into()),
        product_id: Some(product_id.into()),
        product: Some(product.into()),
        manufacturer: Some("fixture".into()),
        control,
        runtime_status: status,
        autosuspend_delay_ms: Some(delay_ms),
    };
    usb_runtime_pm_audit(vec![
        device(
            "3-7",
            "3151",
            "5006",
            "Wireless Keyboard",
            UsbRuntimePmControl::On,
            UsbRuntimePmStatus::Active,
            2000,
        ),
        device(
            "3-8",
            "3837",
            "1018",
            "Wireless Mouse",
            UsbRuntimePmControl::On,
            UsbRuntimePmStatus::Active,
            2000,
        ),
        device(
            "3-4",
            "27c6",
            "659a",
            "Fingerprint Reader",
            UsbRuntimePmControl::Auto,
            UsbRuntimePmStatus::Suspended,
            2000,
        ),
        device(
            "3-5",
            "30c9",
            "011a",
            "Integrated Camera",
            UsbRuntimePmControl::Auto,
            UsbRuntimePmStatus::Suspended,
            2000,
        ),
    ])
}

fn sleep_inhibit_seed() -> SleepInhibitAudit {
    sleep_inhibit_audit(vec![
        SleepInhibitor {
            what: "sleep".into(),
            who: "OpenCode".into(),
            why: "Active session".into(),
            mode: SleepInhibitorMode::Block,
            uid: 1000,
            pid: 1_161_662,
        },
        SleepInhibitor {
            what: "sleep".into(),
            who: "NetworkManager".into(),
            why: "Turn off networks".into(),
            mode: SleepInhibitorMode::Delay,
            uid: 0,
            pid: 1295,
        },
        SleepInhibitor {
            what: "shutdown".into(),
            who: "Chromium".into(),
            why: "Saving browser state".into(),
            mode: SleepInhibitorMode::Delay,
            uid: 1000,
            pid: 2_195_538,
        },
    ])
}

fn shared_memory_cross_audit_seed() -> SharedMemoryCrossAudit {
    SharedMemoryCrossAudit {
        segments: vec![
            SharedMemoryCrossReference {
                kind: SharedMemoryMappingKind::Memfd,
                name: "telemetry-ring".into(),
                inode: 640_778,
                pids: vec![4242, 4300, 5100],
                mapping_count: 4,
                mapped_bytes: 12 * 1024 * 1024,
            },
            SharedMemoryCrossReference {
                kind: SharedMemoryMappingKind::Sysv,
                name: "00001234".into(),
                inode: 327_681,
                pids: vec![4242, 7777],
                mapping_count: 2,
                mapped_bytes: 8 * 1024 * 1024,
            },
            SharedMemoryCrossReference {
                kind: SharedMemoryMappingKind::Posix,
                name: "metrics-ring".into(),
                inode: 900_001,
                pids: vec![4242, 4300],
                mapping_count: 2,
                mapped_bytes: 4 * 1024 * 1024,
            },
            SharedMemoryCrossReference {
                kind: SharedMemoryMappingKind::Posix,
                name: "private-cache".into(),
                inode: 900_002,
                pids: vec![4242],
                mapping_count: 1,
                mapped_bytes: 512 * 1024,
            },
        ],
        truncated_count: 0,
    }
}

pub(super) fn hardware() -> HardwareInfo {
    HardwareInfo {
        os_name: Some("Linux".into()),
        os_version: Some("Arch Linux".into()),
        kernel_version: Some("6.18.7-arch1-1".into()),
        hostname: Some("taskforest-workstation".into()),
        cpu_brand: Some("Intel(R) Core(TM) Ultra 7 358H".into()),
        cpu_types: cpu_types_seed(),
        cpu_cores: Some(demo_cpu_topology().logical_cores()),
        sockets: Some(1),
        total_memory_mb: Some(32 * 1024),
        architecture: Some(std::env::consts::ARCH.into()),
        motherboard_vendor: Some("LENOVO".into()),
        motherboard_model: Some("21L6000CSC".into()),
        firmware_release_date: Some("2025-06-11".into()),
        secure_boot: Some(true),
        displays: vec![taskforest_core::core::hardware::DisplayInfo {
            connector: "eDP-1".into(),
            manufacturer: Some("BOE".into()),
            model: Some("0x0C9A".into()),
            width_px: Some(2880),
            height_px: Some(1800),
            refresh_hz: Some(60.0),
            hdr_supported: Some(true),
            ..Default::default()
        }],
        ..Default::default()
    }
}
