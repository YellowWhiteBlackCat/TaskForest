use super::Session;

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
    use taskmanager_application::system_timeline::{
        SystemHistoryWindow, SystemPageSection, TimelineMetric, TimelineSelection,
        TimelineStatistic,
    };
    use taskmanager_shell::presentation::system_information::groups;
    use taskmanager_ui_contract::presentation::dashboard::MetricPaging;
    let mut session = Session::demo();
    let vm = session.view_model();
    assert_eq!(
        vm.system_section, "dashboard",
        "GPUI section default is Dashboard"
    );
    assert_eq!(
        vm.dashboard_window, "history-15m",
        "GPUI dashboard window default is FifteenMinutes"
    );
    assert!(
        !vm.dashboard_coverage.is_empty(),
        "coverage line renders for the active window"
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

    session.set_dashboard_window(SystemHistoryWindow::SixtyMinutes);
    let vm = session.view_model();
    assert_eq!(vm.dashboard_window, "history-60m");
    assert!(
        vm.system_body.contains(t("dashboard.processes")),
        "readouts follow the selected window:\n{}",
        vm.system_body
    );

    // Metric paging: two visible metrics per page (owner window rule).
    let vm = session.view_model();
    assert_eq!(vm.dashboard_visible_metrics, vec!["cpu", "memory"]);
    assert!(!vm.dashboard_can_page_previous);
    assert!(vm.dashboard_can_page_next);
    assert_eq!(vm.dashboard_selection_metric, "cpu");
    assert!(vm.dashboard_selection_latest);
    session.page_dashboard_metrics(MetricPaging::Next);
    let vm = session.view_model();
    assert_eq!(vm.dashboard_visible_metrics, vec!["disk", "network"]);
    assert!(vm.dashboard_can_page_previous);
    assert!(!vm.dashboard_can_page_next);
    assert!(
        vm.system_body.contains(t("dashboard.disk_io"))
            && !vm.system_body.contains(t("common.cpu")),
        "readout lines follow the visible metric window:\n{}",
        vm.system_body
    );
    session.set_dashboard_selection(TimelineSelection::new(
        TimelineMetric::Network,
        TimelineStatistic::Peak,
    ));
    let vm = session.view_model();
    assert_eq!(vm.dashboard_selection_metric, "network");
    assert!(!vm.dashboard_selection_latest);
    session.page_dashboard_metrics(MetricPaging::Previous);
    assert_eq!(
        session.view_model().dashboard_visible_metrics,
        vec!["cpu", "memory"]
    );
}

