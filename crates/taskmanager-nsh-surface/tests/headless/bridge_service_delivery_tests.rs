//! test-intent: behavior
//! Verify the full NSH → shell → app-host path with in-memory native
//! request ports. No fixture starts, stops or edits an actual service.

use super::super::{ServiceDetailsLease, ServiceLogAction, ServiceLogCopyFeedback, Session};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use taskforest_contract::{
    CapabilityCatalog, CapabilityDescriptor, CapabilityId, CapabilityRequest, CapabilitySnapshot,
    CapabilityStatus, EventEnvelope, EventPort, EventPortError, EventSequence, RequestEnvelope,
    RequestPort, SubmissionError,
};
use taskforest_core::core::identity::ProviderId;
use taskforest_core::core::services::{
    ServiceAction, ServiceLogEntry, ServiceLogErrorKind, ServiceLogFailure, ServiceLogLevel,
    ServiceLogLevelFilter, ServiceLogSnapshot, ServiceLogState, ServiceLogStreamSnapshot,
    ServiceLogStreamState, ServiceLogTimeFilter,
};
use taskmanager_application::RefreshRequest;
use taskmanager_application::i18n::t;
use taskmanager_application::{
    AppAction, AppPage, PlatformClient, PlatformEvent, PlatformFacets, PlatformHandle,
    ServiceControlOutcome, ServiceControlRequest, ServiceEvent, ServiceFacets,
    ServiceInventoryRequest, ServiceLogSnapshotRequest, ServiceLogStreamRequest, ServiceUpdate,
};

use taskmanager_shell::fixture::demo_app;

struct Catalog(CapabilitySnapshot);

impl CapabilityCatalog for Catalog {
    fn snapshot(&self) -> CapabilitySnapshot {
        self.0.clone()
    }
}

struct Record<T>(Mutex<Vec<RequestEnvelope<T>>>);

impl<T> Default for Record<T> {
    fn default() -> Self {
        Self(Mutex::new(Vec::new()))
    }
}

impl<T: CapabilityRequest + Send + 'static> RequestPort for Record<T> {
    type Request = T;

    fn try_submit(&self, request: RequestEnvelope<T>) -> Result<(), SubmissionError> {
        self.0.lock().expect("recording port").push(request);
        Ok(())
    }
}

#[derive(Default)]
struct Events(Mutex<VecDeque<EventEnvelope<PlatformEvent>>>);

impl EventPort for Events {
    type Event = PlatformEvent;

    fn try_recv(&self) -> Result<Option<EventEnvelope<Self::Event>>, EventPortError> {
        Ok(self.0.lock().expect("fixture event port").pop_front())
    }
}

