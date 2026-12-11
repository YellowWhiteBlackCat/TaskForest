//! Behavior tests for the Bevy selected-process details projection.

use taskforest_core::core::metrics::ScalarObservation;
use taskforest_core::core::process::ProcessItem;
use taskmanager_application::i18n::t;
use taskmanager_application::process_details_vm::ProcessDetailsField;

use taskmanager_shell::{ShellApp, fixture};

use super::projection;
use taskforest_core::core::process_telemetry::ConnectionState;
use taskmanager_shell::presentation::MISSING_VALUE;

fn shell_with(mut process: ProcessItem) -> ShellApp {
    let mut scalars = *process.scalar_observations();
    scalars.cpu_percentage = ScalarObservation::available(17.5, 1);
    scalars.memory_bytes = ScalarObservation::available(256 * 1024 * 1024, 1);
    scalars.threads = ScalarObservation::available(6, 1);
    process.apply_scalar_observations(scalars);
    let mut shell = ShellApp::new();
    fixture::edit_processes(&mut shell, |processes| *processes = Some(vec![process]));
    shell
}

#[test]
fn selected_projection_uses_the_shared_vm_and_keeps_insights_typed() {
    let shell = shell_with(ProcessItem::new(42, "worker"));
    let view = projection(&shell);

    assert_eq!(
        view.selected,
        Some(super::ProcessDetailsSelection {
            identity: None,
            pid: 42,
            name: "worker".to_owned(),
        })
    );
    let value = |field: ProcessDetailsField| {
        view.overview
            .iter()
            .find(|row| row.label == t(field_label(field)))
            .map(|row| row.value.as_str())
    };
    assert_eq!(value(ProcessDetailsField::Cpu), Some("17.5%"));
    assert_eq!(value(ProcessDetailsField::Memory), Some("256.0 MiB"));
    assert_eq!(value(ProcessDetailsField::Threads), Some("6"));
    assert_eq!(view.insights.len(), 7);
    assert!(
        view.insights
            .iter()
            .all(|card| card.value == t("proc_insights.collecting")),
        "no process-insights projection means collecting, never fabricated zeros"
    );
}

#[test]
fn empty_process_projection_is_an_explicit_unselected_state() {
    let view = projection(&ShellApp::new());
    assert_eq!(view.selected, None);
    assert!(view.overview.is_empty());
    assert!(view.insights.is_empty());
}

/// The narrowed `memory.breakdown-rss-pss` definition, clause by clause: one
/// typed observation family folds into the details overview's resident (RSS),
/// proportional (PSS), private/unique (USS), and derived-shared
/// (`RSS - USS`) rows, and a never-observed private facet leaves the derived
/// share absent (the shared dash), never a fabricated `0 B`.
#[test]
fn memory_breakdown_rows_render_every_narrowed_facet() {
    let mut process = ProcessItem::new(42, "worker");
    let mut scalars = *process.scalar_observations();
    scalars.memory_pss_bytes = ScalarObservation::available(128 * 1024 * 1024, 1);
    scalars.memory_uss_bytes = ScalarObservation::available(64 * 1024 * 1024, 1);
    process.apply_scalar_observations(scalars);
    let view = projection(&shell_with(process));
    let value = |key: &'static str| {
        view.overview
            .iter()
            .find(|row| row.label == t(key))
            .map(|row| row.value.as_str())
    };
    assert_eq!(
        value("common.memory"),
        Some("256.0 MiB"),
        "the resident (RSS) facet must paint its observed value"
    );
    assert_eq!(value("proc.pss"), Some("128.0 MiB"));
    assert_eq!(value("proc.uss"), Some("64.0 MiB"));
    assert_eq!(
        value("proc.shared"),
        Some("192.0 MiB"),
        "the derived-shared facet is RSS - USS"
    );

    // The same fold with the private facet never observed: the derived share
    // stays missing and must not read as a fabricated `0 B`.
    let mut cold = ProcessItem::new(43, "cold");
    let mut scalars = *cold.scalar_observations();
    scalars.memory_pss_bytes = ScalarObservation::available(128 * 1024 * 1024, 1);
    cold.apply_scalar_observations(scalars);
    let cold_view = projection(&shell_with(cold));
    let cold_shared = cold_view
        .overview
        .iter()
        .find(|row| row.label == t("proc.shared"))
        .expect("the overview carries the derived-shared row");
    assert_eq!(cold_shared.value, MISSING_VALUE);
    assert_ne!(cold_shared.value, "0 B");
}

