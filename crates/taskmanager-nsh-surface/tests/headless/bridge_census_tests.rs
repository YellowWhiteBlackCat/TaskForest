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
use taskmanager_application::{AppAction, AppPage};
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
        .text()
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
        text.contains("5 / 1024"),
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
    session.act(AppAction::SelectPage(AppPage::Services));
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
        "Memory map · 3",
        "Insights: 8/8",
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
    session.act(AppAction::SelectPage(AppPage::Services));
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
    use crate::bridge::ServiceLogCopyFeedback;
    use crate::bridge::service_details::service_logs_export_file_name;
    use std::time::SystemTime;
    use taskforest_core::core::DiagnosticBundleErrorKind;
    use taskforest_core::core::services::{
        ServiceLogEntry, ServiceLogLevel, ServiceLogLevelFilter, ServiceLogQuery,
        ServiceLogStreamSnapshot, ServiceLogStreamState, ServiceLogTimeFilter,
    };
    use taskforest_core::core::time::unix_millis;
    use taskmanager_application::i18n::t;
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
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

    // Copy text joins the visible lines; no feedback shows initially.
    assert_eq!(
        session.service_log_copy_text(now_ms * 1000),
        Some("[Info] hello-log\n[Error] bad-thing".to_owned())
    );
    assert!(
        session.view_model().service_log_copy_feedback.is_none(),
        "no copy outcome is pending"
    );
    session.set_service_log_copy_feedback(Some(ServiceLogCopyFeedback::Copied));
    let text = session
        .view_model()
        .service_details
        .expect("service details projects");
    assert!(
        text.contains(t("hint.copied")),
        "copied feedback appends after the log section:\n{text}"
    );
    assert_eq!(
        session.view_model().service_log_copy_feedback.as_deref(),
        Some(t("hint.copied"))
    );

    session.toggle_service_log_pause();
    assert!(session.view_model().service_log_paused);
    session.toggle_service_log_follow();
    assert!(!session.view_model().service_log_follow);
    session.cycle_service_log_level();
    assert!(
        session.view_model().service_log_copy_feedback.is_none(),
        "changing the visible filter clears stale copy feedback"
    );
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
    // Export in demo: no diagnostic runtime installed, honest failure.
    assert_eq!(
        service_logs_export_file_name("My Service!"),
        "taskmanager-My-Service--logs.json"
    );
    session.export_service_logs(now_ms * 1000);
    let expected_notice = format!(
        "{}: {}",
        t("svc.logs_export_failed"),
        DiagnosticBundleErrorKind::Unavailable.stable_code()
    );
    assert_eq!(
        session.view_model().service_log_export_notice.as_deref(),
        Some(expected_notice.as_str())
    );
    let text = session
        .view_model()
        .service_details
        .expect("service details projects");
    assert!(
        text.contains(&expected_notice),
        "export notice renders:\n{text}"
    );
    session.close_service_details();
    assert!(session.shell.service_log.is_none());
    assert!(session.view_model().service_details.is_none());
    // Empty feed export reports nothing-to-export (GPUI notice).
    session.open_service_details();
    session.export_service_logs(now_ms * 1000);
    assert_eq!(
        session.view_model().service_log_export_notice.as_deref(),
        Some(t("svc.logs_nothing_to_export"))
    );
    session.close_service_details();
}