#[test]
fn service_success_reaches_the_inventory_port_once_after_changing_pages() {
    let provider = ProviderId::borrowed("fixture.services");
    let catalog = Catalog(CapabilitySnapshot::from_descriptors(
        [CapabilityId::SERVICES, CapabilityId::SERVICE_CONTROL]
            .into_iter()
            .map(|id| CapabilityDescriptor {
                id,
                status: CapabilityStatus::Available,
                providers: vec![provider.clone()],
                observed_at_ms: 10,
                last_success_at_ms: None,
            }),
    ));
    let inventory = Arc::new(Record::<ServiceInventoryRequest>::default());
    let control = Arc::new(Record::<ServiceControlRequest>::default());
    let events = Arc::new(Events::default());
    let platform = PlatformClient::new(PlatformHandle::new(
        Arc::new(catalog),
        events.clone(),
        PlatformFacets::default().with_service(
            ServiceFacets::default()
                .with_inventory(inventory.clone())
                .with_control(control.clone()),
        ),
    ));
    let mut session = Session::with_defaults(demo_app(), Some(platform), false, None);
    session.act(AppAction::TogglePause);
    session.act(AppAction::SelectPage(AppPage::Services));
    session.drain();
    let baseline = inventory.0.lock().expect("refresh record").len();
    session.open_settings();
    session.act(AppAction::Refresh(RefreshRequest::Services));
    session.request_refresh(RefreshRequest::Services);
    assert_eq!(
        baseline,
        inventory.0.lock().expect("refresh record").len(),
        "late manual refreshes cannot issue base-page requests behind Settings"
    );
    session.dismiss_panel();
    let anchor = session
        .view_model()
        .service_controls
        .target
        .expect("current service identity");
    session.request_service_control_for(&anchor, ServiceAction::Start);
    assert!(session.view_model().overlay.is_some());
    assert!(control.0.lock().expect("control record").is_empty());
    session.act(AppAction::ConfirmEndTask);
    assert!(session.shell.pending_service_control().is_some());
    session.act(AppAction::Refresh(RefreshRequest::Services));
    session.request_refresh(RefreshRequest::Services);
    assert_eq!(
        baseline,
        inventory.0.lock().expect("refresh record").len(),
        "both manual refresh paths stay behind the armed review"
    );
    assert!(control.0.lock().expect("control record").is_empty());
    session.confirm_overlay();
    let request = control.0.lock().expect("control record")[0].clone();
    assert_eq!(
        baseline,
        inventory.0.lock().expect("refresh record").len(),
        "submission does not refresh"
    );

    session.act(AppAction::SelectPage(AppPage::Users));
    session.request_service_control_for(&anchor, ServiceAction::Stop);
    assert!(session.view_model().overlay.is_none());
    assert_eq!(control.0.lock().expect("control record").len(), 1);

    let reply = EventEnvelope {
        request_id: request.id,
        capability: CapabilityId::SERVICE_CONTROL,
        provider: Some(provider),
        sequence: EventSequence::new(1),
        observed_at_ms: request.submitted_at_ms.saturating_add(1),
        outcome: Ok(PlatformEvent::Services(ServiceEvent::Update(
            ServiceUpdate::Action(ServiceControlOutcome {
                request_id: request.payload.request_id,
                service_id: request.payload.service_id,
                action: request.payload.action,
                result: Ok(()),
            }),
        ))),
    };
    let pushes = || inventory.0.lock().expect("refresh record").len();
    events
        .0
        .lock()
        .expect("fake events")
        .push_back(reply.clone());
    session.drain();
    assert_eq!(pushes(), baseline + 1);
    assert_eq!(session.shell.page(), AppPage::Users);
    session.drain();
    events.0.lock().expect("fake events").push_back(reply);
    session.drain();
    assert_eq!(
        pushes(),
        baseline + 1,
        "the latest accepted completion is delivered once"
    );
    assert_eq!(
        control.0.lock().expect("control record").len(),
        1,
        "refresh is an inventory read"
    );
}

#[test]
fn denied_service_control_still_offers_only_the_shared_read_only_details_choice() {
    use crate::ui::inventory::inventory_choices;

    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    session
        .shell
        .apply_capability_snapshot(CapabilitySnapshot::from_descriptors([
            CapabilityDescriptor {
                status: CapabilityStatus::PermissionRequired,
                ..CapabilityDescriptor::typed_absence(CapabilityId::SERVICE_CONTROL)
            },
        ]));
    let model = session.view_model();
    assert!(model.service_controls.notice().is_some());
    let choices = inventory_choices(&model);
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].id(), "dialog.service_details");
    assert!(choices[0].can_invoke());
    choices[0].invoke(&mut session);
    let inspected = session.view_model();
    assert!(inspected.service_details.is_some());
    assert!(inspected.overlay.is_none());
}

fn service_snapshot_reply(
    events: &Events,
    request: &RequestEnvelope<ServiceLogSnapshotRequest>,
    sequence: u64,
    state: ServiceLogState,
) {
    events
        .0
        .lock()
        .expect("fake events")
        .push_back(EventEnvelope {
            request_id: request.id,
            capability: CapabilityId::SERVICE_LOGS,
            provider: Some(ProviderId::borrowed("fixture.logs.snapshot")),
            sequence: EventSequence::new(sequence),
            observed_at_ms: request.submitted_at_ms + 1,
            outcome: Ok(PlatformEvent::Services(ServiceEvent::Update(
                ServiceUpdate::Logs {
                    request_id: request.id,
                    snapshot: ServiceLogSnapshot {
                        service_id: request.payload.service_id.clone(),
                        state,
                    },
                },
            ))),
        });
}

fn service_stream_reply(
    events: &Events,
    request: &RequestEnvelope<ServiceLogStreamRequest>,
    sequence: u64,
    message: &str,
) {
    let observed_at_ms = request.submitted_at_ms + 1;
    let entry = ServiceLogEntry {
        cursor: format!("fixture:{sequence}"),
        realtime_timestamp_micros: Some(observed_at_ms * 1_000),
        priority: Some(4),
        level: ServiceLogLevel::Warning,
        message: message.to_owned(),
    };
    let state = ServiceLogStreamState::from_query_entries(&request.payload.query, vec![entry]);
    service_stream_state_reply(events, request, sequence, state);
}

