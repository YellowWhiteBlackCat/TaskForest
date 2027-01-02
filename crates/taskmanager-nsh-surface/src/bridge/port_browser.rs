//! NSH port/connection browser workflow over the shared DIAG-0904
//! socket-inventory snapshot.
//!
//! The panel owns only interaction state (port/process filters, query/listener
//! mode, loading and typed submission/provider failure). Every row comes from
//! the shared `taskmanager-shell` presentation over the provider-neutral
//! snapshot; the frontend never reads OS sources or invents an owner.

use taskforest_contract::{CapabilityId, SubmissionErrorKind};
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::port_browser::{
    DEFAULT_PORT_QUERY_LIMIT, PortAddressQuery, PortBrowserSnapshot, PortConnectionRow, PortQuery,
    SocketInventoryScanBounds, TcpConnectionTuple, TcpDisconnectTarget,
    tcp_state_is_disconnectable,
};
use taskforest_core::{ConnectionState, ConnectionTransport};
use taskmanager_application::i18n::{
    control_error_detail, diagnostic_evidence_state_label, disconnect_validation_error_label, t,
};
use taskmanager_application::{
    ConfirmationKind, ParityCapabilityProjection, PlatformClient, PlatformEffect,
    PlatformEventBatch, SocketControlEvent, SocketInventoryRequest, disconnect_platform_for_axis,
};
use taskmanager_shell::presentation::{
    port_browser_parity_projection, port_browser_presentation, port_browser_topology_presentation,
};
use taskmanager_shell::queue_effect_result;

use super::file_occupation;
use super::{LocalBar, Session};

/// Which bounded view of the latest snapshot the panel currently shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PortBrowserMode {
    #[default]
    Query,
    Listeners,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortBrowserAction {
    SetPort(String),
    SetProcess(String),
    SetAddress(String),
    SetState(String),
    SetMode(PortBrowserMode),
    SelectRow(usize),
    DisconnectSelected,
    Scan,
    Close,
}

/// Renderable projection of the port/connection browser workflow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortBrowserView {
    pub port: String,
    pub process: String,
    pub address: String,
    pub state: String,
    pub mode: PortBrowserMode,
    /// Typed status line (no scan yet, scanning, invalid port, or typed
    /// failure). Empty when a real query summary is shown.
    pub status: String,
    pub summary: Option<String>,
    pub rows: Vec<String>,
    pub failures: Vec<String>,
    pub no_match: bool,
    pub loading: bool,
    pub available: bool,
    /// Selected result row index in the current query projection.
    pub selected: Option<usize>,
    /// Whether the selected row can arm the controlled TCP disconnect gate.
    pub can_disconnect: bool,
}

#[derive(Clone, Debug)]
pub(super) struct PortBrowserState {
    port: String,
    process: String,
    address: String,
    state: String,
    mode: PortBrowserMode,
    loading: bool,
    invalid_port: bool,
    invalid_state: bool,
    submission_error: Option<SubmissionErrorKind>,
    provider_failure: Option<DiagnosticEvidenceState>,
    selected: Option<usize>,
    pending_disconnect: bool,
    disconnect_error: Option<String>,
    rescan_after_control: bool,
}

impl Default for PortBrowserState {
    fn default() -> Self {
        Self {
            port: String::new(),
            process: String::new(),
            address: String::new(),
            state: String::new(),
            mode: PortBrowserMode::Query,
            loading: false,
            invalid_port: false,
            invalid_state: false,
            submission_error: None,
            provider_failure: None,
            selected: None,
            pending_disconnect: false,
            disconnect_error: None,
            rescan_after_control: false,
        }
    }
}

/// Observe one drained batch before the shell fold runs so the workflow
/// loading/error state follows the same correlated lifecycle as the data.
pub(super) fn observe_batch(state: &mut PortBrowserState, batch: &PlatformEventBatch) {
    if !batch.socket_inventory_events.is_empty() {
        state.loading = false;
        state.invalid_port = false;
        state.invalid_state = false;
        state.submission_error = None;
        state.provider_failure = None;
        state.selected = None;
    }
    for correlated in &batch.socket_control_events {
        let SocketControlEvent::Completed(outcome) = &correlated.event;
        state.pending_disconnect = false;
        match &outcome.result {
            Ok(()) => {
                state.disconnect_error = None;
                state.selected = None;
                state.rescan_after_control = true;
            }
            Err(failure) => {
                state.disconnect_error = Some(control_error_detail(*failure).to_owned());
            }
        }
    }
    if let Some(failure) = batch
        .failures
        .iter()
        .find(|failure| failure.capability == CapabilityId::NETWORK_SOCKET_CONTROL)
    {
        state.pending_disconnect = false;
        state.disconnect_error = Some(control_error_detail(failure.kind).to_owned());
    }
    if let Some(failure) = batch
        .failures
        .iter()
        .find(|failure| failure.capability == CapabilityId::NETWORK_SOCKET_INVENTORY)
    {
        state.loading = false;
        state.submission_error = None;
        state.provider_failure = Some(DiagnosticEvidenceState::from_failure_kind(failure.kind));
    }
}

