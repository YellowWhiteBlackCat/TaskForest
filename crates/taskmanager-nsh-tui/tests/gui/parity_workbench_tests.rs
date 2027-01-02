//! test-intent: behavior
//! The terminal host mounts the shared parity workbench and reaches the
//! DIAG-0903/0904 workflows through the shared session; no live collector.

use ratatui::crossterm::event::KeyCode;
use taskmanager_application::PlatformEvent;
use taskmanager_application::i18n::{parity_capability_label, t};
use taskmanager_application::parity_workbench::ParityCapability;
use taskmanager_shell::fixture::demo_app;

use super::Screen;
use super::inspector_routes::click_caption;

#[test]
fn workbench_opens_file_occupation_and_port_browser_with_typed_states() {
    let mut screen = Screen::demo(160, 48);
    let initial = screen.showing("4201");
    assert!(initial.contains(&format!("F8 {}", t("workbench.title"))));

    screen.key(KeyCode::F(8));
    let workbench = screen.showing(t("workbench.platform_scope"));
    assert!(workbench.contains(t("workbench.title")), "{workbench}");

    click_caption(
        &mut screen,
        &format!(
            "[{}]",
            parity_capability_label(ParityCapability::FileOccupationAudit)
        ),
    );
    screen.showing(&format!("[{}]", t("file_occupation.workflow")));
    click_caption(&mut screen, &format!("[{}]", t("file_occupation.workflow")));
    let occupation = screen.showing(t("file_occupation.no_scan"));
    assert!(occupation.contains(t("file_occupation.title")));
    click_caption(
        &mut screen,
        &format!("[{}]", t("file_occupation.ghost_audit")),
    );
    let failed = screen.showing(t("proc_insights.worker_disconnected"));
    assert!(failed.contains(t("file_occupation.title")));
    screen.key(KeyCode::Esc);
    let restored = screen.showing("4201");
    assert!(!restored.contains(t("file_occupation.title")));

    screen.key(KeyCode::F(8));
    screen.showing(t("workbench.platform_scope"));
    click_caption(
        &mut screen,
        &format!(
            "[{}]",
            parity_capability_label(ParityCapability::PortConnectionBrowser)
        ),
    );
    screen.showing(&format!("[{}]", t("port_browser.workflow")));
    click_caption(&mut screen, &format!("[{}]", t("port_browser.workflow")));
    let ports = screen.showing(t("port_browser.no_scan"));
    assert!(ports.contains(t("port_browser.title")));
    click_caption(
        &mut screen,
        &format!("[{}]", t("port_browser.mode_listeners")),
    );
    let listeners = screen.showing(&format!("▸ [{}]", t("port_browser.mode_listeners")));
    assert!(listeners.contains(t("port_browser.title")));
    click_caption(&mut screen, &format!("[{}]", t("port_browser.scan")));
    let failed = screen.showing(t("proc_insights.worker_disconnected"));
    assert!(failed.contains(t("port_browser.title")));
    screen.key(KeyCode::Esc);
    let restored = screen.showing("4201");
    assert!(!restored.contains(t("port_browser.title")));
}

struct SocketCatalog(taskforest_contract::CapabilitySnapshot);

impl taskforest_contract::CapabilityCatalog for SocketCatalog {
    fn snapshot(&self) -> taskforest_contract::CapabilitySnapshot {
        self.0.clone()
    }
}

struct SocketEvents(
    std::sync::Mutex<std::collections::VecDeque<taskforest_contract::EventEnvelope<PlatformEvent>>>,
);

impl taskforest_contract::EventPort for SocketEvents {
    type Event = PlatformEvent;

    fn try_recv(
        &self,
    ) -> Result<
        Option<taskforest_contract::EventEnvelope<Self::Event>>,
        taskforest_contract::EventPortError,
    > {
        Ok(self.0.lock().expect("socket fixture events").pop_front())
    }
}

struct SocketPort<R> {
    attempts: std::sync::Mutex<Vec<taskforest_contract::RequestEnvelope<R>>>,
}

impl<R: Clone> SocketPort<R> {
    fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            attempts: std::sync::Mutex::default(),
        })
    }

    fn count(&self) -> usize {
        self.attempts.lock().expect("socket fixture requests").len()
    }

    fn last(&self) -> taskforest_contract::RequestEnvelope<R> {
        self.attempts
            .lock()
            .expect("socket fixture requests")
            .last()
            .cloned()
            .expect("one attempted request")
    }
}