#[test]
fn directory_usage_controls_project_mounts_scanning_and_drill() {
    use taskforest_core::core::metrics::{
        DiskPartition, DiskPartitionScalarObservations, ScalarObservation,
    };
    use taskforest_core::core::{
        DeviceState, DirectoryScanId, DirectoryScanStatus, DirectoryScanTotals,
        DirectoryUsageEntry, DirectoryUsageSnapshot,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    const GIB: u64 = 1_073_741_824;
    let mut session = Session::demo();
    let mut snap = (*session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .expect("demo snapshot"))
    .clone();
    let ts = 1_785_292_800_000;
    let mut root = DiskPartition::new("nvme0n1p1");
    root.mount_point = "/".to_owned();
    root.fs_type = "ext4".to_owned();
    root.device_state = DeviceState::healthy(ts);
    root.apply_scalar_observations(DiskPartitionScalarObservations {
        capacity_bytes: ScalarObservation::available(100 * GIB, ts),
        used_bytes: ScalarObservation::available(40 * GIB, ts),
        free_bytes: ScalarObservation::available(60 * GIB, ts),
    });
    snap.disks[0].partitions = vec![root];
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(snap))),
    );
    let disk_key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("disk:"))
        .map(|row| row.key.clone())
        .expect("demo disk row");
    session.select_device(&disk_key);

    let entry = |path: &str, depth: u32| DirectoryUsageEntry {
        path: path.to_owned(),
        depth,
        size_bytes: ScalarObservation::available(50 * GIB, 10),
        file_count: ScalarObservation::available(100, 10),
        unreadable: None,
    };
    let seed_snapshot = |session: &mut Session, status: DirectoryScanStatus| {
        seed_projection_fact(
            &mut session.shell,
            ProjectionSeedFact::DirectoryUsage(Some(DirectoryUsageSnapshot {
                scan_id: DirectoryScanId::new(1),
                root: "/".to_owned(),
                status,
                entries: vec![entry("", 0), entry("proc", 1)],
                totals: DirectoryScanTotals::fresh(10),
            })),
        );
    };

    // Idle/no snapshot: mounts are scan targets, nothing running.
    let vm = session.view_model();
    assert_eq!(vm.disk_usage_mounts, vec!["/".to_owned()]);
    assert!(!vm.disk_usage_scanning);
    assert!(vm.disk_usage_entries.is_empty());

    seed_snapshot(&mut session, DirectoryScanStatus::Completed);
    let vm = session.view_model();
    assert!(!vm.disk_usage_scanning);
    assert_eq!(vm.disk_usage_entries.len(), 2);
    assert_eq!(
        vm.disk_usage_entries[0].drill_root, None,
        "the scan root row itself never drills"
    );
    assert_eq!(
        vm.disk_usage_entries[1].drill_root.as_deref(),
        Some("//proc"),
        "drill root joins snapshot root + entry path (GPUI spelling)"
    );
    assert_eq!(
        vm.disk_usage_entries[1].label, "proc",
        "entry label renders its path"
    );

    seed_snapshot(&mut session, DirectoryScanStatus::Scanning);
    let vm = session.view_model();
    assert!(vm.disk_usage_scanning, "running scan offers Cancel");
    assert!(
        vm.disk_usage_entries
            .iter()
            .all(|entry| entry.drill_root.is_none()),
        "drilling mid-scan would discard progress (GPUI gate)"
    );

    // Demo has no platform client: submissions are honest no-ops and
    // never fabricate scan state.
    session.start_directory_scan("/".to_owned());
    session.cancel_directory_scan();
    assert!(session.view_model().disk_usage_scanning);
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
        vm.startup_boot_segments.len() == 2
            && vm.startup_boot_segments[0].unit == "a.service"
            && vm.startup_boot_segments[0].duration_ms == 250
            && (vm.startup_boot_segments[0].fraction - 250.0 / 1350.0).abs() < 1e-6
            && vm.startup_boot_segments[1].unit == "b.service"
            && vm.startup_boot_segments[1].duration_ms == 100,
        "graphical segments carry unit/duration/owner fraction: {:?}",
        vm.startup_boot_segments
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
        vm.startup_boot_lines.is_empty()
            && vm.startup_boot_total_ms.is_none()
            && vm.startup_boot_segments.is_empty(),
        "a typed chain failure renders no timeline"
    );
}

#[test]
fn source_notice_retryable_flags_follow_owner_policy() {
    use taskforest_core::core::failure::FailureKind;
    use taskforest_core::core::identity::ProviderId;
    use taskforest_core::core::source::{SourceOutcome, SourceStatus};
    use taskmanager_application::RefreshRequest;
    use taskmanager_application::i18n::t;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let mut session = Session::demo();
    let source = |kind: FailureKind| {
        vec![SourceStatus {
            provider: ProviderId::borrowed("linux.sessions.logind"),
            outcome: SourceOutcome::Unavailable(kind),
            item_count: 1,
        }]
    };

    // TimedOut retries later: the Refresh affordance is honest.
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::SessionsSource(Some(source(FailureKind::TimedOut))),
    );
    let vm = session.view_model();
    assert!(vm.sessions_source_notice.is_some());
    assert!(
        vm.sessions_source_retryable,
        "timed-out notices offer Refresh"
    );
    assert!(
        !vm.sessions_source_notice
            .expect("notice renders")
            .contains(t("source.retry_after_change")),
        "retryable notices carry no retry-after-change line"
    );

    // PermissionDenied needs a capability change: no Refresh loop.
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::SessionsSource(Some(source(FailureKind::PermissionDenied))),
    );
    let vm = session.view_model();
    assert!(!vm.sessions_source_retryable);
    assert!(
        vm.sessions_source_notice
            .expect("notice renders")
            .contains(t("source.retry_after_change"))
    );

    // Startup sources share the same owner retry policy.
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupSource(Some(vec![SourceStatus {
            provider: ProviderId::borrowed("linux.startup.xdg"),
            outcome: SourceOutcome::Partial(FailureKind::TimedOut),
            item_count: 0,
        }])),
    );
    assert!(session.view_model().startup_source_retryable);

    // The retry action drives the shared shell refresh lane (demo: no-op).
    session.request_refresh(RefreshRequest::Sessions);
    session.request_refresh(RefreshRequest::Startup);
}