impl Session {
    pub fn open_port_browser(&mut self) {
        let _ = self.show_bar(LocalBar::PortBrowser);
    }

    pub fn close_port_browser(&mut self) {
        if self.local_bar == LocalBar::PortBrowser {
            self.close_bar(LocalBar::PortBrowser);
        }
    }

    pub fn set_port_browser_port(&mut self, port: String) {
        if self.local_bar == LocalBar::PortBrowser && !self.confirmation_active() {
            self.port_browser.port = port;
            self.port_browser.invalid_port = false;
            self.port_browser.selected = None;
            self.port_browser.disconnect_error = None;
        }
    }

    pub fn set_port_browser_process(&mut self, process: String) {
        if self.local_bar == LocalBar::PortBrowser && !self.confirmation_active() {
            self.port_browser.process = process;
            self.port_browser.selected = None;
            self.port_browser.disconnect_error = None;
        }
    }

    pub fn set_port_browser_address(&mut self, address: String) {
        if self.local_bar == LocalBar::PortBrowser && !self.confirmation_active() {
            self.port_browser.address = address;
            self.port_browser.selected = None;
            self.port_browser.disconnect_error = None;
        }
    }

    pub fn set_port_browser_state(&mut self, state: String) {
        if self.local_bar == LocalBar::PortBrowser && !self.confirmation_active() {
            self.port_browser.state = state;
            self.port_browser.invalid_state = false;
            self.port_browser.selected = None;
            self.port_browser.disconnect_error = None;
        }
    }

    pub fn port_browser_action(&mut self, action: PortBrowserAction) {
        if self.local_bar != LocalBar::PortBrowser || self.confirmation_active() {
            return;
        }
        match action {
            PortBrowserAction::SetPort(port) => {
                self.port_browser.port = port;
                self.port_browser.invalid_port = false;
                self.port_browser.selected = None;
                self.port_browser.disconnect_error = None;
            }
            PortBrowserAction::SetProcess(process) => {
                self.port_browser.process = process;
                self.port_browser.selected = None;
                self.port_browser.disconnect_error = None;
            }
            PortBrowserAction::SetAddress(address) => {
                self.port_browser.address = address;
                self.port_browser.selected = None;
                self.port_browser.disconnect_error = None;
            }
            PortBrowserAction::SetState(state) => {
                self.port_browser.state = state;
                self.port_browser.invalid_state = false;
                self.port_browser.selected = None;
                self.port_browser.disconnect_error = None;
            }
            PortBrowserAction::SetMode(mode) => {
                self.port_browser.mode = mode;
                self.port_browser.selected = None;
                self.port_browser.disconnect_error = None;
            }
            PortBrowserAction::SelectRow(index) => {
                self.port_browser.selected = Some(index);
                self.port_browser.disconnect_error = None;
            }
            PortBrowserAction::DisconnectSelected => self.disconnect_selected(),
            PortBrowserAction::Scan => {
                self.submit_socket_inventory_scan();
            }
            PortBrowserAction::Close => self.close_port_browser(),
        }
    }

    fn submit_socket_inventory_scan(&mut self) {
        let port_text = self.port_browser.port.trim();
        if !port_text.is_empty() && port_text.parse::<u16>().is_err() {
            self.port_browser.invalid_port = true;
            self.port_browser.loading = false;
            return;
        }
        let state_text = self.port_browser.state.trim();
        if !state_text.is_empty() && parse_connection_state(state_text).is_none() {
            self.port_browser.invalid_state = true;
            self.port_browser.loading = false;
            return;
        }
        self.port_browser.invalid_port = false;
        self.port_browser.invalid_state = false;
        self.port_browser.submission_error = None;
        self.port_browser.provider_failure = None;
        self.port_browser.selected = None;
        self.port_browser.disconnect_error = None;
        let request = SocketInventoryRequest::Scan {
            bounds: SocketInventoryScanBounds::default(),
        };
        let Some(platform) = self.platform.as_mut() else {
            self.port_browser.submission_error = Some(SubmissionErrorKind::RuntimeStopped);
            return;
        };
        let effect = PlatformEffect::SocketInventory(request);
        match queue_effect_result(&mut self.shell, platform, effect) {
            Ok(_) => self.port_browser.loading = true,
            Err(kind) => {
                self.port_browser.loading = false;
                self.port_browser.submission_error = Some(kind);
            }
        }
    }