fn service_stream_state_reply(
    events: &Events,
    request: &RequestEnvelope<ServiceLogStreamRequest>,
    sequence: u64,
    state: ServiceLogStreamState,
) {
    let observed_at_ms = request.submitted_at_ms + 1;
    let query = request.payload.query.clone();
    events
        .0
        .lock()
        .expect("fake events")
        .push_back(EventEnvelope {
            request_id: request.id,
            capability: CapabilityId::SERVICE_LOG_STREAM,
            provider: Some(ProviderId::borrowed("fixture.logs.follow")),
            sequence: EventSequence::new(sequence),
            observed_at_ms,
            outcome: Ok(PlatformEvent::Services(ServiceEvent::Update(
                ServiceUpdate::LogStream {
                    request_id: request.id,
                    observed_at_ms,
                    snapshot: ServiceLogStreamSnapshot { query, state },
                },
            ))),
        });
}

fn check_snapshot_updates(
    session: &mut Session,
    lease: &ServiceDetailsLease,
    events: &Events,
    snapshot: &Record<ServiceLogSnapshotRequest>,
) {
    let snapshots = || snapshot.0.lock().expect("snapshot reads").clone();
    for (sequence, state, expected, message) in [
        (3, ServiceLogState::Loading, t("svc.logs_loading"), None),
        (4, ServiceLogState::Empty, t("svc.logs_empty"), None),
        (
            5,
            ServiceLogState::from_lines(vec!["previously loaded".to_owned()]),
            "",
            Some("[Unknown] previously loaded"),
        ),
        (
            6,
            ServiceLogState::from_lines(vec!["replacement at the same position".to_owned()]),
            "",
            Some("[Unknown] replacement at the same position"),
        ),
        (
            7,
            ServiceLogState::Unavailable(ServiceLogFailure {
                kind: ServiceLogErrorKind::TimedOut,
                detail: None,
            }),
            t("svc.logs_timeout"),
            Some("[Unknown] replacement at the same position"),
        ),
    ] {
        assert!(
            session
                .service_log_action_for(lease, ServiceLogAction::Refresh)
                .is_none()
        );
        let request = snapshots().pop().expect("one-shot read");
        service_snapshot_reply(events, &request, sequence, state);
        session.drain();
        let logs = session
            .view_model()
            .service_details
            .expect("open details")
            .logs;
        assert_eq!(logs.notice.as_deref().unwrap_or_default(), expected);
        assert_eq!(logs.rows.first().map(|row| row.text.as_str()), message);
        assert_eq!(logs.rows.len(), usize::from(message.is_some()));
        if sequence == 7 {
            assert!(logs.retained && logs.caution);
        }
    }
}

fn check_independent_log_sources(
    session: &mut Session,
    lease: &ServiceDetailsLease,
    events: &Events,
    snapshot: &Record<ServiceLogSnapshotRequest>,
    resumed: &RequestEnvelope<ServiceLogStreamRequest>,
) {
    let snapshots = || snapshot.0.lock().expect("snapshot reads").clone();
    let permission = ServiceLogFailure {
        kind: ServiceLogErrorKind::PermissionDenied,
        detail: None,
    };
    assert!(
        session
            .service_log_action_for(lease, ServiceLogAction::Refresh)
            .is_none()
    );
    let denied = snapshots().pop().expect("independent snapshot");
    service_snapshot_reply(
        events,
        &denied,
        12,
        ServiceLogState::Unavailable(permission),
    );
    session.drain();
    let healthy = session
        .view_model()
        .service_details
        .expect("open details")
        .logs;
    assert!(!healthy.caution && !healthy.retained && healthy.notice.is_none());
    assert_eq!(healthy.rows[0].text, "[Warning] fresh stream");
    assert!(healthy.sources[0].degraded);
    assert_eq!(healthy.sources[0].status, t("svc.logs_permission_denied"));
    assert!(!healthy.sources[1].degraded);

    service_stream_state_reply(
        events,
        resumed,
        13,
        ServiceLogStreamState::Unavailable(ServiceLogFailure {
            kind: ServiceLogErrorKind::TimedOut,
            detail: None,
        }),
    );
    session.drain();
    assert!(
        session
            .service_log_action_for(lease, ServiceLogAction::Refresh)
            .is_none()
    );
    let later = snapshots().pop().expect("healthy independent snapshot");
    service_snapshot_reply(
        events,
        &later,
        14,
        ServiceLogState::from_lines(vec!["not the displayed structured row".to_owned()]),
    );
    session.drain();
    let retained = session
        .view_model()
        .service_details
        .expect("open details")
        .logs;
    assert!(retained.caution && retained.retained);
    assert_eq!(retained.notice.as_deref(), Some(t("svc.logs_timeout")));
    assert_eq!(retained.rows[0].text, "[Warning] fresh stream");
    assert!(!retained.sources[0].degraded);
    assert!(retained.sources[1].degraded);
    assert_eq!(retained.sources[1].status, t("svc.logs_timeout"));
}

