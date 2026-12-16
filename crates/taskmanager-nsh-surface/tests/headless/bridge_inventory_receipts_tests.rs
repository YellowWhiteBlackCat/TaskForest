//! test-intent: behavior
//! Exercise actual NSH selection/confirmation/effect delivery and the shared fold.
//! All writes are attempted only against recorded, in-memory capability ports.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use taskforest_contract::{
    CapabilityCatalog, CapabilityDescriptor, CapabilityId, CapabilityRequest, CapabilitySnapshot,
    CapabilityStatus, EventEnvelope, EventPort, EventPortError, EventSequence, OperationFailure,
    PartialSourceSnapshot, RequestEnvelope, RequestPort, RetryDisposition, SubmissionError,
    SubmissionErrorKind,
};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::identity::ProviderId;
use taskforest_core::core::services::ServiceAction;
use taskforest_core::core::session::{SessionControlAction, SessionIncarnation};
use taskmanager_application::i18n::{
    control_outcome_text, service_action_label, session_control_action_label, startup_action_label,
    t,
};
use taskmanager_application::{
    AppAction, AppPage, EnvironmentFacets, PlatformClient, PlatformEvent, PlatformFacets,
    PlatformHandle, ProcessControlRequest, ProcessEvent, ProcessFacets, ProcessListRequest,
    ServiceControlOutcome, ServiceControlRequest, ServiceEvent, ServiceFacets,
    ServiceInventoryRequest, ServiceUpdate, SessionControlOutcome, SessionControlRequest,
    SessionEvent, SessionInventoryRequest, StartupControlOutcome, StartupControlRequest,
    StartupEvent, StartupInventoryRequest,
};
use taskmanager_shell::fixture::{ProjectionSeedFact, demo_app, seed_projection_fact};
use taskmanager_shell::{FeedbackLifecycle, ProcessControlKind, process_control_notice_text};

use super::{InventoryAction, Session};
use crate::bridge::ProcessView;
use crate::snapshot::body_rows_at;

struct Catalog(CapabilitySnapshot);

impl CapabilityCatalog for Catalog {
    fn snapshot(&self) -> CapabilitySnapshot {
        self.0.clone()
    }
}

struct Port<R> {
    attempts: Mutex<Vec<RequestEnvelope<R>>>,
    reject: bool,
}

impl<R: Clone> Port<R> {
    fn new(reject: bool) -> Arc<Self> {
        Arc::new(Self {
            attempts: Mutex::default(),
            reject,
        })
    }

    fn count(&self) -> usize {
        self.attempts.lock().expect("recorded requests").len()
    }

    fn last(&self) -> RequestEnvelope<R> {
        self.attempts
            .lock()
            .expect("recorded requests")
            .last()
            .cloned()
            .expect("one attempted request")
    }
}

impl<R: CapabilityRequest + Send + 'static> RequestPort for Port<R> {
    type Request = R;

    fn try_submit(&self, request: RequestEnvelope<R>) -> Result<(), SubmissionError> {
        self.attempts.lock().expect("fixture request").push(request);
        if self.reject {
            Err(SubmissionError {
                capability: R::CAPABILITY,
                kind: SubmissionErrorKind::Busy,
            })
        } else {
            Ok(())
        }
    }
}

#[derive(Default)]
struct Events(Mutex<VecDeque<EventEnvelope<PlatformEvent>>>);

impl EventPort for Events {
    type Event = PlatformEvent;

    fn try_recv(&self) -> Result<Option<EventEnvelope<Self::Event>>, EventPortError> {
        Ok(self.0.lock().expect("fixture replies").pop_front())
    }
}

struct Fixture {
    session: Session,
    events: Arc<Events>,
    service: Arc<Port<ServiceControlRequest>>,
    startup: Arc<Port<StartupControlRequest>>,
    login: Arc<Port<SessionControlRequest>>,
    services: Arc<Port<ServiceInventoryRequest>>,
    entries: Arc<Port<StartupInventoryRequest>>,
    users: Arc<Port<SessionInventoryRequest>>,
    process: Arc<Port<ProcessControlRequest>>,
    processes: Arc<Port<ProcessListRequest>>,
}

