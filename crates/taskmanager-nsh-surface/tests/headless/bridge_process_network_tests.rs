// test-intent: behavior
//! Properties → Shell network-authorization seam over a recording port.
//! No native prompt, privilege helper, packet capture, or real process I/O
//! is started by these tests.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use taskforest_contract::{
    CapabilityCatalog, CapabilityDescriptor, CapabilityId, CapabilitySnapshot, CapabilityStatus,
    EventEnvelope, EventPort, EventPortError, EventSequence, OperationFailure, ProviderFailure,
    RequestEnvelope, RequestId, RequestPort, SubmissionError,
};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::identity::ProviderId;
use taskmanager_application::{
    AppAction, AppPage, NetworkEscalationState, PlatformClient, PlatformEvent, PlatformFacets,
    PlatformHandle, ProcessDetailsSection, ProcessEvent, ProcessFacets, ProcessInsightFacet,
    ProcessInsightFacetState, ProcessInsightUnavailable, ProcessNetworkEscalationRequest,
};
use taskmanager_shell::fixture::process_insights::{
    process_insights_projection_from_snapshot, process_insights_snapshot,
};
use taskmanager_shell::fixture::{ProjectionSeedFact, demo_app, seed_projection_fact};

use super::*;

const PROVIDER: &str = "fixture.network-escalation";

#[derive(Clone)]
struct Catalog(CapabilitySnapshot);

impl CapabilityCatalog for Catalog {
    fn snapshot(&self) -> CapabilitySnapshot {
        self.0.clone()
    }
}

#[derive(Default)]
struct RecordingPort(Mutex<Vec<RequestEnvelope<ProcessNetworkEscalationRequest>>>);

impl RequestPort for RecordingPort {
    type Request = ProcessNetworkEscalationRequest;

    fn try_submit(&self, request: RequestEnvelope<Self::Request>) -> Result<(), SubmissionError> {
        self.0
            .lock()
            .expect("recording network request")
            .push(request);
        Ok(())
    }
}

#[derive(Default)]
struct Events(Mutex<VecDeque<EventEnvelope<PlatformEvent>>>);

impl EventPort for Events {
    type Event = PlatformEvent;

    fn try_recv(&self) -> Result<Option<EventEnvelope<Self::Event>>, EventPortError> {
        Ok(self.0.lock().expect("network events").pop_front())
    }
}

struct Harness {
    session: Session,
    port: Arc<RecordingPort>,
    events: Arc<Events>,
}

impl Harness {
    fn new(status: CapabilityStatus, providers: Vec<ProviderId>) -> Self {
        let catalog = CapabilitySnapshot::from_descriptors([CapabilityDescriptor {
            id: CapabilityId::PROCESS_NETWORK_ESCALATION,
            status,
            providers,
            observed_at_ms: 1,
            last_success_at_ms: None,
        }]);
        let port = Arc::new(RecordingPort::default());
        let events = Arc::new(Events::default());
        let platform = PlatformClient::new(PlatformHandle::new(
            Arc::new(Catalog(catalog)),
            events.clone(),
            PlatformFacets::default()
                .with_process(ProcessFacets::default().with_network_escalation(port.clone())),
        ));
        let mut session = Session::with_defaults(demo_app(), Some(platform), false, None);
        session.act(AppAction::SelectPage(AppPage::Applications));
        Self {
            session,
            port,
            events,
        }
    }

    fn request_ids(&self) -> Vec<RequestId> {
        self.port
            .0
            .lock()
            .expect("network request list")
            .iter()
            .map(|request| request.id)
            .collect()
    }

    fn push_success(&self, request_id: RequestId) {
        self.events
            .0
            .lock()
            .expect("network event list")
            .push_back(EventEnvelope {
                request_id,
                capability: CapabilityId::PROCESS_NETWORK_ESCALATION,
                provider: Some(ProviderId::borrowed(PROVIDER)),
                sequence: EventSequence::new(1),
                observed_at_ms: 2,
                outcome: Ok(PlatformEvent::Processes(
                    ProcessEvent::NetworkCaptureEscalated,
                )),
            });
    }

    fn push_failure(&self, request_id: RequestId, failure: FailureKind) {
        self.events
            .0
            .lock()
            .expect("network event list")
            .push_back(EventEnvelope {
                request_id,
                capability: CapabilityId::PROCESS_NETWORK_ESCALATION,
                provider: Some(ProviderId::borrowed(PROVIDER)),
                sequence: EventSequence::new(1),
                observed_at_ms: 2,
                outcome: Err(OperationFailure {
                    request_id,
                    capability: CapabilityId::PROCESS_NETWORK_ESCALATION,
                    sequence: EventSequence::new(1),
                    kind: failure,
                    retry: ProviderFailure::from_kind(failure).retry(),
                    provider: Some(ProviderId::borrowed(PROVIDER)),
                    observed_at_ms: 2,
                }),
            });
    }
}

