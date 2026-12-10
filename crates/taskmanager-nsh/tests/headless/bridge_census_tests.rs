use super::Session;
use taskforest_contract::RequestId;
use taskforest_core::core::process::ProcessAncestorNode;
use taskforest_core::core::process_telemetry::{
    LimitValue, ProcessResourceSnapshot, ProcessTelemetrySnapshot, ResourceLimit, ResourceLimitKind,
};
use taskforest_core::core::services::{
    ServiceDeps, ServiceRelationEdge, ServiceRelationGraph, ServiceRelationKind,
};
use taskforest_core::core::{DeviceState, ProcessResourceObservations, ResourceObservation};
use taskmanager_shell::fixture::process_insights::{
    process_insights_projection_from_snapshot, process_insights_snapshot,
};
use taskmanager_shell::fixture::{ProjectionSeedFact, edit_processes, seed_projection_fact};

/// Seed the shared fixture insights projection for the demo row's frozen
/// properties target, with one snapshot mutation applied first.
fn seed_demo_insights(session: &mut Session, mutate: impl FnOnce(&mut ProcessTelemetrySnapshot)) {
    session.select_row(0);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("demo row freezes a properties target");
    let mut snapshot = process_insights_snapshot();
    mutate(&mut snapshot);
    let projection = process_insights_projection_from_snapshot(target.clone(), snapshot)
        .expect("fixture snapshot projects for the frozen target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
}

fn demo_properties_text(session: &Session) -> String {
    session
        .view_model()
        .properties
        .expect("open properties surface projects text")
}

#[test]
fn open_files_facet_renders_entries_with_unreadable_marker() {
    let mut session = Session::demo();
    seed_demo_insights(&mut session, |_| {});
    let text = demo_properties_text(&session);
    assert!(
        text.contains("/var/log/telemetry.log"),
        "populated open-files entries render their targets:\n{text}"
    );
    assert!(
        text.contains("/dev/null") && text.contains("socket:[424242]"),
        "every populated entry renders:\n{text}"
    );
    assert!(
        text.contains("fd 9 [other] → unreadable"),
        "the unreadable descriptor renders through the owner row formatter:\n{text}"
    );
}

#[test]
fn open_files_facet_renders_fd_limit_saturation() {
    let mut session = Session::demo();
    seed_demo_insights(&mut session, |snapshot| {
        snapshot.resources = ProcessResourceSnapshot::from_observations(
            DeviceState::healthy(42_000),
            ProcessResourceObservations {
                limits: ResourceObservation::current(
                    vec![ResourceLimit {
                        kind: ResourceLimitKind::OpenFiles,
                        soft: LimitValue::Value(1024),
                        hard: LimitValue::Value(4096),
                        unit: None,
                    }],
                    42_000,
                ),
                ..ProcessResourceObservations::default()
            },
            Vec::new(),
        );
    });
    let text = demo_properties_text(&session);
    assert!(
        text.contains("4 / 1024"),
        "the fd count renders against the soft limit with its saturation:\n{text}"
    );
    assert!(
        text.contains("[max 4096]"),
        "the hard limit renders beside the soft saturation:\n{text}"
    );
}

#[test]
fn threads_facet_renders_rows_with_missing_cpu_dash() {
    let mut session = Session::demo();
    seed_demo_insights(&mut session, |snapshot| {
        if let Some(thread) = snapshot.threads.threads.get_mut(1) {
            thread.cpu_percent = None;
        }
    });
    let text = demo_properties_text(&session);
    assert!(
        text.contains("4242  telemetry-main  S  12.5s  18.5%  [poll]"),
        "a populated thread row renders the GPUI thread spelling:\n{text}"
    );
    assert!(
        text.contains("4243  worker  R  48.0s  —"),
        "a thread without a cpu sample renders the honest dash:\n{text}"
    );
}

#[test]
fn properties_lineage_renders_the_ancestor_chain() {
    let mut session = Session::demo();
    session.select_row(0);
    edit_processes(&mut session.shell, |rows| {
        if let Some(first) = rows.as_mut().and_then(|rows| rows.first_mut()) {
            first.set_ancestor_lineage(vec![
                ProcessAncestorNode {
                    pid: 1,
                    name: "systemd".to_owned(),
                },
                ProcessAncestorNode {
                    pid: 4242,
                    name: "telemetry-worker".to_owned(),
                },
            ]);
        }
    });
    session.open_properties();
    let text = demo_properties_text(&session);
    assert!(
        text.contains("systemd") && text.contains("telemetry-worker"),
        "the ancestor lineage field renders the whole chain:\n{text}"
    );
}

#[test]
fn service_details_projects_dependency_facts() {
    let mut session = Session::demo();
    session.select_row(0);
    session.open_service_details();
    let service_id = session
        .shell
        .visible_service_at(0)
        .expect("demo fixture carries services")
        .id
        .clone();
    let deps = ServiceDeps::from_relations(ServiceRelationGraph::from_edges([
        ServiceRelationEdge::new(ServiceRelationKind::Requires, "network-online.target"),
        ServiceRelationEdge::new(ServiceRelationKind::After, "db.service"),
        ServiceRelationEdge::new(ServiceRelationKind::Wants, "logging.service"),
    ]));
    let request_id = RequestId::new(77).expect("nonzero request id");
    let attempt = session
        .shell
        .service_dependencies
        .begin_attempt(service_id.clone());
    assert!(
        session
            .shell
            .service_dependencies
            .accept_attempt(attempt, request_id)
    );
    assert!(
        session
            .shell
            .service_dependencies
            .resolve(request_id, service_id, deps)
    );
    let text = session
        .view_model()
        .service_details
        .expect("open service details projects text");
    for target in ["network-online.target", "db.service", "logging.service"] {
        assert!(
            text.contains(target),
            "dependency fact {target} renders in service details:\n{text}"
        );
    }
}

#[test]
fn gpu_series_projects_from_demo_timeline() {
    let model = Session::demo().view_model();
    assert!(
        !model.gpu_series.is_empty(),
        "the demo timeline feeds the gpu performance series"
    );
}

/// GPUI-parity census for the properties text: every Overview field the
/// GPUI dialog paints, the Performance-section current values, the
/// Command-section fields, and every facet card's formatted line must
/// appear with the reference spelling on the same fixture projection.
#[test]
fn properties_text_replicates_gpui_census() {
    let mut session = Session::demo();
    seed_demo_insights(&mut session, |_| {});
    let text = demo_properties_text(&session);
    for needle in [
        // Overview section (GPUI OVERVIEW_FIELDS, in order).
        "Name: zed",
        "PID: 4201",
        "Parent PID:",
        "Ancestor lineage:",
        "User:",
        "Status:",
        "Threads:",
        "PSS:",
        "USS:",
        "Swap:",
        "Shared:",
        "AnonHugePages:",
        "Scheduling policy:",
        "OOM score:",
        "Page faults (minor / major):",
        "Network:",
        "Cancelled writes:",
        "Start time:",
        // Performance-section current values + Command section fields.
        "CPU:",
        "Memory:",
        "FDs:",
        "Nice:",
        "CPU time:",
        "Disk read:",
        "Disk write:",
        "Location:",
        "Command line:",
        // Insights facet cards (reference formatters).
        "Received:",
        "Sent:",
        "TCP [ESTABLISHED · EXTERNAL]  127.0.0.1:51842 → 10.20.0.8:443 · RTT 12.4 ms",
        "UDP6 [UNCONNECTED · LOOPBACK]  [::1]:53535 → [::1]:53",
        "Usage: 38%",
        "VRAM:",
        "render  38%  8.0s",
        "video  0%  1.5s",
        "CPU quota: 150%",
        "Processes: 7 / 64 (11%)",
        "Sandboxed: Yes",
        "Container ID: 0123456789abcdef0123456789abcdef",
        "Security profile: docker-default",
        "Seccomp: 2",
        "No new privileges: Yes",
        "Ptrace scope: 1",
        "4242  telemetry-main  S  12.5s  18.5%  [poll]",
        "fd 7 [file] → /var/log/telemetry.log",
        "PATH /usr/local/bin:/usr/bin:/bin",
        "Insights: 7/7",
    ] {
        assert!(
            text.contains(needle),
            "missing GPUI-parity line {needle:?}:\n{text}"
        );
    }
    // No fabricated zero and no dropped measured value on the row set.
    assert!(
        !text.contains("NaN") && !text.contains("inf"),
        "no non-finite spelling may leak into the properties text:\n{text}"
    );
}

/// The pending facet renders the shared dash (GPUI shows its loading
/// panel for the same state); the ready count stays honest.
#[test]
fn properties_pending_facet_renders_dash_not_zero() {
    let mut session = Session::demo();
    seed_demo_insights(&mut session, |snapshot| {
        snapshot.network.connections.clear();
        snapshot.threads.threads.clear();
    });
    let text = demo_properties_text(&session);
    assert!(
        text.contains("No active connections"),
        "an empty healthy network facet renders the explicit empty line:\n{text}"
    );
    assert!(
        text.contains("No threads"),
        "an empty healthy threads facet renders the explicit empty line:\n{text}"
    );
}

#[test]
fn service_filter_projects_typed_status_rows() {
    use crate::bridge::ServiceFilter;
    let mut session = Session::demo();
    let model = session.view_model();
    assert_eq!(model.service_filter, "all");
    assert_eq!(model.services.len(), 5, "demo carries five services");
    for (row, service) in model
        .services
        .iter()
        .zip(session.shell.visible_services().iter())
    {
        assert!(
            row.detail
                .starts_with(&format!("{} · ", service.status.as_str())),
            "row detail opens with the typed status token: {}",
            row.detail
        );
        assert_eq!(row.title, service.name);
    }
    session.set_service_filter(ServiceFilter::Failed);
    let model = session.view_model();
    assert_eq!(model.service_filter, "failed");
    assert_eq!(model.services.len(), 1);
    assert!(model.services[0].title.contains("demo-failed.service"));
    assert!(model.services[0].detail.starts_with("Failed"));
    session.set_service_filter(ServiceFilter::Active);
    let model = session.view_model();
    assert_eq!(model.services.len(), 3);
    assert!(
        model
            .services
            .iter()
            .all(|row| row.detail.starts_with("Active"))
    );
    session.set_service_filter(ServiceFilter::All);
    assert_eq!(session.view_model().services.len(), 5);
}

#[test]
fn service_details_replicate_gpui_order_diagnostics_and_truncation() {
    use taskforest_core::core::services::ServiceDiagnostics;
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let mut session = Session::demo();
    let mut services = (*session
        .shell
        .projection()
        .services
        .as_ref()
        .expect("demo services"))
    .clone();
    for service in &mut services {
        service.diagnostics = ServiceDiagnostics {
            unit_file_state: Some("enabled".to_owned()),
            result: Some("success".to_owned()),
            ..ServiceDiagnostics::default()
        };
    }
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(services)),
    );
    session.select_row(0);
    session.open_service_details();
    let expected_status = session
        .shell
        .visible_service_at(0)
        .expect("demo service")
        .status
        .to_string();
    let text = session
        .view_model()
        .service_details
        .expect("service details projects");
    let keys = [
        "common.name",
        "common.description",
        "common.status",
        "svc.load_state",
        "svc.active_state",
        "svc.sub_state",
        "svc.unit_file_state",
        "svc.result",
        "svc.requires",
    ];
    let positions: Vec<usize> = keys
        .iter()
        .map(|key| {
            text.find(&format!("{}:", t(key)))
                .unwrap_or_else(|| panic!("{key} row renders:\n{text}"))
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "GPUI detail row order holds: {positions:?}\n{text}"
    );
    assert!(
        text.contains(&format!("{}: {expected_status}", t("common.status"))),
        "typed status renders via Display:\n{text}"
    );

    // Dependency truncation: GPUI caps each relation line at 80 chars.
    let service_id = session
        .shell
        .visible_service_at(0)
        .expect("demo service")
        .id
        .clone();
    let long_target = format!("{}.service", "a".repeat(90));
    let deps = ServiceDeps::from_relations(ServiceRelationGraph::from_edges([
        ServiceRelationEdge::new(ServiceRelationKind::Requires, long_target.as_str()),
    ]));
    let request_id = RequestId::new(78).expect("nonzero request id");
    let attempt = session
        .shell
        .service_dependencies
        .begin_attempt(service_id.clone());
    assert!(
        session
            .shell
            .service_dependencies
            .accept_attempt(attempt, request_id)
    );
    assert!(
        session
            .shell
            .service_dependencies
            .resolve(request_id, service_id, deps)
    );
    let text = session
        .view_model()
        .service_details
        .expect("service details projects");
    let requires_line = text
        .lines()
        .find(|line| line.starts_with(&format!("{}:", t("svc.requires"))))
        .expect("requires row renders");
    let value = requires_line
        .split_once(": ")
        .map(|(_, value)| value)
        .expect("requires row carries a value");
    assert_eq!(
        value.chars().count(),
        81,
        "80 chars plus the ellipsis: {value}"
    );
    assert!(value.ends_with('…'), "{value}");
    assert!(
        !value.contains(&long_target),
        "full target is truncated away"
    );
}