    fn port_browser_query(&self) -> PortQuery {
        let port = self.port_browser.port.trim().parse::<u16>().ok();
        let process = self.port_browser.process.trim();
        let address = self.port_browser.address.trim();
        let state = parse_connection_state(self.port_browser.state.trim());
        PortQuery {
            port,
            address: (!address.is_empty()).then(|| parse_port_address(address)),
            state,
            process_name: (!process.is_empty()).then(|| process.to_owned()),
            limit: DEFAULT_PORT_QUERY_LIMIT,
            ..PortQuery::default()
        }
    }

    fn disconnect_selected(&mut self) {
        let prepared = {
            let Some(snapshot) = self.shell.projection().socket_inventory.as_ref() else {
                self.port_browser.disconnect_error =
                    Some(t("port_browser.disconnect_source_unavailable").to_owned());
                return;
            };
            if self.port_browser.mode != PortBrowserMode::Query {
                return;
            }
            let Some(index) = self.port_browser.selected else {
                return;
            };
            let result = snapshot.query(&self.port_browser_query());
            let Some(row) = result.rows.get(index) else {
                self.port_browser.disconnect_error =
                    Some(t("port_browser.disconnect_target_changed").to_owned());
                return;
            };
            let Some(target) = disconnect_target(row) else {
                self.port_browser.disconnect_error =
                    Some(t("port_browser.disconnect_not_disconnectable").to_owned());
                return;
            };
            let Some(axis) = self
                .platform
                .as_ref()
                .and_then(PlatformClient::host_platform)
            else {
                self.port_browser.disconnect_error =
                    Some(t("port_browser.disconnect_platform_unknown").to_owned());
                return;
            };
            (target, disconnect_platform_for_axis(axis))
        };
        let (target, platform) = prepared;
        match self.shell.request_socket_disconnect(target, platform) {
            Ok(()) => {
                self.port_browser.disconnect_error = None;
            }
            Err(error) => {
                self.port_browser.disconnect_error =
                    Some(disconnect_validation_error_label(&error));
            }
        }
    }

    /// Fold the shared on-demand workflow state from one drained batch.
    pub(super) fn observe_on_demand_batch(&mut self, batch: &PlatformEventBatch) {
        file_occupation::observe_batch(&mut self.file_occupation, batch);
        observe_batch(&mut self.port_browser, batch);
    }

    /// Confirm the armed controlled-disconnect gate through the shared shell
    /// and queue the frozen platform effect.
    pub(super) fn confirm_socket_disconnect_overlay(&mut self) {
        let effect = self.shell.confirm_socket_disconnect();
        self.queue(effect);
    }

    /// Trigger a fresh bounded scan after a successful controlled disconnect
    /// so the shared snapshot reflects the torn-down connection. Only runs
    /// while the port browser bar is open; a closed bar refreshes on its next
    /// explicit scan.
    pub(super) fn rescan_after_socket_control(&mut self) {
        if !self.port_browser.rescan_after_control {
            return;
        }
        self.port_browser.rescan_after_control = false;
        if self.local_bar == LocalBar::PortBrowser && !self.confirmation_active() {
            self.submit_socket_inventory_scan();
        }
    }