impl Fixture {
    fn new(reject: bool) -> Self {
        let events = Arc::new(Events::default());
        let service = Port::new(reject);
        let startup = Port::new(reject);
        let login = Port::new(reject);
        let services = Port::new(false);
        let entries = Port::new(false);
        let users = Port::new(false);
        let process = Port::new(reject);
        let processes = Port::new(false);

        let caps = [
            CapabilityId::SERVICES,
            CapabilityId::SERVICE_CONTROL,
            CapabilityId::STARTUP,
            CapabilityId::STARTUP_CONTROL,
            CapabilityId::SESSIONS,
            CapabilityId::SESSION_CONTROL,
            CapabilityId::PROCESS_CONTROL,
            CapabilityId::PROCESS_LIST,
        ];
        let catalog = Catalog(CapabilitySnapshot::from_descriptors(caps.into_iter().map(
            |id| CapabilityDescriptor {
                id,
                status: CapabilityStatus::Available,
                providers: vec![ProviderId::borrowed("fixture.inventory")],
                observed_at_ms: 1,
                last_success_at_ms: None,
            },
        )));
        let platform = PlatformClient::new(PlatformHandle::new(
            Arc::new(catalog),
            events.clone(),
            PlatformFacets::default()
                .with_process(
                    ProcessFacets::default()
                        .with_control(process.clone())
                        .with_list(processes.clone()),
                )
                .with_service(
                    ServiceFacets::default()
                        .with_inventory(services.clone())
                        .with_control(service.clone()),
                )
                .with_environment(
                    EnvironmentFacets::default()
                        .with_startup_inventory(entries.clone())
                        .with_startup_control(startup.clone())
                        .with_session_inventory(users.clone())
                        .with_session_control(login.clone()),
                ),
        ));
        let mut shell = demo_app();
        let mut row = (*shell.sorted_sessions()[0]).clone();
        row.incarnation = Some(SessionIncarnation::LinuxLogind {
            boot_id: "offline-inventory-fixture".to_owned(),
            created_monotonic_usec: 17,
        });
        seed_projection_fact(&mut shell, ProjectionSeedFact::Sessions(Some(vec![row])));
        let mut session = Session::with_defaults(shell, Some(platform), false, None);
        session.act(AppAction::TogglePause);
        session.drain();
        Self {
            session,
            events,
            service,
            startup,
            login,
            services,
            entries,
            users,
            process,
            processes,
        }
    }

    fn page(&mut self, page: AppPage) {
        self.session.act(AppAction::SelectPage(page));
        self.session.drain();
    }

    fn service_action(&mut self, action: ServiceAction) {
        let target = self
            .session
            .view_model()
            .service_controls
            .target
            .expect("selected service");
        self.session.request_service_control_for(&target, action);
        assert!(self.session.confirmation_active());
        self.session.confirm_overlay();
    }

    fn inventory_action(&mut self, action: InventoryAction) {
        let target = self
            .session
            .view_model()
            .inventory_controls
            .target
            .expect("identified selection");
        self.session.request_inventory_action_for(&target, action);
        assert!(self.session.confirmation_active());
        self.session.confirm_overlay();
    }

    fn reply<R: CapabilityRequest>(
        &self,
        req: &RequestEnvelope<R>,
        sequence: u64,
        reply: PlatformEvent,
    ) {
        self.events
            .0
            .lock()
            .expect("fixture replies")
            .push_back(EventEnvelope {
                request_id: req.id,
                capability: R::CAPABILITY,
                provider: Some(ProviderId::borrowed("fixture.inventory")),
                sequence: EventSequence::new(sequence),
                observed_at_ms: req.submitted_at_ms.saturating_add(1),
                outcome: Ok(reply),
            });
    }
    fn fail_process(&self, req: &RequestEnvelope<ProcessControlRequest>, sequence: u64) {
        let capability = CapabilityId::PROCESS_CONTROL;
        let sequence = EventSequence::new(sequence);
        let provider = Some(ProviderId::borrowed("fixture.inventory"));
        let observed_at_ms = req.submitted_at_ms.saturating_add(1);
        self.events
            .0
            .lock()
            .expect("fixture replies")
            .push_back(EventEnvelope {
                request_id: req.id,
                capability: capability.clone(),
                provider: provider.clone(),
                sequence,
                observed_at_ms,
                outcome: Err(OperationFailure {
                    request_id: req.id,
                    capability,
                    provider,
                    sequence,
                    observed_at_ms,
                    kind: FailureKind::PermissionDenied,
                    retry: RetryDisposition::AfterCapabilityChange,
                }),
            });
    }
}