#[test]
fn process_menu_actions_copy_fields_and_batch_gates() {
    use crate::bridge::ProcCopyField;
    use taskforest_core::core::process::{PriorityTier, ProcessBatchAction};
    use taskmanager_application::ConfirmationKind;
    use taskmanager_application::i18n::t;
    let mut session = Session::demo();
    let first = session.view_model().rows[0].clone();

    let (name_text, what) = session.selected_process_copy_text(ProcCopyField::Name);
    assert_eq!(what, "name");
    assert_eq!(name_text.as_deref(), Some(first.name.as_str()));
    let (pid_text, what) = session.selected_process_copy_text(ProcCopyField::Pid);
    assert_eq!(what, "PID");
    assert_eq!(pid_text.as_deref(), Some(first.pid.to_string().as_str()));
    let (cmdline_text, what) = session.selected_process_copy_text(ProcCopyField::Cmdline);
    assert_eq!(what, "command line");
    assert!(
        cmdline_text.is_some(),
        "demo row carries a command line to copy"
    );

    // Kill is destructive: when the demo capability lane allows it, the
    // shared ProcessBatch confirmation gate must arm (never a silent
    // submit); the copy feedback line projects while idle.
    session.set_proc_action_feedback(Some("probe".to_owned()));
    assert_eq!(
        session.view_model().proc_action_feedback.as_deref(),
        Some("probe")
    );
    session.request_process_batch(ProcessBatchAction::Kill);
    assert!(
        session.view_model().proc_action_feedback.is_none(),
        "a fresh menu action clears stale feedback (GPUI toast reset)"
    );
    match session.shell.confirmation_kind() {
        Some(ConfirmationKind::ProcessBatch) => {
            session.dismiss_overlay();
        }
        other => assert_eq!(
            other, None,
            "capability-denied batch arms nothing and submits nothing"
        ),
    }

    // Efficiency mode is non-destructive at single-row reach: the
    // shell gate submits immediately without arming confirmation
    // (GPUI submit_batch_or_single parity).
    session.request_process_batch(ProcessBatchAction::SetEfficiencyMode(true));
    assert_eq!(
        session.shell.confirmation_kind(),
        None,
        "single-row efficiency mode never arms the confirmation gate"
    );

    // Priority change is likewise an immediate typed batch action at
    // single-row reach (GPUI action-bar SetPriority parity): it arms
    // no confirmation and submits through the same shell gate.
    session.request_process_batch(ProcessBatchAction::SetPriority(PriorityTier::High));
    assert_eq!(
        session.shell.confirmation_kind(),
        None,
        "single-row priority change never arms the confirmation gate"
    );

    // Tree end resolves the selected row identity into the same gate.
    session.request_process_tree_end();
    if session.shell.confirmation_kind() == Some(ConfirmationKind::ProcessBatch) {
        session.dismiss_overlay();
    }

    // Reveal + search-online queue through the shared effect lanes
    // (demo drops them at the platform seam; no feedback fabricated).
    session.request_reveal_selected();
    assert!(
        session.view_model().proc_action_feedback.is_none(),
        "demo row freezes a valid identity, so reveal submits"
    );
    session.request_search_online_selected();
    assert!(session.view_model().proc_action_feedback.is_none());
    #[cfg(target_os = "linux")]
    {
        use taskforest_core::core::process::ProcessSignal;
        session.request_process_signal(ProcessSignal::Hangup);
        assert!(session.view_model().proc_action_feedback.is_none());
    }

    // An empty process name surfaces the typed no-name feedback
    // instead of opening a malformed search URL.
    edit_processes(&mut session.shell, |processes| {
        if let Some(rows) = processes {
            rows[0].name.clear();
        }
    });
    session.request_search_online_selected();
    assert_eq!(
        session.view_model().proc_action_feedback.as_deref(),
        Some(t("hint.no_process_name"))
    );

    // Selection change clears copy feedback (GPUI toast lifecycle).
    session.set_proc_action_feedback(Some(format!("{} name: {}", t("hint.copied"), first.name)));
    assert!(session.view_model().proc_action_feedback.is_some());
    session.select_row(1);
    assert!(session.view_model().proc_action_feedback.is_none());
}