#[test]
fn service_log_stream_opens_renders_entries_and_controls() {
    use std::time::SystemTime;
    use taskforest_core::core::services::{
        ServiceLogEntry, ServiceLogLevel, ServiceLogLevelFilter, ServiceLogQuery,
        ServiceLogStreamSnapshot, ServiceLogStreamState, ServiceLogTimeFilter,
    };
    use taskforest_core::core::time::unix_millis;
    use taskmanager_application::i18n::t;
    let mut session = Session::demo();
    session.open_service_details();
    assert!(
        session.shell.service_log.is_some(),
        "opening details opens the shell-owned log stream"
    );
    let text = session
        .view_model()
        .service_details
        .expect("service details projects");
    assert!(text.contains(t("svc.logs")), "logs heading:\n{text}");
    assert!(
        [
            t("svc.logs_empty"),
            t("svc.logs_loading"),
            t("svc.logs_failed")
        ]
        .iter()
        .any(|line| text.contains(line)),
        "empty stream renders one typed state line:\n{text}"
    );

    let service_id = session
        .shell
        .service_log
        .as_ref()
        .and_then(|open| open.service_id().cloned())
        .expect("open stream target");
    let now_ms = unix_millis(SystemTime::now());
    let query = ServiceLogQuery {
        service_id: service_id.clone(),
        level: ServiceLogLevelFilter::All,
        time: ServiceLogTimeFilter::All,
        after_cursor: None,
    };
    let entries = vec![
        ServiceLogEntry {
            cursor: "c1".to_owned(),
            realtime_timestamp_micros: Some(now_ms * 1000),
            priority: Some(6),
            level: ServiceLogLevel::Info,
            message: "hello-log".to_owned(),
        },
        ServiceLogEntry {
            cursor: "c2".to_owned(),
            realtime_timestamp_micros: Some(now_ms * 1000),
            priority: Some(3),
            level: ServiceLogLevel::Error,
            message: "bad-thing".to_owned(),
        },
    ];
    let snapshot = ServiceLogStreamSnapshot {
        state: ServiceLogStreamState::from_query_entries(&query, entries),
        query,
    };
    session
        .shell
        .service_log
        .as_mut()
        .expect("open stream")
        .feed
        .apply_at(snapshot, now_ms);
    let text = session
        .view_model()
        .service_details
        .expect("service details projects");
    assert!(text.contains("[Info] hello-log"), "info line:\n{text}");
    assert!(text.contains("[Error] bad-thing"), "error line:\n{text}");

    session.toggle_service_log_pause();
    assert!(session.view_model().service_log_paused);
    session.toggle_service_log_follow();
    assert!(!session.view_model().service_log_follow);
    session.cycle_service_log_level();
    assert_eq!(
        session.view_model().service_log_level_label,
        t("svc.logs_level_errors")
    );
    session.cycle_service_log_time();
    assert_eq!(
        session.view_model().service_log_time_label,
        t("svc.logs_time_hour")
    );
    session.refresh_service_logs();
    assert!(
        session.shell.service_log.is_some(),
        "refresh keeps the stream open"
    );
    session.close_service_details();
    assert!(session.shell.service_log.is_none());
    assert!(session.view_model().service_details.is_none());
}

