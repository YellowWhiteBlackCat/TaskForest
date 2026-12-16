//! test-intent: behavior
//! Verify the full NSH → shell → app-host path with in-memory native
//! request ports. No fixture starts, stops or edits an actual service.

use super::super::Session;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use taskforest_contract::{
    CapabilityCatalog, CapabilityDescriptor, CapabilityId, CapabilityRequest, CapabilitySnapshot,
    CapabilityStatus, EventEnvelope, EventPort, EventPortError, EventSequence, RequestEnvelope,
    RequestPort, SubmissionError,
};
use taskforest_core::core::identity::ProviderId;
use taskforest_core::core::services::ServiceAction;
use taskmanager_application::{
    AppAction, AppPage, PlatformClient, PlatformEvent, PlatformFacets, PlatformHandle,
    ServiceControlOutcome, ServiceControlRequest, ServiceEvent, ServiceFacets,
    ServiceInventoryRequest, ServiceUpdate,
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
    let anchor = session
        .view_model()
        .service_controls
        .target
        .expect("current service identity");
    session.request_service_control_for(&anchor, ServiceAction::Start);
    assert!(session.view_model().overlay.is_some());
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