    pub(super) fn port_browser_view(&self) -> PortBrowserView {
        let state = &self.port_browser;
        let snapshot = self.shell.projection().socket_inventory.as_ref();
        let pending_disconnect = self
            .shell
            .projection()
            .socket_control_requests
            .pending()
            .is_some()
            && self.shell.confirmation_kind() != Some(ConfirmationKind::SocketDisconnect);
        let status = if pending_disconnect {
            t("port_browser.disconnect_pending").to_owned()
        } else if let Some(error) = &state.disconnect_error {
            error.clone()
        } else if state.loading {
            t("port_browser.scanning").to_owned()
        } else if let Some(kind) = state.submission_error {
            t(match kind {
                SubmissionErrorKind::UnsupportedCapability => "proc_insights.unsupported",
                SubmissionErrorKind::RuntimeStopped => "proc_insights.worker_disconnected",
                SubmissionErrorKind::Busy | SubmissionErrorKind::InvalidRequest => {
                    "proc_insights.provider_unavailable"
                }
            })
            .to_owned()
        } else if let Some(failure) = state.provider_failure {
            diagnostic_evidence_state_label(failure).to_owned()
        } else if state.invalid_port {
            t("port_browser.invalid_port").to_owned()
        } else if state.invalid_state {
            t("port_browser.invalid_state").to_owned()
        } else if snapshot.is_none() {
            t("port_browser.no_scan").to_owned()
        } else {
            String::new()
        };
        let (presentation, query_rows) = match snapshot {
            Some(snapshot) => match state.mode {
                PortBrowserMode::Query => {
                    let result = snapshot.query(&self.port_browser_query());
                    let rows = result.rows.clone();
                    (Some(port_browser_presentation(&result)), rows)
                }
                PortBrowserMode::Listeners => (
                    Some(port_browser_topology_presentation(
                        &snapshot.listener_topology(DEFAULT_PORT_QUERY_LIMIT),
                    )),
                    Vec::new(),
                ),
            },
            None => (None, Vec::new()),
        };
        let selected_row = state.selected.and_then(|index| query_rows.get(index));
        let capability_present = self
            .shell
            .projection()
            .capability_descriptor(&CapabilityId::NETWORK_SOCKET_CONTROL)
            .is_some();
        let platform_known = self
            .platform
            .as_ref()
            .and_then(PlatformClient::host_platform)
            .is_some();
        let can_disconnect =
            selected_row.is_some_and(disconnect_eligible) && capability_present && platform_known;
        PortBrowserView {
            port: state.port.clone(),
            process: state.process.clone(),
            address: state.address.clone(),
            state: state.state.clone(),
            mode: state.mode,
            status,
            summary: presentation.as_ref().map(|view| view.summary.clone()),
            rows: presentation
                .as_ref()
                .map(|view| view.rows.clone())
                .unwrap_or_default(),
            failures: presentation
                .as_ref()
                .map(|view| view.failures.clone())
                .unwrap_or_default(),
            no_match: presentation.as_ref().is_some_and(|view| view.no_match),
            loading: state.loading,
            available: self.platform.is_some(),
            selected: state.selected,
            can_disconnect,
        }
    }

    pub(super) fn port_browser_parity_projection(&self) -> Option<ParityCapabilityProjection> {
        let snapshot: &PortBrowserSnapshot = self.shell.projection().socket_inventory.as_ref()?;
        Some(port_browser_parity_projection(
            snapshot,
            self.shell.projection().socket_inventory_provider.as_ref(),
        ))
    }
}

fn disconnect_eligible(row: &PortConnectionRow) -> bool {
    row.source_state == DiagnosticEvidenceState::Observed
        && row.connection.transport == ConnectionTransport::Tcp
        && row.owner.process_live_key().is_some()
        && row.connection.local.as_socket_addr().is_some()
        && row.connection.remote.as_socket_addr().is_some()
        && tcp_state_is_disconnectable(row.connection.state)
}

fn disconnect_target(row: &PortConnectionRow) -> Option<TcpDisconnectTarget> {
    if !disconnect_eligible(row) {
        return None;
    }
    let process = row.owner.process_live_key()?;
    let local = row.connection.local.as_socket_addr()?;
    let remote = row.connection.remote.as_socket_addr()?;
    Some(TcpDisconnectTarget::new(
        process,
        TcpConnectionTuple::new(local, remote),
    ))
}

fn parse_port_address(text: &str) -> PortAddressQuery {
    text.trim()
        .parse::<std::net::IpAddr>()
        .map(PortAddressQuery::Ip)
        .unwrap_or_else(|_| PortAddressQuery::LocalPath(text.trim().to_owned()))
}

fn parse_connection_state(text: &str) -> Option<ConnectionState> {
    match text.trim().to_ascii_uppercase().as_str() {
        "ESTABLISHED" => Some(ConnectionState::Established),
        "SYN_SENT" => Some(ConnectionState::SynSent),
        "SYN_RECEIVED" => Some(ConnectionState::SynReceived),
        "FIN_WAIT_1" => Some(ConnectionState::FinWait1),
        "FIN_WAIT_2" => Some(ConnectionState::FinWait2),
        "TIME_WAIT" => Some(ConnectionState::TimeWait),
        "CLOSED" => Some(ConnectionState::Closed),
        "CLOSE_WAIT" => Some(ConnectionState::CloseWait),
        "LAST_ACK" => Some(ConnectionState::LastAck),
        "LISTEN" => Some(ConnectionState::Listen),
        "CLOSING" => Some(ConnectionState::Closing),
        "UNCONNECTED" => Some(ConnectionState::Unconnected),
        "UNKNOWN" => Some(ConnectionState::Unknown),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_port_browser_tests.rs"]
mod tests;
