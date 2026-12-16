//! Service-log open/poll/follow/close state-machine coverage, split out of the
//! main tests module so the file stays under the 800-line source ceiling.
use super::super::*;
use taskforest_contract::{CapabilityId, EventSequence, RequestId};
use taskforest_core::core::services::ServiceLogLevel;
use taskforest_core::core::services::{
    ServiceLogAvailability, ServiceLogEntry, ServiceLogErrorKind, ServiceLogFailure,
    ServiceLogLevelFilter, ServiceLogQuery, ServiceLogState, ServiceLogStreamSnapshot,
    ServiceLogStreamState, ServiceLogTimeFilter,
};
use taskmanager_application::{
    CorrelatedEvent, PlatformEventBatch, PlatformEventContext, ServiceEvent, ServiceUpdate,
};

#[test]
fn service_log_open_poll_follow_and_close_follow_the_shared_state_machine() {
    let mut app = crate::demo_app();
    app.application.active_page = AppPage::Services;

    // Open the selected service: an initial follow query is emitted.
    let effect = app
        .open_service_log()
        .expect("selected service should open a log stream");
    let PlatformEffect::ServiceLogStream(request) = effect else {
        panic!("log open must cross the typed effect boundary");
    };
    assert_eq!(
        request.query.service_id.as_str(),
        "fixture.service:NetworkManager.service"
    );
    assert_eq!(request.query.after_cursor, None);
    assert_eq!(request.query.level, ServiceLogLevelFilter::All);

    // The first follow is throttled (the open already submitted one); a poll
    // a second later emits a follow query with the merged cursor.
    assert!(
        app.poll_service_log(0).is_none(),
        "open counts as a poll tick"
    );
    assert!(app.poll_service_log(500).is_none(), "under 1s is throttled");
    let follow = app
        .poll_service_log(2_000)
        .expect("a second after open the follow is due");
    let PlatformEffect::ServiceLogStream(follow) = follow else {
        panic!("follow must be a stream request");
    };
    assert_eq!(follow.query.after_cursor, None, "empty feed has no cursor");

    // A Ready stream batch merges into the feed and advances the cursor.
    let entry = ServiceLogEntry {
        cursor: "j:1".into(),
        realtime_timestamp_micros: Some(1_700_000_000_000_000),
        priority: Some(3),
        level: ServiceLogLevel::Error,
        message: "bind failed".into(),
    };
    let batch = ServiceLogStreamSnapshot {
        query: ServiceLogQuery {
            service_id: "fixture.service:NetworkManager.service".into(),
            level: ServiceLogLevelFilter::All,
            time: ServiceLogTimeFilter::All,
            after_cursor: None,
        },
        state: ServiceLogStreamState::from_query_entries(
            &ServiceLogQuery {
                service_id: "fixture.service:NetworkManager.service".into(),
                level: ServiceLogLevelFilter::All,
                time: ServiceLogTimeFilter::All,
                after_cursor: None,
            },
            vec![entry],
        ),
    };
    let batch_request = RequestId::new(4).expect("fixture id");
    app.service_log
        .as_mut()
        .expect("service log stays open")
        .lifecycle
        .begin(batch_request, batch.query.clone());
    let mut batch_event = PlatformEventBatch::default();
    batch_event.service_events.push(CorrelatedEvent::new(
        PlatformEventContext {
            request_id: batch_request,
            capability: CapabilityId::SERVICES,
            provider: None,
            sequence: EventSequence::new(5),
            observed_at_ms: 50,
        },
        ServiceEvent::Update(ServiceUpdate::LogStream {
            request_id: batch_request,
            observed_at_ms: 50,
            snapshot: batch,
        }),
    ));
    app.apply_platform_batch(batch_event);

    let entries = app
        .visible_service_log_entries(1_700_000_000_000_000)
        .expect("open feed exposes entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].message, "bind failed");

    // The next follow carries the merged cursor; pausing stops follow queries.
    let follow = app
        .poll_service_log(4_000)
        .expect("follow due after another second");
    let PlatformEffect::ServiceLogStream(follow) = follow else {
        panic!("follow must be a stream request");
    };
    assert_eq!(follow.query.after_cursor.as_deref(), Some("j:1"));
    app.toggle_service_log_paused();
    assert!(
        app.poll_service_log(6_000).is_none(),
        "paused must not poll"
    );
    app.toggle_service_log_paused();
    app.toggle_service_log_follow();
    assert!(
        app.poll_service_log(8_000).is_none(),
        "follow-off must not poll"
    );

    // Filter cycles are renderer-neutral and single-source.
    app.toggle_service_log_follow();
    assert_eq!(
        app.service_log.as_ref().unwrap().feed.level,
        ServiceLogLevelFilter::All
    );
    app.cycle_service_log_level();
    assert_eq!(
        app.service_log.as_ref().unwrap().feed.level,
        ServiceLogLevelFilter::Errors
    );
    app.cycle_service_log_time();
    assert_eq!(
        app.service_log.as_ref().unwrap().feed.time,
        ServiceLogTimeFilter::LastHour
    );

    app.close_service_log();
    assert!(app.service_log.is_none());
}

#[test]
fn late_snapshot_is_dropped_after_a_new_snapshot_submission() {
    let mut app = crate::demo_app();
    app.application.active_page = AppPage::Services;
    let effect = app
        .open_service_log()
        .expect("selected service should open a log stream");
    let PlatformEffect::ServiceLogStream(_) = effect else {
        panic!("log open must cross the typed effect boundary");
    };
    let service_id = app
        .service_log
        .as_ref()
        .and_then(OpenServiceLog::service_id)
        .expect("service log target")
        .clone();

    let first_request = RequestId::new(10).expect("fixture id");
    let second_request = RequestId::new(11).expect("fixture id");
    let open = app.service_log.as_mut().expect("service log stays open");
    open.begin_snapshot();
    open.accept_snapshot(first_request);
    app.apply_service_log_snapshot(
        first_request,
        service_id.clone(),
        ServiceLogState::from_lines(vec!["first".into()]),
    );

    let open = app.service_log.as_mut().expect("service log stays open");
    open.begin_snapshot();
    open.accept_snapshot(second_request);
    app.apply_service_log_snapshot(
        first_request,
        service_id,
        ServiceLogState::from_lines(vec!["stale".into()]),
    );

    let entries = app
        .visible_service_log_entries(0)
        .expect("open feed exposes entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].message, "first");
}

fn accept_log_snapshot(app: &mut ShellApp, id: u64, state: ServiceLogState) {
    let request = RequestId::new(id).expect("fixture request");
    let open = app.service_log.as_mut().expect("open test log");
    let target = open.service_id().expect("service target").clone();
    open.begin_snapshot();
    open.accept_snapshot(request);
    app.apply_service_log_snapshot(request, target, state);
}

fn visible_messages(app: &ShellApp) -> Vec<&str> {
    app.visible_service_log_entries(0)
        .expect("open feed")
        .into_iter()
        .map(|entry| entry.message.as_str())
        .collect()
}

#[test]
fn accepted_service_log_snapshots_replace_same_positions_and_keep_failure_honest() {
    let mut app = crate::demo_app();
    app.application.active_page = AppPage::Services;
    let _ = app.open_service_log();
    let first = ServiceLogState::from_lines(vec!["old A".into(), "old B".into()]);
    accept_log_snapshot(&mut app, 10, first);
    assert_eq!(visible_messages(&app), ["old A", "old B"]);

    let second = ServiceLogState::from_lines(vec!["new at the same position".into()]);
    accept_log_snapshot(&mut app, 11, second);
    assert_eq!(visible_messages(&app), ["new at the same position"]);

    accept_log_snapshot(
        &mut app,
        12,
        ServiceLogState::Unavailable(ServiceLogFailure {
            kind: ServiceLogErrorKind::TimedOut,
            detail: None,
        }),
    );
    assert_eq!(visible_messages(&app), ["new at the same position"]);
    assert_eq!(
        app.service_log_provider_state().unwrap().availability,
        ServiceLogAvailability::Stale,
    );
    accept_log_snapshot(&mut app, 13, ServiceLogState::Loading);
    assert_eq!(visible_messages(&app), ["new at the same position"]);

    // An accepted genuine empty snapshot removes the fallback; a superseded
    // non-empty response for the exact same service must not repopulate it.
    accept_log_snapshot(&mut app, 14, ServiceLogState::Empty);
    let open = app.service_log.as_mut().expect("open test log");
    let target = open.service_id().expect("service target").clone();
    open.begin_snapshot();
    open.accept_snapshot(RequestId::new(15).expect("latest request"));
    app.apply_service_log_snapshot(
        RequestId::new(10).expect("old request"),
        target,
        ServiceLogState::from_lines(vec!["late stale".into()]),
    );
    assert!(visible_messages(&app).is_empty());
    assert_eq!(
        app.service_log_provider_state().unwrap().availability,
        ServiceLogAvailability::Empty,
    );
}

#[test]
fn service_log_snapshot_text_is_never_a_provider_resume_cursor() {
    let mut app = crate::demo_app();
    app.application.active_page = AppPage::Services;
    let _ = app.open_service_log();

    accept_log_snapshot(
        &mut app,
        10,
        ServiceLogState::from_lines(vec!["local unpositioned text".into()]),
    );
    let Some(PlatformEffect::ServiceLogStream(request)) = app.poll_service_log(1_000) else {
        panic!("follow due")
    };
    assert_eq!(request.query.after_cursor, None);

    // Let a new open receive real provider data before any text fallback.
    app.close_service_log();
    let _ = app.open_service_log();
    let Some(PlatformEffect::ServiceLogStream(request)) = app.poll_service_log(2_000) else {
        panic!("follow due")
    };
    let query = request.query;
    let id = RequestId::new(20).expect("follow request");
    app.service_log
        .as_mut()
        .unwrap()
        .lifecycle
        .begin(id, query.clone());
    let state = ServiceLogStreamState::from_query_entries(
        &query,
        vec![ServiceLogEntry {
            cursor: "opaque-provider:1".into(),
            realtime_timestamp_micros: Some(20_000),
            priority: Some(4),
            level: ServiceLogLevel::Warning,
            message: "structured row".into(),
        }],
    );
    app.apply_service_log_update(id, ServiceLogStreamSnapshot { query, state }, 20);
    accept_log_snapshot(
        &mut app,
        21,
        ServiceLogState::from_lines(vec!["late text-only output".into()]),
    );
    let Some(PlatformEffect::ServiceLogStream(request)) = app.poll_service_log(3_000) else {
        panic!("follow due")
    };
    assert_eq!(
        request.query.after_cursor.as_deref(),
        Some("opaque-provider:1")
    );
    assert_eq!(visible_messages(&app), ["structured row"]);

    accept_log_snapshot(&mut app, 22, ServiceLogState::Empty);
    assert_eq!(
        visible_messages(&app),
        ["structured row"],
        "snapshot empty does not erase native entries"
    );
}

fn apply_follow_state(
    app: &mut ShellApp,
    id: u64,
    observed_at_ms: u64,
    state: ServiceLogStreamState,
) {
    let request = RequestId::new(id).expect("follow request");
    let open = app.service_log.as_mut().expect("open log");
    let query = open
        .feed
        .next_follow_query(open.service_id().expect("service id"))
        .expect("active follow");
    assert!(open.lifecycle.begin(request, query.clone()));
    app.apply_service_log_update(
        request,
        ServiceLogStreamSnapshot { query, state },
        observed_at_ms,
    );
}

fn fake_log_timeout() -> ServiceLogFailure {
    ServiceLogFailure {
        kind: ServiceLogErrorKind::TimedOut,
        detail: None,
    }
}

#[test]
fn structured_service_log_state_is_not_recovered_by_discarded_text_refresh() {
    let mut app = crate::demo_app();
    app.application.active_page = AppPage::Services;
    let _ = app.open_service_log();
    let query = app
        .service_log
        .as_ref()
        .and_then(|open| open.feed.next_follow_query(open.service_id()?))
        .expect("follow query");
    let rows = ServiceLogStreamState::from_query_entries(
        &query,
        vec![ServiceLogEntry {
            cursor: "native:1".into(),
            realtime_timestamp_micros: Some(10_000),
            priority: Some(4),
            level: ServiceLogLevel::Warning,
            message: "real retained row".into(),
        }],
    );
    apply_follow_state(&mut app, 1, 10, rows);
    apply_follow_state(
        &mut app,
        2,
        20,
        ServiceLogStreamState::Unavailable(fake_log_timeout()),
    );
    let timeout = app
        .service_log_provider_state()
        .expect("follow status")
        .clone();
    assert_eq!(timeout.availability, ServiceLogAvailability::Stale);
    assert_eq!(timeout.last_success_ms, Some(10));
    for (id, state) in [
        (10, ServiceLogState::from_lines(vec!["text only".into()])),
        (11, ServiceLogState::Empty),
        (
            12,
            ServiceLogState::Unavailable(ServiceLogFailure {
                kind: ServiceLogErrorKind::PermissionDenied,
                detail: None,
            }),
        ),
    ] {
        accept_log_snapshot(&mut app, id, state);
        assert_eq!(visible_messages(&app), ["real retained row"]);
        assert_eq!(app.service_log_provider_state(), Some(&timeout));
    }
}

#[test]
fn text_service_log_state_is_not_recovered_by_a_successful_empty_follow() {
    let mut app = crate::demo_app();
    app.application.active_page = AppPage::Services;
    let _ = app.open_service_log();
    accept_log_snapshot(
        &mut app,
        10,
        ServiceLogState::from_lines(vec!["retained text-only row".into()]),
    );
    accept_log_snapshot(
        &mut app,
        11,
        ServiceLogState::Unavailable(fake_log_timeout()),
    );
    let timeout = app
        .service_log_provider_state()
        .expect("snapshot status")
        .clone();
    assert_eq!(timeout.availability, ServiceLogAvailability::Stale);
    assert_eq!(timeout.failure, Some(fake_log_timeout()));

    apply_follow_state(&mut app, 20, 30, ServiceLogStreamState::Empty);
    assert_eq!(visible_messages(&app), ["retained text-only row"]);
    assert_eq!(app.service_log_provider_state(), Some(&timeout));
}