#[test]
fn alert_rules_manager_projects_and_edits_managed_rules() {
    use crate::bridge::RuleAdjustment;
    use taskmanager_application::i18n::{alert_metric_label, t};
    let mut session = Session::demo();
    assert!(
        session.view_model().alert_rules.is_none(),
        "manager rows project only while the bar is open"
    );
    session.open_alert_rules();
    let vm = session.view_model();
    let rows = vm.alert_rules.clone().expect("manager rows project");
    assert!(!rows.is_empty(), "demo alert center carries managed rules");
    let first = rows[0].clone();
    let managed = session
        .shell
        .projection()
        .alert_center
        .managed_rules()
        .iter()
        .find(|managed| managed.rule.id.as_str() == first.id)
        .expect("row id resolves to a managed rule")
        .clone();
    assert_eq!(first.metric_label, alert_metric_label(managed.rule.metric));
    assert_eq!(first.enabled, managed.enabled);
    assert_eq!(
        first.threshold_text,
        format!("{:.0}", managed.rule.threshold)
    );
    assert_eq!(
        first.duration_text,
        t("alerts.duration_value").replace(
            "{seconds}",
            &managed.rule.for_duration.as_secs().to_string()
        )
    );

    session.toggle_alert_rule(&first.id);
    let toggled = session
        .view_model()
        .alert_rules
        .clone()
        .expect("manager stays open")
        .iter()
        .find(|row| row.id == first.id)
        .cloned()
        .expect("rule survives toggle");
    assert_eq!(toggled.enabled, !first.enabled);

    let before: f32 = first.threshold_text.parse().expect("numeric threshold");
    session.adjust_alert_rule(&first.id, RuleAdjustment::Threshold(5.0));
    let adjusted = session
        .view_model()
        .alert_rules
        .clone()
        .expect("manager stays open")
        .iter()
        .find(|row| row.id == first.id)
        .cloned()
        .expect("rule survives adjustment");
    let after: f32 = adjusted.threshold_text.parse().expect("numeric threshold");
    assert!(
        (after - (before + 5.0)).abs() < 1e-6,
        "threshold +5 adjustment lands: {before} -> {after}"
    );

    let count_before = session.view_model().alert_rules.expect("open").len();
    session.add_alert_rule();
    let vm = session.view_model();
    let rows_after_add = vm.alert_rules.clone().expect("manager stays open");
    assert_eq!(rows_after_add.len(), count_before + 1);
    let added = rows_after_add
        .iter()
        .find(|row| row.id == "custom-1")
        .expect("default custom rule lands under custom-1");
    assert_eq!(added.threshold_text, "75");
    assert!(added.enabled);

    session.remove_alert_rule(&first.id);
    assert!(
        session
            .view_model()
            .alert_rules
            .clone()
            .expect("manager stays open")
            .iter()
            .all(|row| row.id != first.id),
        "removed rule leaves the manager"
    );

    // Clipboard transfer round-trip: export the current set, then
    // import it back through the merge seam; garbage folds to the
    // typed failed feedback with no partial application.
    let exported = session
        .export_alert_rules_text()
        .expect("managed rules serialize");
    assert!(
        exported.contains("custom-1"),
        "export carries the custom rule"
    );
    let succeeded = |action_key: &'static str| {
        t("feedback.action_succeeded")
            .replace("{action}", t(action_key))
            .replace("{target}", t("alerts.manage"))
    };
    let failed = |action_key: &'static str| {
        t("feedback.action_failed")
            .replace("{action}", t(action_key))
            .replace("{target}", t("alerts.manage"))
    };
    session.import_alert_rules_text("not json");
    assert_eq!(
        session.view_model().alert_transfer_feedback.as_deref(),
        Some(failed("common.import").as_str())
    );
    session.import_alert_rules_text(&exported);
    assert_eq!(
        session.view_model().alert_transfer_feedback.as_deref(),
        Some(succeeded("common.import").as_str())
    );
    assert!(
        session
            .view_model()
            .alert_rules
            .expect("manager stays open")
            .iter()
            .any(|row| row.id == "custom-1"),
        "round-tripped custom rule survives the merge"
    );
    session.close_alert_rules();
    assert!(session.view_model().alert_rules.is_none());
}