impl<R: taskforest_contract::CapabilityRequest + Send + 'static> taskforest_contract::RequestPort
    for SocketPort<R>
{
    type Request = R;

    fn try_submit(
        &self,
        request: taskforest_contract::RequestEnvelope<R>,
    ) -> Result<(), taskforest_contract::SubmissionError> {
        self.attempts
            .lock()
            .expect("socket fixture requests")
            .push(request);
        Ok(())
    }
}

#[test]
fn port_browser_disconnect_selection_arms_confirmation() {
    use std::net::SocketAddr;
    use taskforest_contract::{
        CapabilityDescriptor, CapabilityId, CapabilitySnapshot, CapabilityStatus, EventEnvelope,
        EventSequence, PlatformAxis,
    };
    use taskforest_core::core::port_browser::{
        HostListenerInventory, PortBrowserSnapshot, ProcessSocketInventory,
    };
    use taskforest_core::{
        ConnectionAddressFamily, ConnectionState, ConnectionTransport, DeviceState,
        ProcessConnection, ProcessIdentity, ProcessNetworkSnapshot, ProviderId,
    };
    use taskmanager_application::i18n::t;
    use taskmanager_application::{
        PlatformClient, PlatformFacets, PlatformHandle, SocketControlRequest, SocketInventoryEvent,
        SocketInventoryRequest, SystemFacets,
    };
    use taskmanager_nsh_surface::bridge::{PortBrowserAction, Session};

    let events = std::sync::Arc::new(SocketEvents(std::sync::Mutex::default()));
    let inventory = SocketPort::<SocketInventoryRequest>::new();
    let control = SocketPort::<SocketControlRequest>::new();
    let catalog = SocketCatalog(CapabilitySnapshot::from_descriptors(
        [
            CapabilityId::NETWORK_SOCKET_INVENTORY,
            CapabilityId::NETWORK_SOCKET_CONTROL,
        ]
        .into_iter()
        .map(|id| CapabilityDescriptor {
            id,
            status: CapabilityStatus::Available,
            providers: vec![ProviderId::borrowed("fixture.socket")],
            observed_at_ms: 1,
            last_success_at_ms: None,
        }),
    ));
    let platform = PlatformClient::new(PlatformHandle::new(
        std::sync::Arc::new(catalog),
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
    let connection = |local: SocketAddr, remote: SocketAddr, state| ProcessConnection {
        transport: ConnectionTransport::Tcp,
        family: ConnectionAddressFamily::Ipv4,
        local: local.into(),
        remote: remote.into(),
        state,
        provider_key: None,
        rtt_ms: None,
        send_queue_bytes: None,
        recv_queue_bytes: None,
    };
    let snapshot = PortBrowserSnapshot {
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
                        "0.0.0.0:8080".parse().expect("listener local"),
                        "0.0.0.0:0".parse().expect("listener remote"),
                        ConnectionState::Listen,
                    ),
                    connection(
                        "127.0.0.1:40000".parse().expect("local"),
                        "198.51.100.10:443".parse().expect("remote"),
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
    };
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
                SocketInventoryEvent::Snapshot(snapshot),
            )),
        });
    session.drain();
    let view = session
        .view_model()
        .port_browser
        .expect("port browser open");
    let index = view
        .rows
        .iter()
        .position(|row| row.contains("443") && row.contains("PID 100"))
        .expect("established connection row");
    assert!(!view.can_disconnect);
    session.port_browser_action(PortBrowserAction::SelectRow(index));
    assert!(
        session
            .view_model()
            .port_browser
            .expect("port browser open")
            .can_disconnect
    );
    assert_eq!(control.count(), 0);
    session.port_browser_action(PortBrowserAction::DisconnectSelected);
    let overlay = session.view_model().overlay.expect("confirmation overlay");
    assert_eq!(overlay.title, t("port_browser.confirm_title"));
    assert!(overlay.body.contains("127.0.0.1:40000"));
    assert_eq!(control.count(), 0, "arming must not submit");
    session.confirm_overlay();
    assert_eq!(control.count(), 1);
    let command = &control.last().payload.command;
    assert_eq!(command.target.process.pid(), 100);
    assert_eq!(command.target.process.start_token(), 7_000);
    assert_eq!(
        command.target.connection.local,
        "127.0.0.1:40000".parse().expect("local")
    );
    assert_eq!(
        command.target.connection.remote,
        "198.51.100.10:443".parse().expect("remote")
    );
    assert_eq!(command.observed_state, ConnectionState::Established);
}
