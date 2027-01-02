// test-intent: behavior
use super::super::workbench::WorkbenchAction;
use super::{PortBrowserAction, PortBrowserMode, Session};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use taskforest_contract::{
    CapabilityCatalog, CapabilityDescriptor, CapabilityId, CapabilityRequest, CapabilitySnapshot,
    CapabilityStatus, EventEnvelope, EventPort, EventPortError, EventSequence, OperationFailure,
    PlatformAxis, RequestEnvelope, RequestId, RequestPort, RetryDisposition, SubmissionError,
};
use taskforest_core::FailureKind;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::port_browser::{
    HostListenerInventory, PortBrowserSnapshot, ProcessSocketInventory,
};
use taskforest_core::{
    ConnectionAddressFamily, ConnectionState, ConnectionTransport, DeviceState, DeviceStatus,
    ProcessConnection, ProcessIdentity, ProcessNetworkSnapshot, ProviderId,
};
use taskmanager_application::i18n::{diagnostic_evidence_state_label, t};
use taskmanager_application::{
    ConfirmationKind, CorrelatedSocketInventoryEvent, ParityCapability, PlatformClient,
    PlatformEvent, PlatformEventBatch, PlatformEventContext, PlatformFacets, PlatformHandle,
    SocketControlRequest, SocketInventoryEvent, SocketInventoryRequest, SystemFacets,
};
use taskmanager_shell::fixture::demo_app;

fn connection(
    local: ([u8; 4], u16),
    remote: ([u8; 4], u16),
    state: ConnectionState,
) -> ProcessConnection {
    ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: std::net::SocketAddr::from((local.0, local.1)).into(),
        remote: std::net::SocketAddr::from((remote.0, remote.1)).into(),
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    }
}

fn complete_snapshot() -> PortBrowserSnapshot {
    PortBrowserSnapshot {
        observed_at_ms: Some(1_000),
        processes: vec![ProcessSocketInventory {
            identity: ProcessIdentity {
                pid: 100,
                start_token: 7_000,
            },
            process_name: Some("web".into()),
            service: None,
            container: None,
            network: ProcessNetworkSnapshot {
                state: DeviceState::healthy(1_000),
                connections: vec![
                    connection(
                        ([0, 0, 0, 0], 8_080),
                        ([0, 0, 0, 0], 0),
                        ConnectionState::Listen,
                    ),
                    connection(
                        ([127, 0, 0, 1], 40_000),
                        ([198, 51, 100, 10], 443),
                        ConnectionState::Established,
                    ),
                ],
                ..ProcessNetworkSnapshot::default()
            },
        }],
        host_listeners: Some(HostListenerInventory {
            state: DeviceState::healthy(1_000),
            listeners: Vec::new(),
        }),
    }
}

fn correlated(snapshot: PortBrowserSnapshot) -> CorrelatedSocketInventoryEvent {
    let context = PlatformEventContext {
        request_id: RequestId::new(1).expect("request id"),
        capability: CapabilityId::NETWORK_SOCKET_INVENTORY,
        provider: Some(ProviderId::borrowed("fixture.socket-inventory")),
        sequence: EventSequence::new(1),
        observed_at_ms: 1_000,
    };
    CorrelatedSocketInventoryEvent::new(context, SocketInventoryEvent::Snapshot(snapshot))
}

#[test]
fn port_browser_stays_typed_before_scan_and_rejects_invalid_port() {
    let mut session = Session::demo();
    session.open_port_browser();
    let view = session
        .view_model()
        .port_browser
        .expect("port browser panel is open");
    assert_eq!(view.status, t("port_browser.no_scan"));
    assert!(!view.available);
    assert!(view.summary.is_none());
    assert!(view.rows.is_empty());

    session.port_browser_action(PortBrowserAction::SetPort("not-a-port".into()));
    session.port_browser_action(PortBrowserAction::Scan);
    let view = session
        .view_model()
        .port_browser
        .expect("panel remains open");
    assert_eq!(view.status, t("port_browser.invalid_port"));
    assert!(view.rows.is_empty());
    assert!(view.failures.is_empty());

    session.port_browser_action(PortBrowserAction::SetPort(String::new()));
    session.port_browser_action(PortBrowserAction::SetState("not-a-state".into()));
    session.port_browser_action(PortBrowserAction::Scan);
    let view = session
        .view_model()
        .port_browser
        .expect("panel remains open");
    assert_eq!(view.status, t("port_browser.invalid_state"));
}