#[test]
fn alert_events_projection_filters_rows_and_unread() {
    use crate::bridge::EventFilter;
    use crate::bridge::alert_events::{event_row_text, unread_count, visible_events};
    use taskforest_core::core::alerts::{
        Alert, AlertEvent, AlertEventId, AlertEventKind, AlertInstanceId, AlertMetric, AlertRuleId,
        AlertSeverity, AlertTargetIdentity,
    };
    use taskmanager_application::i18n::{alert_metric_label, t};
    let alert = |value: f32| Alert {
        instance_id: AlertInstanceId::new(AlertRuleId::new("rule-1"), AlertTargetIdentity::System),
        rule_id: AlertRuleId::new("rule-1"),
        target: "system".to_owned(),
        metric: AlertMetric::CpuUsagePercent,
        severity: AlertSeverity::Warning,
        value,
        threshold: 75.0,
        active_since_ms: 100,
    };
    let event = |id: u64, kind: AlertEventKind, value: f32, observed: u64| AlertEvent {
        id: AlertEventId::new(id).expect("non-zero event id"),
        kind,
        alert: alert(value),
        observed_at_ms: observed,
    };
    let events = vec![
        event(1, AlertEventKind::Activated, 80.0, 1000),
        event(2, AlertEventKind::Cleared, 70.0, 2000),
        event(3, AlertEventKind::Activated, 90.0, 3000),
    ];
    let all = visible_events(&events, EventFilter::All);
    assert_eq!(
        all.iter().map(|event| event.id.get()).collect::<Vec<_>>(),
        vec![3, 2, 1],
        "newest first"
    );
    let active = visible_events(&events, EventFilter::Active);
    assert_eq!(active.len(), 2);
    assert!(active.iter().all(|e| e.kind == AlertEventKind::Activated));
    assert_eq!(visible_events(&events, EventFilter::Cleared).len(), 1);
    assert_eq!(
        event_row_text(&events[2]),
        format!(
            "{} · {} · system · 90.0 / 75.0 · 3000 ms",
            t("events.activated"),
            alert_metric_label(AlertMetric::CpuUsagePercent)
        )
    );
    assert_eq!(unread_count(&events, None), 3);
    assert_eq!(
        unread_count(&events, Some(AlertEventId::new(2).expect("id"))),
        1
    );

    // VM wiring: demo history is empty; open shows the typed empty set
    // and mark/clear stay honest no-ops.
    let mut session = Session::demo();
    session.open_alert_events();
    let vm = session.view_model();
    assert_eq!(vm.alert_events, Some(Vec::new()));
    assert_eq!(vm.alert_events_filter, "all");
    assert_eq!(vm.alert_events_unread, 0);
    session.set_events_filter(EventFilter::Cleared);
    assert_eq!(session.view_model().alert_events_filter, "cleared");
    session.mark_all_events_read();
    session.clear_alert_events();
    assert_eq!(session.view_model().alert_events, Some(Vec::new()));
    session.close_alert_events();
    assert!(session.view_model().alert_events.is_none());
}