fn field_label(field: ProcessDetailsField) -> &'static str {
    match field {
        ProcessDetailsField::Cpu => "common.cpu",
        ProcessDetailsField::Memory => "common.memory",
        ProcessDetailsField::Threads => "common.threads",
        _ => unreachable!("test only looks up the three scalar rows above"),
    }
}

#[test]
fn resources_summary_empty_keeps_honest_gap() {
    use taskforest_core::core::process_telemetry::ProcessResourceSnapshot;
    let snapshot = ProcessResourceSnapshot::default();
    assert_eq!(super::resources_summary(&snapshot), MISSING_VALUE);
}

#[test]
fn resources_summary_exposes_memory_cpu_pids_and_cgroup_locator() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::identity::ProviderId;
    use taskforest_core::core::process_telemetry::ResourceObservation;
    use taskforest_core::core::process_telemetry::{
        LimitValue, ProcessResourceObservations, ProcessResourceSnapshot, ResourceGroupMembership,
    };

    let now_ms = 1000;
    let snapshot = ProcessResourceSnapshot::from_observations(
        DeviceState::healthy(now_ms),
        ProcessResourceObservations {
            resource_groups: ResourceObservation::current(
                vec![ResourceGroupMembership {
                    provider: ProviderId::borrowed("cgroup.test"),
                    native_hierarchy_id: Some(0),
                    capabilities: Vec::new(),
                    native_locator: "/system.slice/worker.scope".into(),
                }],
                now_ms,
            ),
            memory_usage_bytes: ResourceObservation::current(256 * 1024 * 1024, now_ms),
            memory_limit: ResourceObservation::current(
                LimitValue::Value(1024 * 1024 * 1024),
                now_ms,
            ),
            cpu_time_quota_micros: ResourceObservation::current(LimitValue::Value(150_000), now_ms),
            cpu_time_period_micros: ResourceObservation::current(100_000, now_ms),
            process_count: ResourceObservation::current(7, now_ms),
            process_limit: ResourceObservation::current(LimitValue::Value(64), now_ms),
            ..ProcessResourceObservations::default()
        },
        Vec::new(),
    );

    let summary = super::resources_summary(&snapshot);
    let expected = format!(
        "256.0 MiB / 1.0 GiB (25%) · CPU 150% · 7 / 64 {} (11%) · /system.slice/worker.scope",
        t("proc_insights.pids")
    );
    assert_eq!(summary, expected);
}

#[test]
fn resources_summary_handles_unlimited_quotas_and_limits() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::ResourceObservation;
    use taskforest_core::core::process_telemetry::{
        LimitValue, ProcessResourceObservations, ProcessResourceSnapshot,
    };

    let now_ms = 1000;
    let snapshot = ProcessResourceSnapshot::from_observations(
        DeviceState::healthy(now_ms),
        ProcessResourceObservations {
            memory_usage_bytes: ResourceObservation::current(512 * 1024 * 1024, now_ms),
            memory_limit: ResourceObservation::current(LimitValue::Unlimited, now_ms),
            cpu_time_quota_micros: ResourceObservation::current(LimitValue::Unlimited, now_ms),
            process_count: ResourceObservation::current(3, now_ms),
            process_limit: ResourceObservation::current(LimitValue::Unlimited, now_ms),
            ..ProcessResourceObservations::default()
        },
        Vec::new(),
    );

    let summary = super::resources_summary(&snapshot);
    let expected = format!("512.0 MiB / ∞ · CPU ∞ · 3 / ∞ {}", t("proc_insights.pids"));
    assert_eq!(summary, expected);
}

#[test]
fn resources_summary_partial_observations_never_fabricate_missing_values() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::ResourceObservation;
    use taskforest_core::core::process_telemetry::{
        ProcessResourceObservations, ProcessResourceSnapshot,
    };

    let now_ms = 1000;
    // Process count only, no memory or CPU observations.
    let snapshot = ProcessResourceSnapshot::from_observations(
        DeviceState::healthy(now_ms),
        ProcessResourceObservations {
            process_count: ResourceObservation::current(12, now_ms),
            ..ProcessResourceObservations::default()
        },
        Vec::new(),
    );

    let summary = super::resources_summary(&snapshot);
    let expected = format!("12 {}", t("proc_insights.pids"));
    assert_eq!(summary, expected);
}