#[test]
fn observed_snapshot_projects_rows_listener_topology_and_workbench_state() {
    let mut session = Session::demo();
    session.open_port_browser();
    session.port_browser_action(PortBrowserAction::SetPort("8080".into()));
    let mut batch = PlatformEventBatch::default();
    batch
        .socket_inventory_events
        .push(correlated(complete_snapshot()));
    let _ = session.shell.apply_platform_batch(batch);

    let view = session.view_model().port_browser.expect("panel is open");
    assert!(view.summary.is_some());
    assert_eq!(view.rows.len(), 1);
    assert!(view.rows[0].contains("8080"));
    assert!(view.rows[0].contains("PID 100"));
    assert!(view.rows[0].contains("web"));
    assert!(!view.no_match);
    assert!(view.failures.is_empty());

    session.port_browser_action(PortBrowserAction::SetState("ESTABLISHED".into()));
    let view = session.view_model().port_browser.expect("panel is open");
    assert!(view.rows.is_empty());
    assert!(view.no_match);
    session.port_browser_action(PortBrowserAction::SetState(String::new()));
    session.port_browser_action(PortBrowserAction::SetPort(String::new()));
    session.port_browser_action(PortBrowserAction::SetAddress("127.0.0.1".into()));
    let view = session.view_model().port_browser.expect("panel is open");
    assert_eq!(view.address, "127.0.0.1");
    assert_eq!(view.rows.len(), 1);
    assert!(view.rows[0].contains("443"));
    session.port_browser_action(PortBrowserAction::SetAddress("10.0.0.1".into()));
    let view = session.view_model().port_browser.expect("panel is open");
    assert!(view.rows.is_empty());
    assert!(view.no_match);
    session.port_browser_action(PortBrowserAction::SetAddress(String::new()));
    session.port_browser_action(PortBrowserAction::SetMode(PortBrowserMode::Listeners));
    let view = session.view_model().port_browser.expect("panel is open");
    assert_eq!(view.mode, PortBrowserMode::Listeners);
    assert_eq!(view.rows.len(), 1);
    assert!(view.summary.is_some());
    assert!(!view.no_match);

    session.open_workbench();
    session.workbench_action(WorkbenchAction::Select(
        ParityCapability::PortConnectionBrowser,
    ));
    let workbench = session.view_model().workbench.expect("workbench panel");
    let selected = workbench.selected_capability().expect("selected");
    assert!(selected.rows.len() >= 2);
    assert!(
        selected
            .rows
            .iter()
            .any(|row| row.contains("fixture.socket-inventory"))
    );
    session.workbench_action(WorkbenchAction::OpenPortBrowser);
    assert!(session.view_model().port_browser.is_some());
}

#[test]
fn partial_snapshot_and_provider_failure_never_claim_no_match() {
    let mut session = Session::demo();
    session.open_port_browser();
    let mut snapshot = complete_snapshot();
    snapshot.processes[0].network.state = DeviceState {
        status: DeviceStatus::PermissionDenied,
        last_success_ms: None,
    };
    snapshot.processes[0].network.connections.clear();
    let mut batch = PlatformEventBatch::default();
    batch.socket_inventory_events.push(correlated(snapshot));
    let _ = session.shell.apply_platform_batch(batch);
    let view = session.view_model().port_browser.expect("panel is open");
    assert!(view.rows.is_empty());
    assert!(!view.no_match);
    assert_eq!(view.failures.len(), 1);
    assert!(
        view.summary
            .as_deref()
            .is_some_and(|s| s.contains(t("port_browser.availability.partial")))
    );

    let mut failure_batch = PlatformEventBatch::default();
    failure_batch.failures.push(OperationFailure {
        request_id: RequestId::new(2).expect("request id"),
        capability: CapabilityId::NETWORK_SOCKET_INVENTORY,
        sequence: EventSequence::new(2),
        kind: FailureKind::TimedOut,
        retry: RetryDisposition::RetryLater,
        provider: None,
        observed_at_ms: 2_000,
    });
    super::observe_batch(&mut session.port_browser, &failure_batch);
    let view = session.view_model().port_browser.expect("panel is open");
    assert_eq!(
        view.status,
        diagnostic_evidence_state_label(DiagnosticEvidenceState::ExternalBlocked)
    );
}

struct SocketCatalog(CapabilitySnapshot);

impl CapabilityCatalog for SocketCatalog {
    fn snapshot(&self) -> CapabilitySnapshot {
        self.0.clone()
    }
}

struct SocketEvents(Mutex<VecDeque<EventEnvelope<PlatformEvent>>>);

impl EventPort for SocketEvents {
    type Event = PlatformEvent;

    fn try_recv(&self) -> Result<Option<EventEnvelope<Self::Event>>, EventPortError> {
        Ok(self.0.lock().expect("socket fixture events").pop_front())
    }
}

struct SocketPort<R> {
    attempts: Mutex<Vec<RequestEnvelope<R>>>,
}