#[test]
fn applications_status_filter_narrows_rows_through_the_shell() {
    use taskmanager_shell::ProcessStatusFilter;
    let mut session = Session::demo();
    let all_rows = session.view_model().rows.len();
    assert!(all_rows > 0, "demo fixture carries processes");
    assert_eq!(
        session.view_model().proc_status_filter,
        ProcessStatusFilter::All.key()
    );
    assert_eq!(
        Session::failed("down".to_owned())
            .view_model()
            .proc_status_filter,
        ProcessStatusFilter::All.key(),
        "the failed projection defaults to the All bucket"
    );

    // Pick a present-state bucket from the fixture itself rather than
    // assuming which states the demo carries.
    let present = session
        .shell
        .visible_processes()
        .iter()
        .map(|process| ProcessStatusFilter::classify(&process.status))
        .find(|filter| *filter != ProcessStatusFilter::All)
        .expect("demo fixture carries a classified process state");
    session.set_process_status_filter(present);
    let vm = session.view_model();
    assert_eq!(vm.proc_status_filter, present.key());
    let visible = session.shell.visible_processes();
    assert_eq!(vm.rows.len(), visible.len());
    assert!(
        visible
            .iter()
            .all(|process| present.matches(&process.status)),
        "every visible row belongs to the selected bucket"
    );

    session.set_process_status_filter(ProcessStatusFilter::All);
    let restored = session.view_model();
    assert_eq!(restored.proc_status_filter, ProcessStatusFilter::All.key());
    assert_eq!(restored.rows.len(), all_rows);
}