fn open_network_denied(harness: &mut Harness) -> PropertiesLease {
    harness.session.focus_demo_leaf(4201);
    harness.session.open_properties();
    let lease = harness
        .session
        .view_model()
        .properties
        .expect("properties lease")
        .lease;
    assert!(harness.session.apply_process_properties(
        lease,
        PropertiesAction::Section(ProcessDetailsSection::Insights),
    ));
    let target = harness
        .session
        .shell
        .process_properties_target()
        .expect("frozen target")
        .clone();
    let mut projection =
        process_insights_projection_from_snapshot(target, process_insights_snapshot())
            .expect("fixture projection");
    projection.network = ProcessInsightFacetState::Unavailable(
        ProcessInsightUnavailable::Provider(FailureKind::RequiresEscalation),
    );
    seed_projection_fact(
        &mut harness.session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
    assert_eq!(
        harness
            .session
            .view_model()
            .properties
            .expect("network properties")
            .insight
            .facet,
        ProcessInsightFacet::Network
    );
    lease
}

#[test]
fn registered_requires_escalation_network_facet_submits_once_and_reaches_ready() {
    let mut harness = Harness::new(
        CapabilityStatus::RequiresEscalation,
        vec![ProviderId::borrowed(PROVIDER)],
    );
    let lease = open_network_denied(&mut harness);
    let properties = harness
        .session
        .view_model()
        .properties
        .expect("network properties");
    assert_eq!(
        properties.network_escalation_status(),
        Some(NetworkEscalationState::Closed)
    );
    let action = properties
        .network_escalation_action()
        .expect("explicit authorization action");
    assert!(harness.session.apply_process_properties(lease, action));
    assert_eq!(harness.request_ids().len(), 1);
    assert!(matches!(
        harness
            .session
            .view_model()
            .properties
            .expect("pending properties")
            .network_escalation_status(),
        Some(NetworkEscalationState::Loading(_))
    ));
    assert!(
        !harness
            .session
            .apply_process_properties(lease, PropertiesAction::AuthorizeNetwork)
    );
    assert_eq!(harness.request_ids().len(), 1, "loading blocks a duplicate");

    let request_id = harness.request_ids()[0];
    harness.push_success(request_id);
    harness.session.drain();
    assert!(matches!(
        harness.session.shell.network_escalation_state(),
        NetworkEscalationState::Ready(_)
    ));
    assert_eq!(
        harness
            .session
            .view_model()
            .properties
            .expect("ready properties")
            .network_escalation_action(),
        None
    );
}

#[test]
fn unsupported_or_unregistered_owner_never_offers_network_authorization() {
    for (status, providers) in [
        (CapabilityStatus::Unsupported, Vec::new()),
        (
            CapabilityStatus::PermissionRequired,
            vec![ProviderId::borrowed(PROVIDER)],
        ),
        (
            CapabilityStatus::MissingDependency,
            vec![ProviderId::borrowed(PROVIDER)],
        ),
    ] {
        let mut harness = Harness::new(status, providers);
        let lease = open_network_denied(&mut harness);
        let properties = harness
            .session
            .view_model()
            .properties
            .expect("network properties");
        assert_eq!(properties.network_escalation_status(), None);
        assert_eq!(properties.network_escalation_action(), None);
        assert!(
            !harness
                .session
                .apply_process_properties(lease, PropertiesAction::AuthorizeNetwork)
        );
        assert!(harness.request_ids().is_empty());
    }
}

#[test]
fn failed_owner_request_is_visible_and_old_leases_cannot_retry_after_reopen() {
    let mut harness = Harness::new(
        CapabilityStatus::TemporarilyUnavailable,
        vec![ProviderId::borrowed(PROVIDER)],
    );
    let old = open_network_denied(&mut harness);
    let action = harness
        .session
        .view_model()
        .properties
        .expect("network properties")
        .network_escalation_action()
        .expect("authorization action");
    assert!(harness.session.apply_process_properties(old, action));
    let request_id = harness.request_ids()[0];
    harness.push_failure(request_id, FailureKind::PermissionDenied);
    harness.session.drain();
    assert!(matches!(
        harness.session.shell.network_escalation_state(),
        NetworkEscalationState::Failed(_)
    ));
    assert!(
        harness
            .session
            .view_model()
            .properties
            .expect("failed properties")
            .network_escalation_action()
            .is_some()
    );

    assert!(
        harness
            .session
            .apply_process_properties(old, PropertiesAction::Close)
    );
    let current = open_network_denied(&mut harness);
    assert_ne!(old, current);
    assert!(
        !harness
            .session
            .apply_process_properties(old, PropertiesAction::AuthorizeNetwork)
    );
    assert_eq!(harness.request_ids().len(), 1);
}