#[test]
fn service_inspector_dispatches_only_its_read_ports_and_rejects_old_openings() {
    let catalog = Catalog(CapabilitySnapshot::from_descriptors(
        [
            (CapabilityId::SERVICE_LOGS, "fixture.logs.snapshot"),
            (CapabilityId::SERVICE_LOG_STREAM, "fixture.logs.follow"),
        ]
        .into_iter()
        .map(|(id, provider)| CapabilityDescriptor {
            id,
            status: CapabilityStatus::Available,
            providers: vec![ProviderId::borrowed(provider)],
            observed_at_ms: 10,
            last_success_at_ms: None,
        }),
    ));
    let snapshot = Arc::new(Record::<ServiceLogSnapshotRequest>::default());
    let stream = Arc::new(Record::<ServiceLogStreamRequest>::default());
    let events = Arc::new(Events::default());
    let platform = PlatformClient::new(PlatformHandle::new(
        Arc::new(catalog),
        events.clone(),
        PlatformFacets::default().with_service(
            ServiceFacets::default()
                .with_log_snapshot(snapshot.clone())
                .with_log_stream(stream.clone()),
        ),
    ));
    let mut session = Session::with_defaults(demo_app(), Some(platform), false, None);
    session.act(AppAction::TogglePause);
    session.act(AppAction::SelectPage(AppPage::Services));
    session.drain();
    let copied = |session: &Session| session.view_model().service_details.expect("open details");
    let snapshots = || snapshot.0.lock().expect("snapshot reads").clone();
    let streams = || stream.0.lock().expect("follow reads").clone();
    let action = |session: &mut Session, lease: &ServiceDetailsLease, what: ServiceLogAction| {
        assert!(session.service_log_action_for(lease, what).is_none());
    };
    session.open_service_details();
    let first = copied(&session);
    let service = first.id().clone();
    assert_eq!(snapshots().len(), 1);
    assert_eq!(streams().len(), 1);
    assert_eq!(&snapshots()[0].payload.service_id, &service);
    let initial_reads = streams();
    let initial = &initial_reads[0].payload.query;
    assert_eq!(&initial.service_id, &service);
    assert_eq!(initial.level, ServiceLogLevelFilter::All);
    assert_eq!(initial.time, ServiceLogTimeFilter::All);
    assert!(initial.after_cursor.is_none());
    assert_eq!(first.logs.sources[0].registered, ["fixture.logs.snapshot"]);
    assert_eq!(first.logs.sources[1].registered, ["fixture.logs.follow"]);

    action(&mut session, &first.lease, ServiceLogAction::Refresh);
    assert_eq!(snapshots().len(), 2);
    assert_eq!(snapshots()[1].payload.service_id, service);
    service_snapshot_reply(
        &events,
        &snapshots()[0],
        1,
        ServiceLogState::from_lines(vec!["obsolete".to_owned()]),
    );
    let failure = ServiceLogFailure {
        kind: ServiceLogErrorKind::PermissionDenied,
        detail: None,
    };
    service_snapshot_reply(
        &events,
        &snapshots()[1],
        2,
        ServiceLogState::Unavailable(failure),
    );
    session.drain();
    let denied = copied(&session);
    assert!(denied.logs.rows.is_empty());
    assert_eq!(
        denied.logs.notice.as_deref(),
        Some(t("svc.logs_permission_denied"))
    );
    assert!(denied.logs.caution);

    check_snapshot_updates(&mut session, &first.lease, &events, &snapshot);

    action(&mut session, &first.lease, ServiceLogAction::Pause);
    action(&mut session, &first.lease, ServiceLogAction::Level);
    let paused = streams().len();
    session.poll_service_log_follow();
    assert_eq!(
        streams().len(),
        paused,
        "paused does not poll even when filters change"
    );
    action(&mut session, &first.lease, ServiceLogAction::Follow);
    action(&mut session, &first.lease, ServiceLogAction::Pause);
    action(&mut session, &first.lease, ServiceLogAction::Time);
    session.poll_service_log_follow();
    assert_eq!(streams().len(), paused, "follow disabled does not poll");
    action(&mut session, &first.lease, ServiceLogAction::Follow);
    action(&mut session, &first.lease, ServiceLogAction::Time);
    session.poll_service_log_follow();
    assert_eq!(streams().len(), paused + 1);
    let filtered_reads = streams();
    let filtered = &filtered_reads
        .last()
        .expect("filtered follow")
        .payload
        .query;
    assert_eq!(filtered.service_id, service);
    assert_eq!(filtered.level, ServiceLogLevelFilter::Errors);
    assert_eq!(filtered.time, ServiceLogTimeFilter::LastDay);
    assert_eq!(
        filtered.after_cursor, None,
        "snapshot text is never a port resume token"
    );

    action(&mut session, &first.lease, ServiceLogAction::Refresh);
    let late = snapshots().pop().expect("third one-shot");
    session.dismiss_panel();
    session.open_service_details();
    let reopened = copied(&session);
    assert_eq!(reopened.id(), first.id());
    assert_ne!(reopened.lease, first.lease);
    let before = snapshots().len();
    action(&mut session, &first.lease, ServiceLogAction::Refresh);
    session.finish_service_log_copy(&first.lease, ServiceLogCopyFeedback::Copied);
    assert_eq!(snapshots().len(), before);
    assert!(copied(&session).logs.copy_feedback.is_none());
    service_snapshot_reply(
        &events,
        &late,
        8,
        ServiceLogState::from_lines(vec!["late old panel".to_owned()]),
    );
    service_stream_reply(
        &events,
        filtered_reads.last().expect("old follow"),
        9,
        "late old stream",
    );
    session.drain();
    assert!(copied(&session).logs.rows.is_empty());
    let new_stream = streams().pop().expect("new follow");
    service_stream_reply(&events, &new_stream, 10, "fresh stream");
    session.drain();
    assert_eq!(copied(&session).logs.rows[0].text, "[Warning] fresh stream");
    assert_eq!(
        session
            .service_log_action_for(&reopened.lease, ServiceLogAction::Copy)
            .as_deref(),
        Some("[Warning] fresh stream"),
        "only the true visible fixture data can be passed to an existing clipboard host",
    );

    action(&mut session, &reopened.lease, ServiceLogAction::Refresh);
    let fallback = snapshots().pop().expect("current snapshot refresh");
    service_snapshot_reply(
        &events,
        &fallback,
        11,
        ServiceLogState::from_lines(vec!["current text-only output".to_owned()]),
    );
    session.drain();
    let current = copied(&session);
    assert_eq!(current.logs.rows.len(), 1);
    assert_eq!(current.logs.rows[0].text, "[Warning] fresh stream");
    action(&mut session, &reopened.lease, ServiceLogAction::Time);
    session.poll_service_log_follow();
    let resumed = streams().pop().expect("resumed request");
    assert_eq!(resumed.payload.query.service_id, service);
    assert_eq!(
        resumed.payload.query.after_cursor.as_deref(),
        Some("fixture:10")
    );

    check_independent_log_sources(&mut session, &reopened.lease, &events, &snapshot, &resumed);

    session.select_list_row(1);
    session.open_service_details();
    let other = copied(&session);
    assert_ne!(other.id(), first.id());
    let before = snapshots().len();
    action(&mut session, &reopened.lease, ServiceLogAction::Refresh);
    session.finish_service_log_copy(&reopened.lease, ServiceLogCopyFeedback::Copied);
    assert_eq!(snapshots().len(), before);
    assert!(copied(&session).logs.copy_feedback.is_none());
    assert_eq!(
        &snapshots()
            .last()
            .expect("selected one-shot")
            .payload
            .service_id,
        other.id()
    );
    assert!(session.view_model().overlay.is_none());
}