#[test]
fn isolation_summary_exposes_sandboxed_and_container_dimensions() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{IsolationKind, ProcessIsolation};

    let host_process = t("proc_insights.host_process");
    let not_sandboxed = "not sandboxed";
    let sandboxed = t("proc_insights.sandboxed");

    // Host process without sandboxed fact
    let host = ProcessIsolation {
        state: DeviceState::healthy(1),
        kind: None,
        container_id: None,
        sandboxed: None,
        ..ProcessIsolation::default()
    };
    assert_eq!(super::isolation_summary(&host), host_process);

    // Host process explicitly not sandboxed
    let host_not_sandboxed = ProcessIsolation {
        state: DeviceState::healthy(1),
        kind: None,
        container_id: None,
        sandboxed: Some(false),
        ..ProcessIsolation::default()
    };
    assert_eq!(
        super::isolation_summary(&host_not_sandboxed),
        format!("{host_process} · {not_sandboxed}")
    );

    // Host process sandboxed
    let host_sandboxed = ProcessIsolation {
        state: DeviceState::healthy(1),
        kind: None,
        container_id: None,
        sandboxed: Some(true),
        ..ProcessIsolation::default()
    };
    assert_eq!(
        super::isolation_summary(&host_sandboxed),
        format!("{host_process} · {sandboxed}")
    );

    // Container with container ID and sandboxed true
    let docker_sandboxed = ProcessIsolation {
        state: DeviceState::healthy(1),
        kind: Some(IsolationKind::Docker),
        container_id: Some("c-abcdef123".into()),
        sandboxed: Some(true),
        ..ProcessIsolation::default()
    };
    assert_eq!(
        super::isolation_summary(&docker_sandboxed),
        format!("Docker · c-abcdef123 · {sandboxed}")
    );

    // Container with container ID and sandboxed false
    let flatpak_not_sandboxed = ProcessIsolation {
        state: DeviceState::healthy(1),
        kind: Some(IsolationKind::Flatpak),
        container_id: Some("org.example.App".into()),
        sandboxed: Some(false),
        ..ProcessIsolation::default()
    };
    assert_eq!(
        super::isolation_summary(&flatpak_not_sandboxed),
        "Flatpak · org.example.App · not sandboxed"
    );
}

#[test]
fn process_ancestor_lineage_renders_in_projection_and_handles_root() {
    let mut procs = vec![
        ProcessItem::new(1, "systemd"),
        ProcessItem::new(800, "sway"),
        ProcessItem::new(1000, "alacritty"),
    ];
    procs[1].parent_pid = Some(1);
    procs[2].parent_pid = Some(800);

    let mut shell = ShellApp::new();
    fixture::edit_processes(&mut shell, |shelved| {
        *shelved = Some(procs.clone());
    });
    // Select the descendant (alacritty at index 2)
    shell.selected = 2;
    let view = projection(&shell);
    let lineage_val = view
        .overview
        .iter()
        .find(|row| row.label == t("proc.ancestor_lineage"))
        .map(|row| row.value.as_str());
    assert_eq!(
        lineage_val,
        Some("systemd (1) > sway (800)"),
        "descendant process must display full top-down ancestor lineage"
    );

    // Select the root (systemd at index 0)
    shell.selected = 0;
    let root_view = projection(&shell);
    let root_lineage_val = root_view
        .overview
        .iter()
        .find(|row| row.label == t("proc.ancestor_lineage"))
        .map(|row| row.value.as_str());
    assert_eq!(
        root_lineage_val,
        Some(MISSING_VALUE),
        "root process without ancestors renders the honest dash"
    );
}