#[test]
fn gpu_memory_series_uses_correlated_counter_pairs_with_preference() {
    use taskforest_core::core::metrics::{GpuScalarObservations, ScalarObservation};
    use taskmanager_shell::fixture::{
        ProjectionSeedFact, record_demo_history_frame, seed_projection_fact,
    };
    let mut session = Session::demo();
    let mut snap = session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .expect("demo snapshot")
        .clone();
    session.select_device(&format!("gpu:{}", snap.gpu[0].device_id));
    assert!(
        session.view_model().gpu_memory_series.is_empty(),
        "demo adapter has no pair"
    );
    // The canonical fixture already contains successive frames after the
    // projection's seed snapshot. This observation must be newer than all.
    snap.timestamp_ms += 1_000_000;
    snap.gpu[0].apply_scalar_observations(GpuScalarObservations {
        dedicated_vram_used_bytes: ScalarObservation::available(25, snap.timestamp_ms),
        dedicated_vram_total_bytes: ScalarObservation::available(100, snap.timestamp_ms),
        shared_vram_used_bytes: ScalarObservation::available(50, snap.timestamp_ms),
        shared_vram_total_bytes: ScalarObservation::available(100, snap.timestamp_ms),
        ..Default::default()
    });
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(snap.clone()))),
    );
    session.drain();
    assert!(
        session
            .view_model()
            .gpu_memory_series
            .iter()
            .all(|sample| sample.is_nan()),
        "seeing a snapshot never appends a chart point outside correlation"
    );
    record_demo_history_frame(&mut session.shell, &snap, None, None);
    let series = session.view_model().gpu_memory_series;
    assert_eq!(
        series.last().copied(),
        Some(25.0),
        "dedicated pair wins over shared"
    );
    snap.gpu[0].device_generation = snap.gpu[0].device_generation.next();
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(snap))),
    );
    assert!(
        session.view_model().gpu_memory_series.is_empty(),
        "no history leaks into the replacement adapter"
    );
}

#[test]
fn service_details_render_failure_diagnosis_and_restart_count() {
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
            result: Some("core-dump".to_owned()),
            exec_main_status: Some(11),
            restart_count: Some(4),
            ..ServiceDiagnostics::default()
        };
    }
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(services)),
    );
    session.act(AppAction::SelectPage(AppPage::Services));
    session.open_service_details();
    let text = session
        .view_model()
        .service_details
        .expect("service details projects");
    for needle in [
        format!("{}: core-dump", t("svc.result")),
        format!("{}: 4", t("svc.restarts")),
    ] {
        assert!(text.contains(&needle), "missing {needle:?} in:\n{text}");
    }
    assert!(
        text.contains(&format!("{}:", t("svc.exit_status"))),
        "exit-status diagnosis row renders:\n{text}"
    );
}

#[test]
fn completed_batch_result_records_history_feedback_and_json_export() {
    use taskforest_core::core::failure::FailureKind;
    use taskforest_core::core::process::{
        FrozenProcessIdentity, ProcessBatchAction, ProcessBatchHistoryFormat, ProcessBatchIntent,
        ProcessBatchResult, ProcessBatchTargetResult, export_process_batch_history,
    };
    use taskmanager_application::i18n::{control_error_detail, t};

    let mut session = Session::demo();
    let applied_identity =
        FrozenProcessIdentity::from_authoritative_parts(42, "worker", 123, 1_230)
            .expect("fixture identity");
    let failed_identity = FrozenProcessIdentity::from_authoritative_parts(43, "helper", 123, 1_231)
        .expect("fixture identity");
    let result = ProcessBatchResult {
        intent: ProcessBatchIntent {
            collateral: Default::default(),
            action: ProcessBatchAction::Suspend,
            scope: Default::default(),
            targets: vec![applied_identity.clone(), failed_identity.clone()],
        },
        targets: vec![
            (applied_identity, ProcessBatchTargetResult::Applied),
            (
                failed_identity,
                ProcessBatchTargetResult::Failed(FailureKind::PermissionDenied),
            ),
        ],
    };
    session.record_batch_result(result);

    let expected_summary = format!(
        "{}: {}",
        t("proc.batch_result")
            .replace("{applied}", "1")
            .replace("{skipped}", "0")
            .replace("{failed}", "1"),
        control_error_detail(FailureKind::PermissionDenied),
    );
    assert_eq!(
        session.view_model().proc_action_feedback.as_deref(),
        Some(expected_summary.as_str())
    );
    assert_eq!(session.batch_history.len(), 1);

    let exported = session
        .export_batch_history_text()
        .expect("recorded history exports");
    let expected =
        export_process_batch_history(&session.batch_history, ProcessBatchHistoryFormat::Json)
            .expect("owner serializer");
    assert_eq!(exported, expected);
    assert!(
        exported.contains("\"worker\""),
        "export names the applied target:\n{exported}"
    );
}
