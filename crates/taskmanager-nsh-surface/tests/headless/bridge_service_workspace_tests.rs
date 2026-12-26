//! test-intent: behavior
//! Service table, control and log details use the same selection authority.

use super::{ServiceColumn, ServiceControlBlock, ServiceLogAction, ServiceLogCopyFeedback};
use crate::bridge::{ServiceDetailsView, Session};
use crate::snapshot::{body_rows_at, frame_text};
use taskforest_contract::{
    CapabilityDescriptor, CapabilityId, CapabilitySnapshot, CapabilityStatus, RequestId,
};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::identity::ProviderId;
use taskforest_core::core::services::{
    ServiceAction, ServiceLogEntry, ServiceLogErrorKind, ServiceLogFailure, ServiceLogLevel,
    ServiceLogLevelFilter, ServiceLogQuery, ServiceLogStreamSnapshot, ServiceLogStreamState,
    ServiceLogTimeFilter,
};
use taskforest_core::core::source::{SourceOutcome, SourceStatus};
use taskforest_core::core::target::ServiceId;
use taskmanager_application::i18n::{
    Language, control_error_detail, service_scope_label, t, with_language,
};
use taskmanager_application::{AppAction, AppPage, SourceStateKind};
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

fn services() -> Session {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    session
}

fn details(session: &Session) -> ServiceDetailsView {
    session
        .view_model()
        .service_details
        .expect("services inspection")
}

fn caps(
    session: &mut Session,
    descriptors: impl IntoIterator<Item = (CapabilityId, CapabilityStatus)>,
) {
    let snapshot =
        CapabilitySnapshot::from_descriptors(descriptors.into_iter().map(|(id, status)| {
            CapabilityDescriptor {
                id,
                status,
                providers: vec![ProviderId::borrowed("services.fixture")],
                observed_at_ms: 1,
                last_success_at_ms: None,
            }
        }));
    assert!(session.shell.apply_capability_snapshot(snapshot));
}

#[test]
fn service_cells_and_sort_labels_match_the_anchored_typed_table_in_both_locales() {
    for language in Language::ALL {
        with_language(language, || {
            let mut session = services();
            let before = session.view_model();
            let first = before.services[0].clone();
            let provider = session.shell.visible_service_at(0).expect("demo row");
            assert_eq!(ServiceColumn::Name.value(&first), provider.name);
            assert_eq!(
                ServiceColumn::Status.value(&first),
                provider.status.as_str()
            );
            assert_eq!(
                ServiceColumn::Description.value(&first),
                format!(
                    "[{}] {}",
                    service_scope_label(provider.scope.expect("demo service scope")),
                    provider.description
                )
            );
            let frame = body_rows_at(&before, 80, 16, 0).0;
            let titles = &frame[0].text;
            let order = ServiceColumn::ALL.map(|col| {
                titles
                    .find(&col.heading(before.service_sort))
                    .expect("distinct headed column")
            });
            assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(
                frame
                    .iter()
                    .any(|row| row.target == Some(0) && row.text.contains(&first.title))
            );
            session.sort_services(ServiceColumn::Name);
            let after = session.view_model();
            assert!(
                ServiceColumn::Name
                    .heading(after.service_sort)
                    .ends_with('↑')
            );
            assert_eq!(after.services[after.list_cursor].key, first.key);
            assert!(!session.select_list_item(before.page, 0, &first));
            session.cycle_service_sort(true);
            assert!(
                ServiceColumn::Name
                    .heading(session.view_model().service_sort)
                    .ends_with('↓')
            );
        });
    }
}

#[test]
fn provider_failure_distinguishes_stale_rows_from_an_empty_healthy_inventory() {
    let mut session = services();
    let stale = SourceStatus {
        provider: ProviderId::borrowed("services.fixture"),
        outcome: SourceOutcome::Unavailable(FailureKind::PermissionDenied),
        item_count: session.view_model().services.len(),
    };
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ServicesSource(Some(vec![stale.clone()])),
    );
    let frame = session.view_model();
    let source = frame
        .services_source
        .as_ref()
        .expect("stale provider notice");
    assert_eq!(source.kind, SourceStateKind::Stale);
    assert!(!source.retryable);
    assert!(source.details[0].contains("services.fixture"));
    assert!(source.details[0].contains(control_error_detail(FailureKind::PermissionDenied)));
    assert!(!frame.services.is_empty());
    assert!(frame.service_controls.actions.is_empty());
    assert!(
        frame.service_controls.target.is_some(),
        "stale facts remain inspectable"
    );
    session.request_service_control(ServiceAction::Stop);
    assert!(session.shell.pending_confirmation().is_none());

    let mut partial = stale;
    partial.outcome = SourceOutcome::Partial(FailureKind::TimedOut);
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ServicesSource(Some(vec![partial.clone()])),
    );
    let frame = session.view_model();
    assert!(
        frame
            .services_source
            .expect("retryable partial source")
            .retryable
    );
    assert!(
        !frame.service_controls.actions.is_empty(),
        "partial provider keeps usable rows"
    );

    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(Vec::new())),
    );
    partial.outcome = SourceOutcome::Unavailable(FailureKind::TimedOut);
    partial.item_count = 0;
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ServicesSource(Some(vec![partial.clone()])),
    );
    let failed = session.view_model();
    let failed_text = frame_text(&failed, 88, 12);
    assert!(failed_text.contains(t("source.unavailable_title")));
    assert!(failed_text.contains(control_error_detail(FailureKind::TimedOut)));
    assert!(!failed_text.contains(t("empty.no_services_reported")));

    partial.outcome = SourceOutcome::Empty;
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ServicesSource(Some(vec![partial])),
    );
    let empty = session.view_model();
    assert!(empty.services_source.is_none());
    assert!(frame_text(&empty, 88, 12).contains(t("empty.no_services_reported")));
}