#[test]
fn observed_page_fault_and_huge_page_counters_reach_the_overview_rows() {
    let mut process = ProcessItem::new(77, "faulty");
    process.minor_page_faults = Some(1_234);
    process.major_page_faults = Some(7);
    let mut scalars = *process.scalar_observations();
    scalars.memory_bytes = ScalarObservation::available(256 * 1024 * 1024, 1);
    // `shell_with` pins RSS to 256 MiB, so 64 MiB is 25.0% RSS.
    scalars.memory_anon_huge_pages_bytes = ScalarObservation::available(64 * 1024 * 1024, 1);
    process.apply_scalar_observations(scalars);

    let view = projection(&shell_with(process));
    let value = |label: &'static str| {
        view.overview
            .iter()
            .find(|row| row.label == t(label))
            .map(|row| row.value.as_str())
    };
    assert_eq!(
        value("proc.page_faults"),
        Some("1234 (I/O: 7)"),
        "the overview row must carry the observed fault counters"
    );
    assert_eq!(
        value("proc.anon_huge_pages"),
        Some("64.0 MiB (25% RSS)"),
        "the overview row must carry the observed huge-page charge"
    );
}

#[test]
fn isolation_summary_renders_the_linux_namespace_audit() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::failure::FailureKind;
    use taskforest_core::core::process_telemetry::{
        IsolationKind, LinuxNamespaceAudit, LinuxNamespaceKind, NamespaceAuditEntry,
        NamespaceAuditStatus, ProcessIsolation,
    };

    let isolated = |inode: u64| NamespaceAuditStatus::Isolated {
        inode,
        host_inode: 4_026_531_836,
    };
    let audit = LinuxNamespaceAudit::from_entries(
        DeviceState::healthy(1),
        vec![
            NamespaceAuditEntry {
                kind: LinuxNamespaceKind::Pid,
                status: isolated(4_026_533_000),
            },
            NamespaceAuditEntry {
                kind: LinuxNamespaceKind::Mount,
                status: NamespaceAuditStatus::Host {
                    inode: 4_026_531_841,
                },
            },
            NamespaceAuditEntry {
                kind: LinuxNamespaceKind::Network,
                status: isolated(4_026_532_100),
            },
            NamespaceAuditEntry {
                kind: LinuxNamespaceKind::Ipc,
                status: NamespaceAuditStatus::Unavailable(FailureKind::PermissionDenied),
            },
        ],
    );

    let isolation = ProcessIsolation {
        state: DeviceState::healthy(1),
        kind: Some(IsolationKind::Docker),
        container_id: Some("c-abc123".into()),
        namespaces: Some(audit.clone()),
        ..ProcessIsolation::default()
    };
    let summary = super::isolation_summary(&isolation);
    for expected in [
        format!(
            "{} {}",
            LinuxNamespaceKind::Pid.as_str(),
            t("proc_insights.namespace_isolated")
        ),
        format!(
            "{} {}",
            LinuxNamespaceKind::Mount.as_str(),
            t("proc_insights.namespace_host")
        ),
        format!(
            "{} {}",
            LinuxNamespaceKind::Network.as_str(),
            t("proc_insights.namespace_isolated")
        ),
        format!("{} {}", LinuxNamespaceKind::Ipc.as_str(), MISSING_VALUE),
        format!("2 {}", t("proc_insights.namespace_isolated_count")),
    ] {
        assert!(
            summary.contains(&expected),
            "the namespace audit must paint {expected:?}: {summary}"
        );
    }
    assert_eq!(audit.isolated_count(), 2);
    assert!(
        summary.starts_with("Docker · c-abc123"),
        "the typed container identity still leads the security summary: {summary}"
    );

    // No audit observed: the namespace segment stays absent rather than
    // claiming an empty (host-like) audit.
    let without = ProcessIsolation {
        state: DeviceState::healthy(1),
        ..ProcessIsolation::default()
    };
    assert!(!super::isolation_summary(&without).contains(t("proc_insights.namespaces")));
}

#[test]
fn isolation_summary_renders_posix_capabilities() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{ProcessCapabilities, ProcessIsolation};

    let isolation = ProcessIsolation {
        state: DeviceState::healthy(1),
        capabilities: Some(ProcessCapabilities::from_masks(
            DeviceState::healthy(1),
            Some(0),
            Some(1 << 21),
            Some(1 << 21),
            Some(0),
            Some(0),
        )),
        ..ProcessIsolation::default()
    };
    let summary = super::isolation_summary(&isolation);
    assert!(
        summary.contains(t("proc_insights.capabilities")),
        "the security summary must contain capabilities label: {summary}"
    );
    assert!(
        summary.contains("CAP_SYS_ADMIN")
            || summary.contains("critical")
            || summary.contains("elevated"),
        "the security summary must reflect effective capabilities: {summary}"
    );
}