#[test]
fn service_success_remains_a_service_receipt_after_one_automatic_refresh() {
    let mut fixture = Fixture::new(false);
    fixture.page(AppPage::Services);
    let current = fixture.session.view_model();
    let name = current.services[current.list_cursor].title.clone();
    let baseline = fixture.services.count();
    fixture.service_action(ServiceAction::Restart);
    assert_eq!(
        fixture.services.count(),
        baseline,
        "accepted by port is not completion"
    );
    let req = fixture.service.last();
    let outcome = PlatformEvent::Services(ServiceEvent::Update(ServiceUpdate::Action(
        ServiceControlOutcome {
            request_id: req.payload.request_id,
            service_id: req.payload.service_id.clone(),
            action: req.payload.action,
            result: Ok(()),
        },
    )));
    fixture.reply(&req, 1, outcome.clone());
    fixture.session.drain();
    assert_eq!(fixture.services.count(), baseline + 1);
    let expected = control_outcome_text(
        service_action_label(ServiceAction::Restart),
        &name,
        false,
        Ok(()),
    );
    assert_eq!(
        fixture
            .session
            .view_model()
            .service_controls
            .feedback
            .as_deref(),
        Some(expected.as_str())
    );

    fixture.page(AppPage::Applications);
    assert!(
        fixture.session.view_model().proc_action_feedback.is_none(),
        "a Services receipt is not an Applications receipt"
    );
    fixture.page(AppPage::Startup);
    let unrelated = fixture.session.view_model();
    let selected = &unrelated.startup[unrelated.list_cursor].title;
    assert_eq!(
        unrelated.startup_status_line,
        format!("{} {selected}", t("hint.selected"))
    );
    fixture.reply(&req, 1, outcome);
    fixture.session.drain();
    assert_eq!(
        fixture.services.count(),
        baseline + 1,
        "replayed completion never refreshes"
    );
}

#[test]
fn startup_provider_failure_stays_on_its_frozen_entry_not_the_service_page() {
    let mut fixture = Fixture::new(false);
    fixture.page(AppPage::Startup);
    let baseline = fixture.entries.count();
    fixture.inventory_action(InventoryAction::Startup(false));
    assert_eq!(fixture.entries.count(), baseline);
    let req = fixture.startup.last();
    let outcome = StartupControlOutcome {
        request_id: req.payload.request_id,
        target_id: req.payload.entry.id.clone(),
        target_name: req.payload.entry.name.clone(),
        enabled: req.payload.enabled,
        result: Err(FailureKind::PermissionDenied),
    };
    fixture.reply(
        &req,
        1,
        PlatformEvent::Startup(StartupEvent::Control(outcome.clone())),
    );
    fixture.session.drain();
    let message = control_outcome_text(
        startup_action_label(false),
        &outcome.target_name,
        false,
        outcome.result,
    );
    assert_eq!(
        fixture.entries.count(),
        baseline,
        "a write failure never refreshes"
    );
    assert_eq!(fixture.session.view_model().startup_status_line, message);

    fixture.page(AppPage::Services);
    assert!(
        fixture
            .session
            .view_model()
            .service_controls
            .feedback
            .is_none()
    );
    fixture.page(AppPage::Startup);
    assert_eq!(fixture.session.view_model().startup_status_line, message);
}

#[test]
fn synchronous_users_rejection_reports_the_frozen_login_without_a_refresh() {
    let mut fixture = Fixture::new(true);
    fixture.page(AppPage::Users);
    let baseline = fixture.users.count();
    fixture.inventory_action(InventoryAction::Session(SessionControlAction::Lock));
    assert_eq!(fixture.login.count(), 1);
    let req = fixture.login.last();
    let target = format!(
        "{} {}",
        t("users.session_word"),
        req.payload.identity.session_id.as_str()
    );
    let expected = control_outcome_text(
        session_control_action_label(req.payload.action),
        &target,
        true,
        Err(FailureKind::TemporarilyUnavailable),
    );
    fixture.session.drain();
    assert_eq!(fixture.users.count(), baseline);
    assert_eq!(fixture.session.view_model().session_status_line, expected);
    assert!(
        fixture
            .session
            .shell
            .projection()
            .session_control_requests
            .pending()
            .is_none()
    );
}