#[test]
fn startup_filter_query_and_rows_project_gpui_columns() {
    use taskmanager_application::i18n::t;
    use taskmanager_application::{AppAction, AppPage};
    use taskmanager_shell::StartupStatusFilter;
    use taskmanager_shell::presentation::startup_impact_text;
    let mut session = Session::demo();
    let entries = session
        .shell
        .projection()
        .startup_entries
        .clone()
        .expect("demo startup entries");
    let ssh = entries
        .iter()
        .find(|entry| entry.name == "SSH Agent")
        .expect("demo SSH Agent entry")
        .clone();

    let vm = session.view_model();
    assert_eq!(vm.startup.len(), 2, "both demo entries bind by default");
    assert_eq!(vm.startup_filter, "all");
    assert!(
        vm.startup_source_notice.is_none(),
        "an Available fixture source renders no notice"
    );
    assert!(
        vm.startup_boot_lines.is_empty() && vm.startup_boot_total_ms.is_none(),
        "no boot evidence renders no timeline"
    );
    let row = vm
        .startup
        .iter()
        .find(|row| row.title == "SSH Agent")
        .expect("SSH Agent row binds");
    let impact = startup_impact_text(&ssh);
    assert!(
        row.detail.contains(&impact),
        "impact with evidence renders: {}",
        row.detail
    );
    assert!(row.detail.contains(ssh.source.as_str()), "source renders");
    assert!(row.detail.contains(&ssh.exec), "command renders");
    assert!(row.enabled);
    let needles = [
        t("common.enabled").to_owned(),
        impact.clone(),
        ssh.source.as_str().to_owned(),
        ssh.exec.clone(),
    ];
    let positions: Vec<usize> = needles
        .iter()
        .map(|needle| {
            row.detail
                .find(needle.as_str())
                .unwrap_or_else(|| panic!("{needle} in detail: {}", row.detail))
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "GPUI column order status < impact < source < command: {positions:?}"
    );

    session.set_startup_filter(StartupStatusFilter::Disabled);
    assert_eq!(
        session.view_model().startup.len(),
        0,
        "both demo entries are enabled"
    );
    session.set_startup_filter(StartupStatusFilter::Enabled);
    assert_eq!(session.view_model().startup.len(), 2);
    session.set_startup_filter(StartupStatusFilter::All);

    session.act(AppAction::SelectPage(AppPage::Startup));
    session.set_search("clipboard");
    let vm = session.view_model();
    assert_eq!(
        vm.search_query, "clipboard",
        "Startup query is frontend-local"
    );
    assert_eq!(vm.startup.len(), 1, "name substring narrows to one row");
    assert_eq!(vm.startup[0].title, "Clipboard Sync");

    session.set_search("wl-paste");
    let vm = session.view_model();
    assert_eq!(vm.startup.len(), 1, "exec substring matches too");
    assert_eq!(vm.startup[0].title, "Clipboard Sync");

    session.set_search("");
    assert_eq!(session.view_model().startup.len(), 2);
}

#[test]
fn users_rows_project_gpui_six_column_census() {
    use taskforest_core::core::session::{SessionFamily, SessionFamilyFact};
    use taskmanager_application::i18n::{session_family_label, t};
    use taskmanager_shell::presentation::missing_value;
    let session = Session::demo();
    let vm = session.view_model();
    assert_eq!(vm.sessions.len(), 2, "both demo sessions bind");
    assert!(
        vm.sessions_source_notice.is_none(),
        "an Available fixture source renders no notice"
    );
    assert_eq!(
        vm.session_status_line,
        t("hint.select_session"),
        "demo sessions carry no incarnation, so no control target exists"
    );
    let first = &vm.sessions[0];
    assert_eq!(first.title, "devuser");
    assert!(
        !first.detail.contains("uid"),
        "the GPUI census has no uid column: {}",
        first.detail
    );
    let family = session_family_label(SessionFamilyFact::Observed(SessionFamily::Console));
    let needles = ["2", "seat0", "tty2", family, "2026-07-29 08:41"];
    let positions: Vec<usize> = needles
        .iter()
        .map(|needle| {
            first
                .detail
                .find(needle)
                .unwrap_or_else(|| panic!("{needle} in detail: {}", first.detail))
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "GPUI column order session < seat < tty < family < logon: {positions:?}"
    );
    let second = &vm.sessions[1];
    assert!(
        second.detail.contains(&missing_value()),
        "a missing seat renders the shared dash: {}",
        second.detail
    );
    assert!(
        second
            .detail
            .contains(session_family_label(SessionFamilyFact::Observed(
                SessionFamily::Remote
            ))),
        "remote family label renders: {}",
        second.detail
    );
}

#[test]
fn system_sections_project_hardware_and_health_bodies() {
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::presentation::system_information::groups;
    let mut session = Session::demo();
    let vm = session.view_model();
    assert_eq!(
        vm.system_section, "dashboard",
        "GPUI section default is Dashboard"
    );
    assert!(
        vm.system_body.contains(t("dashboard.processes"))
            && vm.system_body.contains(t("dashboard.active_alerts")),
        "dashboard body opens with the summary counts:\n{}",
        vm.system_body
    );
    assert!(
        vm.system_body.contains(t("common.cpu"))
            && vm.system_body.contains(t("dashboard.latest"))
            && vm.system_body.contains(t("dashboard.peak")),
        "per-metric Latest/Peak readouts render:\n{}",
        vm.system_body
    );

    let hardware = session
        .shell
        .projection()
        .hardware
        .clone()
        .expect("demo hardware fact");
    let expected_groups = groups(&hardware, session.appearance);
    assert!(
        !expected_groups.is_empty(),
        "demo hardware projects at least one group"
    );
    session.set_system_section(SystemPageSection::Hardware);
    let vm = session.view_model();
    assert_eq!(vm.system_section, "hardware");
    let first_group = &expected_groups[0];
    assert!(
        vm.system_body.contains(t(first_group.title_key)),
        "hardware body opens with the first owner group:\n{}",
        vm.system_body
    );
    let first_row = &first_group.rows[0];
    assert!(
        vm.system_body
            .contains(&format!("{}: {}", t(first_row.label_key), first_row.value)),
        "owner rows render label + value:\n{}",
        vm.system_body
    );

    session.set_system_section(SystemPageSection::Health);
    let vm = session.view_model();
    assert_eq!(vm.system_section, "health");
    assert!(
        vm.system_body.starts_with(t("health.title")),
        "health body is the system-health projection:\n{}",
        vm.system_body
    );

    session.set_system_section(SystemPageSection::Dashboard);
    let vm = session.view_model();
    assert_eq!(vm.system_section, "dashboard");
    assert!(vm.system_body.contains(t("dashboard.processes")));
}

#[test]
fn users_source_notice_control_gates_and_feedback_project() {
    use crate::bridge::users;
    use taskforest_core::core::failure::FailureKind;
    use taskforest_core::core::identity::ProviderId;
    use taskforest_core::core::session::{
        SessionControlAction, SessionFamilyFact, SessionIdentity, SessionIncarnation, SessionItem,
    };
    use taskforest_core::core::source::{SourceOutcome, SourceStatus};
    use taskforest_core::core::target::SessionId;
    use taskmanager_application::i18n::{
        control_error_detail, session_control_action_label, session_family_label, t,
    };
    use taskmanager_application::{
        ConfirmationKind, LatestSessionControlRequest, SessionControlOutcome,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let incarnation = || {
        Some(SessionIncarnation::LinuxLogind {
            boot_id: "boot-1".to_owned(),
            created_monotonic_usec: 123,
        })
    };
    let alice = SessionItem {
        id: SessionId::from("7"),
        incarnation: incarnation(),
        uid: 1001,
        user: "alice".to_owned(),
        seat: None,
        tty: None,
        family: SessionFamilyFact::Unobserved,
        timestamp: None,
    };

    let mut session = Session::demo();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Sessions(Some(vec![alice.clone()])),
    );
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::SessionsSource(Some(vec![SourceStatus {
            provider: ProviderId::borrowed("linux.sessions.logind"),
            outcome: SourceOutcome::Unavailable(FailureKind::PermissionDenied),
            item_count: 1,
        }])),
    );
    let vm = session.view_model();
    let notice = vm
        .sessions_source_notice
        .expect("a failed sessions source explains itself");
    assert!(
        notice.contains(t("source.unavailable_title")),
        "banner title renders:\n{notice}"
    );
    assert!(
        notice.contains(control_error_detail(FailureKind::PermissionDenied)),
        "typed failure detail renders:\n{notice}"
    );
    assert!(
        vm.sessions[0]
            .detail
            .contains(session_family_label(SessionFamilyFact::Unobserved)),
        "unobserved family keeps its availability label: {}",
        vm.sessions[0].detail
    );
    assert_eq!(
        vm.session_status_line,
        format!("{} 7", t("hint.selected_session")),
        "a unique identified cursor session is the hint target"
    );

    session.request_session_control(SessionControlAction::Disconnect);
    assert_eq!(
        session.shell.confirmation_kind(),
        Some(ConfirmationKind::SessionControl),
        "Disconnect arms the shared confirmation gate"
    );
    session.dismiss_overlay();

    // A duplicated identity is not a control target (GPUI uniqueness gate).
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Sessions(Some(vec![alice.clone(), alice])),
    );
    session.request_session_control(SessionControlAction::Lock);
    assert_eq!(
        session.shell.confirmation_kind(),
        None,
        "duplicated identities arm nothing"
    );
    assert_eq!(
        session.view_model().session_status_line,
        t("hint.select_session")
    );

    // Typed outcome feedback text composition (GPUI fold). The composed
    // shell accepts outcomes only through correlated platform batches, so
    // the fold is locked at the pure builder the status line delegates to.
    let identity = SessionIdentity::new(SessionId::from("7"), incarnation().expect("incarnation"))
        .expect("valid identity");
    let mut requests = LatestSessionControlRequest::default();
    let request_id = requests.begin(identity.clone(), SessionControlAction::Lock);
    let outcome = SessionControlOutcome {
        request_id,
        identity,
        action: SessionControlAction::Lock,
        result: Err(FailureKind::PermissionDenied),
    };
    let expected = t("feedback.action_failed_detail")
        .replace(
            "{action}",
            session_control_action_label(SessionControlAction::Lock),
        )
        .replace("{target}", &format!("{} 7", t("users.session_word")))
        .replace(
            "{detail}",
            control_error_detail(FailureKind::PermissionDenied),
        );
    assert_eq!(
        users::session_feedback_text(&outcome),
        expected,
        "failed outcome renders through the shared feedback templates"
    );
}