#[test]
fn format_thread_line_renders_runqueue_and_wait_diagnostics() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{
        ProcessThreadInfo, ProcessThreads, ThreadState, ThreadWaitKind,
    };

    let thread = ProcessThreadInfo {
        tid: 4244,
        comm: "io-worker".into(),
        state: ThreadState::UninterruptibleSleep,
        cpu_time_secs: Some(1.0),
        cpu_percent: Some(2.0),
        wchan: Some("futex_wait_queue_me".into()),
        run_queue_wait_ns: Some(2_500_000),
        wait_kind: Some(ThreadWaitKind::KernelLock),
        voluntary_context_switches: None,
        involuntary_context_switches: None,
    };
    let threads = ProcessThreads {
        state: DeviceState::healthy(1),
        threads: vec![thread],
    };
    let text = super::threads_summary(&threads, super::InsightDetail::Summary);
    assert!(text.contains("2.5ms"));
    assert!(text.contains(" D "));
}

#[test]
fn isolation_summary_renders_seccomp_filter() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::ProcessIsolation;

    let isolation = ProcessIsolation {
        state: DeviceState::healthy(1),
        seccomp_mode: Some(2),
        ..ProcessIsolation::default()
    };
    let summary = super::isolation_summary(&isolation);
    assert!(summary.contains(t("proc_insights.seccomp")));
}

#[test]
fn process_details_renders_command_identity_mismatch() {
    use taskforest_core::core::process::{ProcessMetadataObservations, ProcessOwner};

    let mut item = ProcessItem::new(42, "worker");
    item.apply_metadata_observations(ProcessMetadataObservations::current(
        ProcessOwner::opaque("root"),
        Some(std::path::PathBuf::from("/usr/bin/real_binary")),
        100,
    ));
    item.cmdline = "fake_cmdline --arg".to_string();

    let view = projection(&shell_with(item));
    let mismatch = view
        .overview
        .iter()
        .find(|row| row.label == t("proc_insights.command_identity"));
    assert!(mismatch.is_some(), "must render command identity mismatch");
    assert!(mismatch.unwrap().value.contains("real_binary"));
}

#[test]
fn threads_summary_empty_and_populated_with_gap_honesty() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{
        ProcessThreadInfo, ProcessThreads, ThreadState,
    };

    let empty = ProcessThreads::default();
    assert_eq!(
        super::threads_summary(&empty, super::InsightDetail::Summary),
        t("proc_insights.no_threads")
    );

    let populated = ProcessThreads {
        state: DeviceState::healthy(1000),
        threads: vec![
            ProcessThreadInfo {
                tid: 101,
                comm: "worker-pool".into(),
                state: ThreadState::Running,
                cpu_time_secs: Some(2.5),
                cpu_percent: Some(25.0),
                wchan: None,
                run_queue_wait_ns: None,
                wait_kind: None,
                voluntary_context_switches: None,
                involuntary_context_switches: None,
            },
            ProcessThreadInfo {
                tid: 102,
                comm: String::new(),
                state: ThreadState::Sleep,
                cpu_time_secs: None,
                cpu_percent: None,
                wchan: None,
                run_queue_wait_ns: None,
                wait_kind: None,
                voluntary_context_switches: None,
                involuntary_context_switches: None,
            },
            ProcessThreadInfo {
                tid: 103,
                comm: "io".into(),
                state: ThreadState::UninterruptibleSleep,
                cpu_time_secs: Some(0.1),
                cpu_percent: None,
                wchan: None,
                run_queue_wait_ns: None,
                wait_kind: None,
                voluntary_context_switches: None,
                involuntary_context_switches: None,
            },
            ProcessThreadInfo {
                tid: 104,
                comm: "overflow".into(),
                state: ThreadState::Idle,
                cpu_time_secs: None,
                cpu_percent: Some(1.0),
                wchan: None,
                run_queue_wait_ns: None,
                wait_kind: None,
                voluntary_context_switches: None,
                involuntary_context_switches: None,
            },
        ],
    };

    let summary = super::threads_summary(&populated, super::InsightDetail::Summary);
    let lines: Vec<&str> = summary.lines().collect();
    assert_eq!(lines[0], "4");
    assert_eq!(lines[1], "101  worker-pool  R  2.5s  25.0%");
    assert_eq!(lines[2], "102  —  S  —  —");
    assert_eq!(lines[3], "103  io  D  0.1s  —");
    assert_eq!(lines[4], "…");
    assert_eq!(lines.len(), 5);
}