#[test]
fn stale_action_controls_cannot_arm_a_neighbor_and_permission_is_checked_again_on_confirm() {
    let mut session = services();
    let first = session.view_model().service_controls;
    let target = first.target.expect("service anchor");
    assert!(first.actions.contains(&ServiceAction::Restart));
    assert!(first.actions.contains(&ServiceAction::ReloadDaemon));
    session.select_list_row(1);
    session.request_service_control_for(&target, ServiceAction::Restart);
    assert!(session.shell.pending_confirmation().is_none());
    let selected = session
        .view_model()
        .service_controls
        .target
        .expect("new anchor");
    session.request_service_control_for(&selected, ServiceAction::Restart);
    assert!(session.shell.pending_service_control().is_some());
    caps(
        &mut session,
        [(
            CapabilityId::SERVICE_CONTROL,
            CapabilityStatus::PermissionRequired,
        )],
    );
    assert!(!session.inventory_confirmation_current());
    session.handle_key("y", false, false, false, false);
    let denied = session.view_model();
    assert!(denied.overlay.is_none());
    assert_eq!(
        denied.service_controls.blocked,
        Some(ServiceControlBlock::Provider(FailureKind::PermissionDenied))
    );
    assert!(denied.service_controls.actions.is_empty());
    session.request_service_control_for(&selected, ServiceAction::Start);
    assert!(session.shell.pending_confirmation().is_none());
    session.open_service_details_for(&selected);
    assert_ne!(details(&session).id().as_str(), "");
}

#[test]
fn an_anonymous_service_stays_readable_but_arms_neither_a_control_nor_a_log() {
    let mut session = services();
    let mut row = session.shell.visible_service_at(0).expect("row").clone();
    row.id = ServiceId::new("");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Services(Some(vec![row])),
    );
    session.select_list_row(0);
    let model = session.view_model();
    assert!(model.services[0].anchor.is_none());
    assert_eq!(
        model.service_controls.blocked,
        Some(ServiceControlBlock::ReadOnly)
    );
    assert!(model.service_controls.actions.is_empty());
    session.request_service_control(ServiceAction::Start);
    session.open_service_details();
    assert!(session.shell.pending_confirmation().is_none());
    assert!(session.shell.service_log.is_none());
}

fn log_lines(details: &ServiceDetailsView) -> Vec<&str> {
    details
        .logs
        .rows
        .iter()
        .map(|row| row.text.as_str())
        .collect()
}

fn log_rows(session: &mut Session, id: &ServiceId, now_ms: u64) {
    let query = ServiceLogQuery {
        service_id: id.clone(),
        level: ServiceLogLevelFilter::All,
        time: ServiceLogTimeFilter::All,
        after_cursor: None,
    };
    let rows = [
        ("one", 6, ServiceLogLevel::Info, "one-line\nno fake row"),
        ("two", 3, ServiceLogLevel::Error, "second entry"),
    ]
    .map(|(cursor, priority, level, message)| ServiceLogEntry {
        cursor: cursor.to_owned(),
        realtime_timestamp_micros: Some(now_ms * 1_000),
        priority: Some(priority),
        level,
        message: message.to_owned(),
    });
    let state = ServiceLogStreamState::from_query_entries(&query, rows.into());
    session
        .shell
        .service_log
        .as_mut()
        .expect("opened stream")
        .feed
        .apply_at(ServiceLogStreamSnapshot { query, state }, now_ms);
}