#[test]
fn service_and_startup_submission_rejections_are_scoped_and_do_not_refresh() {
    let mut fixture = Fixture::new(true);
    let error = Err(FailureKind::TemporarilyUnavailable);

    fixture.page(AppPage::Services);
    let model = fixture.session.view_model();
    let name = &model.services[model.list_cursor].title;
    let services = fixture.services.count();
    fixture.service_action(ServiceAction::Restart);
    let expected = control_outcome_text(
        service_action_label(ServiceAction::Restart),
        name,
        false,
        error,
    );
    let model = fixture.session.view_model();
    assert_eq!(
        model.service_controls.feedback.as_deref(),
        Some(expected.as_str())
    );
    assert!(
        fixture
            .session
            .shell
            .projection()
            .service_control_requests
            .pending()
            .is_none()
    );
    assert_eq!(fixture.services.count(), services);
    fixture.session.set_search("fixture-no-matching-service");
    let model = fixture.session.view_model();
    assert!(
        model.services.is_empty(),
        "expected an actually empty filtered table"
    );
    let (lines, _) = body_rows_at(&model, 120, 12, 0);
    assert!(lines.iter().any(|row| row.text == expected));

    fixture.page(AppPage::Startup);
    let startup = fixture.entries.count();
    fixture.inventory_action(InventoryAction::Startup(false));
    let req = fixture.startup.last();
    let expected = control_outcome_text(
        startup_action_label(false),
        &req.payload.entry.name,
        false,
        error,
    );
    let model = fixture.session.view_model();
    assert_eq!(model.startup_status_line, expected);
    assert!(
        fixture
            .session
            .shell
            .projection()
            .startup_control_requests
            .pending()
            .is_none()
    );
    assert_eq!(fixture.entries.count(), startup);
    fixture.session.set_search("fixture-no-matching-startup");
    let model = fixture.session.view_model();
    assert!(
        model.startup.is_empty(),
        "expected an actually empty filtered table"
    );
    let (lines, _) = body_rows_at(&model, 120, 12, 0);
    assert!(lines.iter().any(|row| row.text == expected));
}

#[test]
fn users_disconnect_receipt_remains_visible_when_its_refresh_empties_the_table() {
    let mut fixture = Fixture::new(false);
    fixture.page(AppPage::Users);
    let before = fixture.users.count();
    fixture.inventory_action(InventoryAction::Session(SessionControlAction::Disconnect));
    assert_eq!(fixture.users.count(), before);
    let action = fixture.login.last();
    let outcome = SessionControlOutcome {
        request_id: action.payload.request_id,
        identity: action.payload.identity.clone(),
        action: action.payload.action,
        result: Ok(()),
    };
    fixture.reply(
        &action,
        1,
        PlatformEvent::Sessions(SessionEvent::Control(outcome)),
    );
    fixture.session.drain();
    assert_eq!(fixture.users.count(), before + 1);
    let inventory = fixture.users.last();
    fixture.reply(
        &inventory,
        2,
        PlatformEvent::Sessions(SessionEvent::Snapshot(PartialSourceSnapshot {
            items: Vec::new(),
            sources: Vec::new(),
        })),
    );
    fixture.session.drain();
    let model = fixture.session.view_model();
    assert!(model.sessions.is_empty() && model.inventory_controls.target.is_none());
    let target = format!(
        "{} {}",
        t("users.session_word"),
        action.payload.identity.session_id.as_str()
    );
    let expected = control_outcome_text(
        session_control_action_label(action.payload.action),
        &target,
        true,
        Ok(()),
    );
    let (body, _) = body_rows_at(&model, 120, 20, 0);
    assert!(
        body.iter().any(|row| row.text == expected),
        "empty table swallowed the receipt: {body:?}"
    );
    assert!(body.iter().any(|row| row.text == t("users.no_sessions")));
}

fn end_task(fixture: &mut Fixture) -> RequestEnvelope<ProcessControlRequest> {
    fixture.session.request_end_task();
    assert!(fixture.session.confirmation_active());
    fixture.session.confirm_overlay();
    fixture.process.last()
}

fn completed_end(request: &RequestEnvelope<ProcessControlRequest>) -> PlatformEvent {
    let ProcessControlRequest::EndTask(target) = &request.payload else {
        panic!("only a frozen single-process request is expected");
    };
    PlatformEvent::Processes(ProcessEvent::EndTaskCompleted(target.clone()))
}

fn assert_process_receipt(fixture: &Fixture, expected: &str) {
    let model = fixture.session.view_model();
    assert_eq!(
        model.proc_action_feedback.as_deref(),
        Some(expected),
        "the existing Applications action bar should get the correlated receipt"
    );
    let (rows, _) = body_rows_at(&model, 120, 16, 0);
    assert!(rows.iter().any(|row| row.text == expected), "{rows:?}");
}