#[test]
fn open_files_summary_empty_unreadable_and_populated() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{OpenFileEntry, OpenFileKind, ProcessOpenFiles};

    let empty = ProcessOpenFiles::default();
    assert_eq!(
        super::open_files_summary(&empty, None, super::InsightDetail::Summary),
        t("proc_insights.no_open_files")
    );

    let files = ProcessOpenFiles {
        state: DeviceState::healthy(1000),
        entries: vec![
            OpenFileEntry {
                fd: 0,
                kind: OpenFileKind::File,
                target: Some("/dev/null".into()),
                deleted: true,
                seals: None,
            },
            OpenFileEntry {
                fd: 1,
                kind: OpenFileKind::Socket,
                target: None, // unreadable readlink
                deleted: false,
                seals: None,
            },
            OpenFileEntry {
                fd: 2,
                kind: OpenFileKind::Pipe,
                target: Some("pipe:[12345]".into()),
                deleted: false,
                seals: None,
            },
            OpenFileEntry {
                fd: 3,
                kind: OpenFileKind::File,
                target: Some("/var/log/app.log".into()),
                deleted: false,
                seals: None,
            },
        ],
        unreadable_count: 1,
    };

    let summary = super::open_files_summary(&files, None, super::InsightDetail::Summary);
    let lines: Vec<&str> = summary.lines().collect();
    assert_eq!(lines[0], format!("4 · 1 {}", t("proc_insights.unreadable")));
    assert_eq!(lines[1], "0 [file] -> /dev/null [deleted]");
    assert_eq!(
        lines[2],
        format!("1 [socket] -> {}", t("proc_insights.unreadable"))
    );
    assert_eq!(lines[3], "2 [pipe] -> pipe:[12345]");
    assert_eq!(lines[4], "…");
    assert_eq!(lines.len(), 5);
}

#[test]
fn open_files_summary_renders_fd_limit_saturation() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{
        OpenFileEntry, OpenFileKind, ProcessOpenFiles, ProcessResourceObservations,
        ResourceObservation,
    };
    use taskforest_core::{LimitValue, ProcessResourceSnapshot, ResourceLimit, ResourceLimitKind};
    use taskmanager_application::project_process_resources;

    let files = ProcessOpenFiles {
        state: DeviceState::healthy(1000),
        entries: vec![
            OpenFileEntry {
                fd: 0,
                kind: OpenFileKind::File,
                target: Some("/dev/null".into()),
                deleted: false,
                seals: None,
            },
            OpenFileEntry {
                fd: 1,
                kind: OpenFileKind::File,
                target: Some("/dev/zero".into()),
                deleted: false,
                seals: None,
            },
        ],
        unreadable_count: 0,
    };

    let obs = ProcessResourceObservations {
        limits: ResourceObservation::current(
            vec![ResourceLimit {
                kind: ResourceLimitKind::OpenFiles,
                soft: LimitValue::Value(1024),
                hard: LimitValue::Value(4096),
                unit: None,
            }],
            1000,
        ),
        ..ProcessResourceObservations::default()
    };
    let snapshot =
        ProcessResourceSnapshot::from_observations(DeviceState::healthy(1000), obs, vec![]);
    let proj = project_process_resources(&snapshot);

    let summary = super::open_files_summary(&files, Some(&proj), super::InsightDetail::Summary);
    let first_line = summary.lines().next().unwrap();
    assert_eq!(first_line, "2 / 1024 (0%) [max 4096]");
}