#[test]
fn saved_views_panel_applies_saves_removes_and_transfers() {
    use taskmanager_application::AppPage;
    use taskmanager_application::i18n::t;
    use taskmanager_shell::saved_views::{
        SavedViewImportSummary, SavedViewTransferFeedback, feedback_text,
    };
    use taskmanager_shell::{ProcessStatusFilter, SortCol, SortDir};
    let mut session = Session::demo();
    assert!(session.view_model().saved_views.is_none());
    session.open_saved_views();
    let rows = session.view_model().saved_views.expect("panel open");
    assert_eq!(rows.len(), 3, "the three built-in presets review");
    assert_eq!(rows[0].title, t("saved_views.cpu_hotspots"));
    assert_eq!(rows[1].title, t("saved_views.running_tree"));
    assert_eq!(rows[2].title, t("saved_views.memory_heavy"));
    assert!(rows.iter().all(|row| row.built_in));
    assert!(rows[1].detail.contains(t("saved_views.running")));
    assert!(rows[0].detail.contains(SortCol::Cpu.label()));
    assert!(rows[0].detail.ends_with('↓'));
    assert!(rows[0].hidden_text.contains('0'));

    // Applying the Running preset drives filter + absolute sort,
    // marks columns configured, dismisses the panel, and navigates.
    session.apply_saved_view(2);
    assert_eq!(
        session.shell.process_status_filter,
        ProcessStatusFilter::Running
    );
    assert_eq!(session.shell.process_sort.0, SortCol::Cpu);
    assert_eq!(session.shell.process_sort.1, SortDir::Desc);
    assert!(session.view_model().saved_views.is_none());
    assert_eq!(session.shell.page(), AppPage::Applications);
    assert!(session.config_snapshot.process_hidden_columns_configured);

    // Save current: Sleeping + Memory ascending + Swap hidden.
    session.set_process_status_filter(ProcessStatusFilter::Sleeping);
    session.shell.set_sort_column(SortCol::Memory);
    session.shell.process_sort.1 = SortDir::Asc;
    session.mutate_config(|config| {
        config.process_hidden_columns = vec!["Swap".to_owned()];
        config.process_hidden_columns_configured = true;
    });
    session.open_saved_views();
    session.save_current_saved_view();
    let rows = session
        .view_model()
        .saved_views
        .clone()
        .expect("panel stays open after save");
    assert_eq!(rows.len(), 4);
    assert!(!rows[0].built_in, "user views review first");
    assert_eq!(
        rows[0].title,
        t("saved_views.custom_name").replace("{index}", "1")
    );
    assert!(rows[0].detail.contains(t("saved_views.sleeping")));
    assert!(rows[0].detail.ends_with('↑'));
    assert!(rows[0].hidden_text.contains('1'));
    assert_eq!(session.config_snapshot.saved_process_views.len(), 1);
    assert_eq!(
        session.config_snapshot.saved_process_views[0].name,
        rows[0].title
    );

    // Applying the custom preset restores its hidden-column set.
    let custom_id = rows[0].id;
    session.apply_saved_view(custom_id);
    assert_eq!(
        session.config_snapshot.process_hidden_columns,
        vec!["Swap".to_owned()]
    );
    assert!(
        session
            .columns()
            .iter()
            .all(|column| column.token != "Swap")
    );
    assert_eq!(
        session.shell.process_status_filter,
        ProcessStatusFilter::Sleeping
    );

    // Removal drops the custom view and its persisted projection;
    // built-in removal is a no-op.
    session.open_saved_views();
    session.remove_saved_view(custom_id);
    assert_eq!(
        session.view_model().saved_views.as_ref().map(Vec::len),
        Some(3)
    );
    assert!(session.config_snapshot.saved_process_views.is_empty());
    session.remove_saved_view(1);
    assert_eq!(
        session.view_model().saved_views.as_ref().map(Vec::len),
        Some(3)
    );

    // Transfer: re-save, export, import into a fresh session.
    session.save_current_saved_view();
    let exported = session.export_saved_views_text().expect("export");
    let mut other = Session::demo();
    other.import_saved_views_text(&exported);
    other.open_saved_views();
    let imported = other.view_model().saved_views.expect("rows");
    assert_eq!(imported.len(), 4);
    assert!(imported.iter().any(|row| !row.built_in));
    assert_eq!(
        other.view_model().saved_view_transfer_feedback.as_deref(),
        Some(
            feedback_text(SavedViewTransferFeedback::Imported(
                SavedViewImportSummary {
                    imported: 1,
                    renamed: 0
                }
            ))
            .as_str()
        )
    );
    other.import_saved_views_text("not json");
    assert_eq!(
        other.view_model().saved_view_transfer_feedback.as_deref(),
        Some(feedback_text(SavedViewTransferFeedback::ImportInvalid).as_str())
    );
}

#[test]
fn saved_views_restore_from_config_snapshot_preserves_identity() {
    use std::collections::HashSet;
    use std::sync::Arc;
    use taskforest_core::config::Config;
    use taskmanager_shell::saved_views::{SavedViewPreset, preset_to_config};
    use taskmanager_shell::{ProcessStatusFilter, SortCol};
    let mut session = Session::demo();
    let custom = SavedViewPreset {
        id: 0,
        name_key: None,
        custom_name: "Triage".to_owned(),
        built_in: false,
        filter: ProcessStatusFilter::Zombie,
        sort_col: SortCol::Pid,
        sort_asc: true,
        hidden_cols: HashSet::new(),
    };
    let config = Config {
        saved_process_views: vec![preset_to_config(&custom).expect("custom preset wires")],
        ..Default::default()
    };
    session.apply_config_snapshot(Arc::new(config.clone()));
    session.open_saved_views();
    let rows = session.view_model().saved_views.expect("rows");
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].title, "Triage");
    let id_before = rows[0].id;
    assert_ne!(id_before, 0);
    session.apply_config_snapshot(Arc::new(config));
    let rows = session.view_model().saved_views.expect("rows");
    assert_eq!(rows[0].id, id_before, "republication preserves identity");
}