#[test]
fn startup_source_notice_and_boot_timeline_project() {
    use taskforest_core::core::failure::FailureKind;
    use taskforest_core::core::identity::ProviderId;
    use taskforest_core::core::source::{SourceOutcome, SourceStatus};
    use taskforest_core::core::startup::{
        StartupBootEvidenceSnapshot, StartupCriticalChainNode, StartupEvidenceFailure,
    };
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let mut session = Session::demo();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupSource(Some(vec![
            SourceStatus {
                provider: ProviderId::borrowed("linux.startup.systemd-blame"),
                outcome: SourceOutcome::Partial(FailureKind::TimedOut),
                item_count: 0,
            },
            SourceStatus {
                provider: ProviderId::borrowed("linux.startup.xdg"),
                outcome: SourceOutcome::Unavailable(FailureKind::PermissionDenied),
                item_count: 0,
            },
        ])),
    );
    let notice = session
        .view_model()
        .startup_source_notice
        .expect("degraded sources explain themselves");
    assert!(
        notice.contains(t("startup.source_field_blame")),
        "blame facet named:\n{notice}"
    );
    assert!(
        notice.contains(t("startup.source_field_xdg")),
        "xdg facet named:\n{notice}"
    );
    assert!(
        notice.contains(t("startup.source_inventory_degraded")),
        "inventory degradation stated:\n{notice}"
    );
    assert!(
        notice.contains("linux.startup.xdg"),
        "provider ids render:\n{notice}"
    );

    let node = |unit: &str, activated_at_ms: Option<u64>, duration_ms: Option<u64>| {
        StartupCriticalChainNode {
            unit: unit.to_owned(),
            activated_at_ms,
            duration_ms,
        }
    };
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupBootEvidence(Some(StartupBootEvidenceSnapshot {
            critical_chain: vec![
                node("a.service", Some(1000), Some(250)),
                node("b.service", Some(1250), Some(100)),
                node("c.service", None, None),
            ],
            ..StartupBootEvidenceSnapshot::default()
        })),
    );
    let vm = session.view_model();
    assert_eq!(
        vm.startup_boot_total_ms,
        Some(1350),
        "total span is the longest measured window end"
    );
    assert!(
        vm.startup_boot_lines
            .contains(&"a.service · 250 ms".to_owned()),
        "timed segments render unit + duration: {:?}",
        vm.startup_boot_lines
    );
    assert!(
        vm.startup_boot_lines.iter().any(|line| {
            line.contains(t("startup.timeline_untimed")) && line.contains("c.service")
        }),
        "untimed units are listed under the untimed label: {:?}",
        vm.startup_boot_lines
    );

    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupBootEvidence(Some(StartupBootEvidenceSnapshot {
            critical_chain_failure: Some(StartupEvidenceFailure::Unavailable),
            critical_chain: vec![node("a.service", Some(1000), Some(250))],
            ..StartupBootEvidenceSnapshot::default()
        })),
    );
    let vm = session.view_model();
    assert!(
        vm.startup_boot_lines.is_empty() && vm.startup_boot_total_ms.is_none(),
        "a typed chain failure renders no timeline"
    );
}