#[test]
fn network_summary_formats_rates_endpoints_and_escalation() {
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::failure::FailureKind;
    use taskforest_core::core::process_telemetry::{
        ConnectionAddressFamily, ConnectionEndpoint, ConnectionTransport, ProcessConnection,
        ProcessNetworkSnapshot,
    };

    let normal = ProcessNetworkSnapshot {
        state: DeviceState::healthy(1000),
        connections: vec![
            ProcessConnection {
                transport: ConnectionTransport::Tcp,
                family: ConnectionAddressFamily::Ipv4,
                local: ConnectionEndpoint::Ip(SocketAddr::new(
                    IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
                    8080,
                )),
                remote: ConnectionEndpoint::Ip(SocketAddr::new(
                    IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
                    45678,
                )),
                state: ConnectionState::Established,
                provider_key: None,
                rtt_ms: None,
                send_queue_bytes: None,
                recv_queue_bytes: None,
            },
            ProcessConnection {
                transport: ConnectionTransport::Local,
                family: ConnectionAddressFamily::Unspecified,
                local: ConnectionEndpoint::Local {
                    path: "/run/user/1000/bus".into(),
                },
                remote: ConnectionEndpoint::Unspecified,
                state: ConnectionState::Established,
                provider_key: None,
                rtt_ms: None,
                send_queue_bytes: None,
                recv_queue_bytes: None,
            },
        ],
        rx_bytes_per_sec: Some(1024 * 1024),
        tx_bytes_per_sec: Some(512 * 1024),
        traffic_state: DeviceState::healthy(1000),
        traffic_failure: None,
        traffic_provider: None,
        connection_counters: None,
    };

    let summary = super::network_summary(&normal, super::InsightDetail::Summary);
    let lines: Vec<&str> = summary.lines().collect();
    assert_eq!(lines[0], "2 · RX 1.0 MiB/s · TX 512.0 KiB/s");
    assert_eq!(
        lines[1],
        "TCP [ESTABLISHED · LOOPBACK] 127.0.0.1:8080 -> 127.0.0.1:45678"
    );
    assert_eq!(
        lines[2],
        "UNIX [ESTABLISHED · LOOPBACK] /run/user/1000/bus -> —"
    );
    assert_eq!(lines.len(), 3);

    // Escalation-requiring snapshot
    let escalating = ProcessNetworkSnapshot {
        state: DeviceState::healthy(1000),
        connections: Vec::new(),
        rx_bytes_per_sec: None,
        tx_bytes_per_sec: None,
        traffic_state: DeviceState::healthy(1000),
        traffic_failure: Some(FailureKind::RequiresEscalation),
        traffic_provider: None,
        connection_counters: None,
    };

    let esc_summary = super::network_summary(&escalating, super::InsightDetail::Summary);
    assert!(esc_summary.contains("0 · RX — · TX —"));
    assert!(esc_summary.contains(t("proc_insights.network_requires_escalation")));
    assert!(esc_summary.contains(t("proc_insights.enable_network_capture")));
}

#[test]
fn environment_summary_formats_entries_and_truncation() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::process_telemetry::{ProcessEnvironment, ProcessEnvironmentEntry};

    let empty = ProcessEnvironment::default();
    assert_eq!(
        super::environment_summary(&empty, super::InsightDetail::Summary),
        t("prop.environment_empty")
    );

    let env = ProcessEnvironment {
        state: DeviceState::healthy(1000),
        working_directory: None,
        entries: vec![
            ProcessEnvironmentEntry {
                key: "PATH".into(),
                value: "/usr/bin".into(),
            },
            ProcessEnvironmentEntry {
                key: "USER".into(),
                value: "alice".into(),
            },
            ProcessEnvironmentEntry {
                key: "SHELL".into(),
                value: "/bin/bash".into(),
            },
            ProcessEnvironmentEntry {
                key: "HOME".into(),
                value: "/tmp/alice".into(),
            },
        ],
        truncated_count: 15,
    };

    let summary = super::environment_summary(&env, super::InsightDetail::Summary);
    let lines: Vec<&str> = summary.lines().collect();
    assert_eq!(lines[0], "4 · +15");
    assert_eq!(lines[1], "PATH=/usr/bin");
    assert_eq!(lines[2], "USER=alice");
    assert_eq!(lines[3], "SHELL=/bin/bash");
    assert_eq!(lines[4], "…");
    assert_eq!(lines.len(), 5);
}