#[test]
fn startup_boot_segments_carry_baseline_deltas_only_with_a_baseline() {
    use taskforest_core::core::startup::{
        BootTimeline, DEFAULT_BOOT_TIMELINE_MAX_SEGMENTS, DEFAULT_BOOT_TIMELINE_MAX_UNTIMED,
        StartupBootEvidenceSnapshot, StartupCriticalChainNode,
    };
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let node = |unit: &str, offset: u64, duration: u64| StartupCriticalChainNode {
        unit: unit.to_owned(),
        activated_at_ms: Some(offset),
        duration_ms: Some(duration),
    };
    let seed_current = |session: &mut Session| {
        seed_projection_fact(
            &mut session.shell,
            ProjectionSeedFact::StartupBootEvidence(Some(StartupBootEvidenceSnapshot {
                critical_chain: vec![
                    node("slow.service", 0, 900),
                    node("fast.service", 100, 300),
                    node("same.service", 200, 500),
                    node("new.service", 300, 120),
                ],
                ..StartupBootEvidenceSnapshot::default()
            })),
        );
    };
    let mut session = Session::demo();
    seed_current(&mut session);
    let vm = session.view_model();
    assert_eq!(vm.startup_boot_segments.len(), 4);
    assert!(
        vm.startup_boot_segments
            .iter()
            .all(|segment| segment.delta_ms.is_none()),
        "no baseline: no fabricated deltas: {:?}",
        vm.startup_boot_segments
    );

    let previous = [
        node("slow.service", 0, 600),
        node("fast.service", 100, 450),
        node("same.service", 200, 500),
    ];
    session.startup_boot_baseline = Some(BootTimeline::from_critical_chain(
        &previous,
        DEFAULT_BOOT_TIMELINE_MAX_SEGMENTS,
        DEFAULT_BOOT_TIMELINE_MAX_UNTIMED,
    ));
    let vm = session.view_model();
    let by_unit = |unit: &str| {
        vm.startup_boot_segments
            .iter()
            .find(|segment| segment.unit == unit)
            .unwrap_or_else(|| panic!("{unit} segment"))
            .delta_ms
    };
    assert_eq!(by_unit("slow.service"), Some(300), "slower boot: +300 ms");
    assert_eq!(by_unit("fast.service"), Some(-150), "faster boot: -150 ms");
    assert_eq!(by_unit("same.service"), Some(0), "unchanged unit: 0 ms");
    assert_eq!(
        by_unit("new.service"),
        None,
        "a first-appearance unit has no honest comparison"
    );
}