#[test]
fn process_control_success_refreshes_the_paused_process_inventory_once() {
    let mut fixture = Fixture::new(false);
    fixture.page(AppPage::Applications);
    fixture.session.set_process_view(ProcessView::Flat);
    fixture.session.focus_demo_leaf(4201);
    assert!(fixture.session.shell.paused());
    let baseline = fixture.processes.count();

    let old = end_task(&mut fixture);
    let current = end_task(&mut fixture);
    assert_ne!(old.id, current.id);
    fixture.reply(&old, 1, completed_end(&old));
    fixture.session.drain();
    assert_eq!(
        fixture.processes.count(),
        baseline,
        "superseded process work must not refresh"
    );
    assert!(
        fixture.session.view_model().proc_action_feedback.is_none(),
        "a stale completion must not be shown as the user's result"
    );

    fixture.reply(&current, 2, completed_end(&current));
    fixture.session.drain();
    assert_eq!(fixture.processes.count(), baseline + 1);
    assert_eq!(
        fixture.processes.last().payload,
        ProcessListRequest::Refresh
    );
    let ProcessControlRequest::EndTask(target) = &current.payload else {
        panic!("the app-host was sent a different action");
    };
    let expected = process_control_notice_text(&ProcessControlKind::EndTask, target.pid, Ok(())).0;
    assert_eq!(
        fixture.session.shell.feedback_text(),
        expected,
        "the refresh must not hide the receipt"
    );
    assert_process_receipt(&fixture, &expected);
    for _ in 0..3 {
        fixture.session.drain();
    }
    assert_process_receipt(&fixture, &expected);
    fixture.reply(&current, 2, completed_end(&current));
    fixture.session.drain();
    assert_eq!(
        fixture.processes.count(),
        baseline + 1,
        "the reply is one-shot"
    );
    assert_process_receipt(&fixture, &expected);
    let expires = fixture.session.feedback_tick + FeedbackLifecycle::SHORT_DURATION;
    fixture.session.advance_process_receipt_tick(expires);
    assert!(
        fixture.session.view_model().proc_action_feedback.is_none(),
        "the existing timed lifecycle should expire the success without another event"
    );

    let rejected = end_task(&mut fixture);
    fixture.fail_process(&rejected, 3);
    fixture.session.drain();
    assert_eq!(
        fixture.processes.count(),
        baseline + 1,
        "a failed action must not refresh"
    );
    let expected = process_control_notice_text(
        &ProcessControlKind::EndTask,
        target.pid,
        Err(FailureKind::PermissionDenied),
    )
    .0;
    assert_process_receipt(&fixture, &expected);
    fixture.reply(
        &fixture.processes.last(),
        4,
        PlatformEvent::Processes(ProcessEvent::Snapshot(Arc::new(Vec::new()))),
    );
    fixture.session.drain();
    assert!(
        fixture.session.view_model().rows.is_empty(),
        "actual refresh replaced the table"
    );
    assert_process_receipt(&fixture, &expected);
    fixture.page(AppPage::Services);
    assert!(fixture.session.view_model().proc_action_feedback.is_none());
    assert!(
        fixture
            .session
            .view_model()
            .service_controls
            .feedback
            .is_none()
    );
}

#[test]
fn startup_receipt_with_current_epoch_but_wrong_target_or_desired_is_ignored() {
    let mut fixture = Fixture::new(false);
    fixture.page(AppPage::Startup);
    let baseline = fixture.entries.count();
    fixture.inventory_action(InventoryAction::Startup(false));
    let req = fixture.startup.last();
    let outcome = StartupControlOutcome {
        request_id: req.payload.request_id,
        target_id: req.payload.entry.id.clone(),
        target_name: req.payload.entry.name.clone(),
        enabled: req.payload.enabled,
        result: Ok(()),
    };
    let mut wrong = outcome.clone();
    wrong.target_id = "fixture:wrong.entry".into();
    fixture.reply(
        &req,
        1,
        PlatformEvent::Startup(StartupEvent::Control(wrong)),
    );
    fixture.session.drain();
    assert_eq!(
        fixture.entries.count(),
        baseline,
        "another entry cannot complete this action"
    );
    let mut wrong = outcome.clone();
    wrong.enabled = !wrong.enabled;
    fixture.reply(
        &req,
        2,
        PlatformEvent::Startup(StartupEvent::Control(wrong)),
    );
    fixture.session.drain();
    assert_eq!(
        fixture.entries.count(),
        baseline,
        "another desired state cannot complete this action"
    );
    fixture.reply(
        &req,
        3,
        PlatformEvent::Startup(StartupEvent::Control(outcome.clone())),
    );
    fixture.session.drain();
    assert_eq!(
        fixture.entries.count(),
        baseline + 1,
        "bad responses do not consume the correct request"
    );
    assert_eq!(
        fixture.session.view_model().startup_status_line,
        control_outcome_text(
            startup_action_label(outcome.enabled),
            &outcome.target_name,
            false,
            Ok(())
        )
    );
}