#[test]
fn gpu_summary_formats_devices_engines_and_cold_start_gap() {
    use taskforest_core::core::device_state::DeviceState;
    use taskforest_core::core::failure::FailureKind;
    use taskforest_core::core::process_telemetry::{
        ProcessGpuDevice, ProcessGpuEngineUsage, ProcessGpuEngines, ProcessGpuSnapshot,
    };

    let empty = ProcessGpuSnapshot::default();
    assert_eq!(
        super::gpu_summary(&empty, super::InsightDetail::Summary),
        t("proc_insights.no_gpu")
    );

    let gpu = ProcessGpuSnapshot {
        state: DeviceState::healthy(1000),
        devices: vec![
            ProcessGpuDevice {
                device_id: "0".into(),
                memory_bytes: Some(1024 * 1024 * 1024),
                utilization_pct: Some(45.5),
                engine_time_ns: None,
            },
            ProcessGpuDevice {
                device_id: "1".into(),
                memory_bytes: None,
                utilization_pct: None,
                engine_time_ns: None,
            },
        ],
        engines: ProcessGpuEngines {
            state: DeviceState::healthy(1000),
            engines: vec![
                ProcessGpuEngineUsage {
                    name: "render".into(),
                    usage_pct: ScalarObservation::available(78.2, 1000),
                    engine_time_ns: ScalarObservation::available(2_500_000_000, 1000),
                    engine_cycles: ScalarObservation::unavailable(FailureKind::Unsupported),
                },
                ProcessGpuEngineUsage {
                    name: "copy".into(),
                    usage_pct: ScalarObservation::unavailable(FailureKind::Unsupported), // cold start gap
                    engine_time_ns: ScalarObservation::unavailable(FailureKind::Unsupported),
                    engine_cycles: ScalarObservation::available(1_500_000, 1000),
                },
            ],
        },
    };

    let summary = super::gpu_summary(&gpu, super::InsightDetail::Summary);
    let lines: Vec<&str> = summary.lines().collect();
    assert_eq!(
        lines[0],
        format!("2 · 2 {}", t("proc_insights.gpu_engines"))
    );
    assert_eq!(
        lines[1],
        format!(
            "{} #0 46% · {} 1.0 GiB",
            t("common.gpu"),
            t("gpu.vram_in_use")
        )
    );
    assert_eq!(
        lines[2],
        format!("{} #1 — · {} —", t("common.gpu"), t("gpu.vram_in_use"))
    );
    assert_eq!(lines[3], "render  78%  2.5s");
    assert_eq!(lines[4], "copy  —  1.5M cycles");
    assert_eq!(lines.len(), 5);
}

#[test]
fn insight_cards_wires_network_escalation_action() {
    use taskforest_core::core::failure::FailureKind;
    use taskforest_core::core::process::FrozenProcessIdentity;
    use taskforest_core::core::process_telemetry::ProcessNetworkSnapshot;
    use taskmanager_application::{
        ProcessInsightFacetState, ProcessInsightUnavailable, ProcessInsightsProjection,
        ProcessInsightsRevision,
    };

    let target = FrozenProcessIdentity::from_authoritative_parts(42, "test", 1, 1).unwrap();

    // Unavailable(RequiresEscalation)
    let mut tracker = ProcessInsightsProjection::default();
    tracker.begin(target.clone(), ProcessInsightsRevision::new(1));
    let mut projection_esc = tracker.snapshot().unwrap();
    projection_esc.network = ProcessInsightFacetState::Unavailable(
        ProcessInsightUnavailable::Provider(FailureKind::RequiresEscalation),
    );
    let cards = super::insight_cards(Some(&projection_esc));
    let net_card = cards
        .iter()
        .find(|c| c.title == t("proc_insights.network_throughput"))
        .unwrap();
    assert_eq!(
        net_card.action,
        Some(super::InsightCardAction::NetworkEscalation)
    );
    assert!(
        net_card
            .value
            .contains(t("proc_insights.enable_network_capture"))
    );

    // Healthy without escalation
    let mut tracker_healthy = ProcessInsightsProjection::default();
    tracker_healthy.begin(target, ProcessInsightsRevision::new(1));
    let mut projection_healthy = tracker_healthy.snapshot().unwrap();
    projection_healthy.network =
        ProcessInsightFacetState::Current(ProcessNetworkSnapshot::default());
    let cards_healthy = super::insight_cards(Some(&projection_healthy));
    let net_card_healthy = cards_healthy
        .iter()
        .find(|c| c.title == t("proc_insights.network_throughput"))
        .unwrap();
    assert_eq!(net_card_healthy.action, None);
}