#[test]
fn hardware_body_carries_gpui_section_facts_beyond_owner_groups() {
    use taskforest_core::core::metrics::{DiskMetrics, GpuMetrics};
    use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_application::{i18n::t, truncate_text};
    use taskmanager_shell::fixture::{edit_hardware, edit_snapshot};
    use taskmanager_shell::presentation::gigahertz;
    let mut session = Session::demo();
    let long_cmdline = "x".repeat(120);
    edit_hardware(&mut session.shell, |hardware| {
        let hardware = hardware.as_mut().expect("demo hardware");
        hardware.kernel_modules_count = Some(421);
        hardware.kernel_cmdline = Some(long_cmdline.clone());
        hardware.product_name = Some("DemoBoard 3000".to_owned());
        hardware.chipset = Some("DemoChipset Z".to_owned());
        hardware.firmware_vendor = Some("DemoFirmware".to_owned());
        hardware.firmware_version = Some("1.2.3".to_owned());
        hardware.secure_boot = Some(true);
        hardware.sockets = Some(2);
        hardware.base_freq_mhz = Some(3400);
    });
    edit_snapshot(&mut session.shell, |snapshot| {
        let snapshot = snapshot.as_mut().expect("demo snapshot");
        snapshot.cpu.l1d_cache_kb = Some(48);
        let mut disk = DiskMetrics::default();
        disk.model = "DemoSSD 990".to_owned();
        disk.disk_type = "NVMe".to_owned();
        disk.serial = Some("DSN-1".to_owned());
        snapshot.disks = vec![disk];
        let mut gpu = GpuMetrics::default();
        gpu.marketing_name = Some("DemoRTX 9000".to_owned());
        gpu.brand = "DemoBrand".to_owned();
        gpu.pci_slot = Some("0000:01:00.0".to_owned());
        snapshot.gpu = vec![gpu];
    });
    session.set_system_section(SystemPageSection::Hardware);
    let body = session.view_model().system_body;
    for needle in [
        t("system.section.device").to_owned(),
        format!("{}: 421", t("system.kernel_modules")),
        format!(
            "{}: {}",
            t("system.boot_args"),
            truncate_text(&long_cmdline, 80)
        ),
        format!("{}: DemoBoard 3000", t("system.model")),
        format!("{}: DemoChipset Z", t("system.field.chipset")),
        format!("{}: DemoFirmware 1.2.3", t("system.firmware")),
        format!("{}: {}", t("system.secure_boot"), t("common.enabled")),
        t("system.section.cpu").to_owned(),
        format!("{}: 2", t("common.sockets")),
        format!("{}: {}", t("system.base_clock"), gigahertz(3400.0)),
        format!(
            "{}: {}",
            t("common.l1_data_cache"),
            UnitPreferences::default().format_quantity(48 * 1024, QuantityFamily::Memory, false)
        ),
        t("system.section.storage").to_owned(),
        "DemoSSD 990 · NVMe".to_owned(),
        format!("{}: DSN-1", t("disk.serial")),
        t("system.section.graphics").to_owned(),
        "DemoRTX 9000 · DemoBrand".to_owned(),
        format!("{}: 0000:01:00.0", t("system.graphics_slot")),
    ] {
        assert!(body.contains(&needle), "missing {needle:?} in:\n{body}");
    }
}

#[test]
fn hardware_body_renders_smbios_inventory_and_npu_rows_when_seeded() {
    use taskforest_core::core::npu::{
        NpuDevice, NpuEngineKind, NpuEngineUsage, NpuInventorySnapshot, NpuMemoryReport,
    };
    use taskforest_core::core::{DeviceGeneration, DeviceId, ScalarObservation};
    use taskmanager_application::i18n::t;
    use taskmanager_application::system_timeline::SystemPageSection;
    use taskmanager_shell::fixture::smbios_memory::seed_shell_memory_inventory;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    use taskmanager_shell::presentation::observed_percentage;
    let mut session = Session::demo();
    session.set_system_section(SystemPageSection::Hardware);
    let body = session.view_model().system_body;
    assert!(
        !body.contains(t("system.memory_inventory")),
        "closed SMBIOS lane paints no inventory group:\n{body}"
    );

    seed_shell_memory_inventory(&mut session.shell);
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::NpuInventory(Some(NpuInventorySnapshot::discovered(
            vec![NpuDevice {
                device_id: DeviceId::new("accel:nsh0"),
                device_generation: DeviceGeneration::new(1),
                brand: Some("NSH Neural".into()),
                driver: Some("nsh_npu".into()),
                utilization_pct: ScalarObservation::available(42.0, 1_000),
                engines: vec![NpuEngineUsage {
                    kind: NpuEngineKind::Matrix,
                    utilization_pct: ScalarObservation::available(37.0, 1_000),
                }],
                memory: NpuMemoryReport {
                    dedicated_total_bytes: ScalarObservation::available(0, 1_000),
                    shared_total_bytes: ScalarObservation::unavailable(
                        taskforest_core::core::failure::FailureKind::Unsupported,
                    ),
                    sram_total_bytes: ScalarObservation::available(32 * 1024 * 1024, 1_000),
                },
            }],
            1_000,
        ))),
    );
    let body = session.view_model().system_body;
    for needle in [
        t("system.memory_inventory").to_owned(),
        t("system.memory_slots").to_owned(),
        "EXAMPLE-DDR5-16G-SODIMM".to_owned(),
        "NSH Neural (nsh_npu)".to_owned(),
        observed_percentage(Some(42.0)),
    ] {
        assert!(body.contains(&needle), "missing {needle:?} in:\n{body}");
    }
}