impl<R: Clone> SocketPort<R> {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            attempts: Mutex::default(),
        })
    }

    fn count(&self) -> usize {
        self.attempts.lock().expect("socket fixture requests").len()
    }

    fn last(&self) -> RequestEnvelope<R> {
        self.attempts
            .lock()
            .expect("socket fixture requests")
            .last()
            .cloned()
            .expect("one attempted request")
    }
}

impl<R: CapabilityRequest + Send + 'static> RequestPort for SocketPort<R> {
    type Request = R;

    fn try_submit(&self, request: RequestEnvelope<R>) -> Result<(), SubmissionError> {
        self.attempts
            .lock()
            .expect("socket fixture requests")
            .push(request);
        Ok(())
    }
}

#[test]
fn socket_disconnect_arms_confirmation_and_submits_frozen_command() {
    let events = Arc::new(SocketEvents(Mutex::default()));
    let inventory = SocketPort::<SocketInventoryRequest>::new();
    let control = SocketPort::<SocketControlRequest>::new();
    let capabilities = [
        CapabilityId::NETWORK_SOCKET_INVENTORY,
        CapabilityId::NETWORK_SOCKET_CONTROL,
    ];
    let catalog = SocketCatalog(CapabilitySnapshot::from_descriptors(
        capabilities.into_iter().map(|id| CapabilityDescriptor {
            id,
            status: CapabilityStatus::Available,
            providers: vec![ProviderId::borrowed("fixture.socket")],
            observed_at_ms: 1,
            last_success_at_ms: None,
        }),
    ));
    let platform = PlatformClient::new(PlatformHandle::new(
        Arc::new(catalog),
        events.clone(),
        PlatformFacets::default().with_system(
            SystemFacets::default()
                .with_socket_inventory(inventory.clone())
                .with_socket_control(control.clone()),
        ),
    ))
    .with_host_platform(PlatformAxis::Linux);
    let mut session = Session::with_platform(demo_app(), platform);
    session.open_port_browser();
    session.drain();

    session.port_browser_action(PortBrowserAction::Scan);
    let scan = inventory.last();
    events
        .0
        .lock()
        .expect("socket fixture events")
        .push_back(EventEnvelope {
            request_id: scan.id,
            capability: CapabilityId::NETWORK_SOCKET_INVENTORY,
            provider: Some(ProviderId::borrowed("fixture.socket")),
            sequence: EventSequence::new(1),
            observed_at_ms: scan.submitted_at_ms + 1,
            outcome: Ok(PlatformEvent::SocketInventory(
                SocketInventoryEvent::Snapshot(complete_snapshot()),
            )),
        });
    session.drain();

    let view = session.view_model().port_browser.expect("panel is open");
    let index = view
        .rows
        .iter()
        .position(|row| row.contains("443") && row.contains("PID 100"))
        .expect("established connection row is projected");
    assert!(
        !view.can_disconnect,
        "a row must be selected before disconnect"
    );

    session.port_browser_action(PortBrowserAction::SelectRow(index));
    let view = session.view_model().port_browser.expect("panel is open");
    assert!(view.can_disconnect);
    assert_eq!(
        control.count(),
        0,
        "selection alone must not submit a control"
    );

    session.port_browser_action(PortBrowserAction::DisconnectSelected);
    assert!(session.view_model().port_browser.is_some());
    let overlay = session
        .view_model()
        .overlay
        .expect("confirmation overlay is armed");
    assert_eq!(overlay.title, t("port_browser.confirm_title"));
    assert!(overlay.body.contains("PID 100"), "{}", overlay.body);
    assert!(overlay.body.contains("127.0.0.1:40000"), "{}", overlay.body);
    assert!(
        overlay.body.contains("198.51.100.10:443"),
        "{}",
        overlay.body
    );
    assert!(overlay.body.contains("ESTABLISHED"), "{}", overlay.body);
    assert_eq!(
        session.shell.confirmation_kind(),
        Some(ConfirmationKind::SocketDisconnect)
    );
    assert_eq!(
        control.count(),
        0,
        "arming must not submit before confirmation"
    );

    session.confirm_overlay();
    assert_eq!(control.count(), 1);
    let submitted = control.last();
    let command = &submitted.payload.command;
    assert_eq!(command.target.process.pid(), 100);
    assert_eq!(command.target.process.start_token(), 7_000);
    assert_eq!(
        command.target.connection.local,
        "127.0.0.1:40000".parse().expect("local endpoint")
    );
    assert_eq!(
        command.target.connection.remote,
        "198.51.100.10:443".parse().expect("remote endpoint")
    );
    assert_eq!(command.observed_state, ConnectionState::Established);
    assert!(command.confirmation.confirmed);
    assert_eq!(command.confirmation.target, command.target);
    assert_eq!(submitted.capability, CapabilityId::NETWORK_SOCKET_CONTROL);
}