#[test]
fn details_and_filtered_logs_remain_scoped_to_the_same_service() {
    let mut session = services();
    session.open_service_details();
    let opening = details(&session);
    let id = opening.id().clone();
    let lease = opening.lease;
    let now_ms = taskforest_core::core::time::unix_millis(std::time::SystemTime::now());
    log_rows(&mut session, &id, now_ms);
    let loaded = details(&session);
    assert!(loaded.logs.notice.is_none());
    assert_eq!(
        log_lines(&loaded),
        ["[Info] one-line no fake row", "[Error] second entry"]
    );
    assert_eq!(
        session.service_log_copy_text(now_ms * 1_000).as_deref(),
        Some("[Info] one-line no fake row\n[Error] second entry"),
    );
    assert!(
        loaded.logs.controls.iter().all(|item| {
            !matches!(
                item.action,
                ServiceLogAction::Copy | ServiceLogAction::Export
            )
        }),
        "demo exposes no transfers"
    );
    let _ = session.service_log_action_for(&lease, ServiceLogAction::Pause);
    let _ = session.service_log_action_for(&lease, ServiceLogAction::Follow);
    let paused = session
        .shell
        .service_log
        .as_ref()
        .expect("open")
        .feed
        .clone();
    assert!(paused.paused && !paused.follow);
    let _ = session.service_log_action_for(&lease, ServiceLogAction::Time);
    assert_eq!(
        session.shell.service_log.as_ref().expect("open").feed.time,
        ServiceLogTimeFilter::LastHour
    );
    let _ = session.service_log_action_for(&lease, ServiceLogAction::Level);
    let filtered = details(&session);
    assert_eq!(log_lines(&filtered), ["[Error] second entry"]);
    assert!(filtered.logs.copy_feedback.is_none());
    assert!(
        filtered
            .logs
            .controls
            .iter()
            .any(|control| control.action == ServiceLogAction::Level
                && control.label == t("svc.logs_level_errors"))
    );

    session.refresh_service_logs();
    assert_eq!(details(&session).id(), &id);
    assert_eq!(
        super::service_logs_export_file_name("My Service!"),
        "taskmanager-My-Service--logs.json"
    );
    let _ = session.service_log_action_for(&lease, ServiceLogAction::Export);
    assert!(details(&session).logs.export_notice.is_none());

    let request = RequestId::new(3).expect("test request");
    session
        .shell
        .service_dependencies
        .begin(request, id.clone());
    assert!(session.shell.service_dependencies.fail(
        request,
        id.clone(),
        FailureKind::PermissionDenied
    ));
    session
        .shell
        .service_log
        .as_mut()
        .expect("open logs")
        .feed
        .provider
        .observe_failure(ServiceLogFailure {
            kind: ServiceLogErrorKind::TimedOut,
            detail: None,
        });
    let stale = details(&session);
    assert_eq!(
        stale.sections[1].notice.as_deref(),
        Some(control_error_detail(FailureKind::PermissionDenied))
    );
    assert_eq!(stale.logs.notice.as_deref(), Some(t("svc.logs_timeout")));
    assert_eq!(
        log_lines(&stale),
        ["[Error] second entry"],
        "keep last known logs alongside failure"
    );
    session.select_list_row(1);
    session.open_service_details();
    let new_target = details(&session);
    assert!(stale.logs.retained);
    assert_ne!(new_target.id(), &id);
    assert!(new_target.logs.rows.is_empty());
    assert!(
        session
            .service_log_action_for(&lease, ServiceLogAction::Copy)
            .is_none()
    );
    session.finish_service_log_copy(&lease, ServiceLogCopyFeedback::Copied);
    assert!(details(&session).logs.copy_feedback.is_none());
    session.close_service_details();
    assert!(session.view_model().service_details.is_none());
    assert!(session.shell.service_log.is_none());
}

#[test]
fn missing_follow_port_does_not_disable_one_shot_service_logs() {
    let mut session = services();
    caps(
        &mut session,
        [
            (
                CapabilityId::SERVICE_LOG_STREAM,
                CapabilityStatus::Unsupported,
            ),
            (CapabilityId::SERVICE_LOGS, CapabilityStatus::Available),
        ],
    );
    session.open_service_details();
    let model = details(&session);
    let supported = |action| {
        model
            .logs
            .controls
            .iter()
            .any(|control| control.action == action && control.enabled)
    };
    assert!(supported(ServiceLogAction::Refresh));
    assert!(!supported(ServiceLogAction::Follow));
    let id = model.id().clone();
    session.close_service_details();
    caps(
        &mut session,
        [
            (
                CapabilityId::SERVICE_LOG_STREAM,
                CapabilityStatus::Unsupported,
            ),
            (
                CapabilityId::SERVICE_LOGS,
                CapabilityStatus::PermissionRequired,
            ),
            (
                CapabilityId::SERVICE_DEPENDENCIES,
                CapabilityStatus::Unsupported,
            ),
        ],
    );
    session.open_service_details();
    let model = details(&session);
    assert_eq!(model.id(), &id);
    assert!(session.shell.service_log.is_none());
    assert!(model.logs.controls.iter().all(|control| !control.enabled));
    assert_eq!(
        model.logs.notice.as_deref(),
        Some(control_error_detail(FailureKind::PermissionDenied))
    );
    assert_eq!(
        model.sections[1].notice.as_deref(),
        Some(control_error_detail(FailureKind::Unsupported))
    );
}
