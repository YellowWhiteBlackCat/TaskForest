//! NPU inventory, SMBIOS memory, RAPL package-power, CPU MSR-readout, and CPU
//! thermal-throttle counter snapshot lanes: the twins of the per-engine GPU
//! lane for the system-scoped on-demand reads (NPU/SMBIOS/RAPL/MSR cross the
//! privileged or native inventory seam; the counter lane reads the
//! unprivileged sysfs counters). Split into a sibling module so `system.rs`
//! stays inside the workspace file-line budget.

use std::sync::Arc;

use crossbeam_channel::Receiver;
use taskforest_contract::{CapabilityId, ProviderFailure};
use taskforest_core::{
    CpuThrottleSnapshot, MsrReadoutSnapshot, NpuInventorySnapshot, PortBrowserSnapshot,
    RaplPowerSnapshot, SmbiosMemorySnapshot, SocketInventoryScanBounds, TcpDisconnectCommand,
};
use taskmanager_application::{
    CpuThrottleEvent, MsrReadoutEvent, NpuInventoryEvent, PlatformEvent, RaplPowerEvent,
    SmbiosMemoryEvent, SocketControlEvent, SocketControlOutcome, SocketControlRequest,
    SocketInventoryEvent, SocketInventoryRequest,
};

use super::{
    CpuThrottleRequest, MsrReadoutRequest, NpuInventoryRequest, RaplPowerRequest,
    SmbiosMemoryRequest,
};
use crate::delivery::{recv_or_shutdown_with_idle, spawn_or_register_lane};
use crate::health::CapabilityHealth;
use crate::{Queued, RuntimeEventPublisher, WorkerRuntime, WorkerSpawnError};

type SmbiosMemoryExecutor =
    dyn FnMut() -> Result<SmbiosMemorySnapshot, ProviderFailure> + Send + 'static;
type RaplPowerExecutor = dyn FnMut() -> Result<RaplPowerSnapshot, ProviderFailure> + Send + 'static;
type MsrReadoutExecutor =
    dyn FnMut() -> Result<MsrReadoutSnapshot, ProviderFailure> + Send + 'static;
type CpuThrottleExecutor =
    dyn FnMut() -> Result<CpuThrottleSnapshot, ProviderFailure> + Send + 'static;
type NpuInventoryExecutor =
    dyn FnMut(u64) -> Result<NpuInventorySnapshot, ProviderFailure> + Send + 'static;
pub(super) type SocketInventoryExecutor = dyn FnMut(&SocketInventoryScanBounds, u64) -> Result<PortBrowserSnapshot, ProviderFailure>
    + Send
    + 'static;
pub(super) type SocketControlExecutor =
    dyn FnMut(&TcpDisconnectCommand) -> Result<(), ProviderFailure> + Send + 'static;

/// Spawn the controlled TCP disconnect lane: one already-validated command
/// runs on its own control lane and answers with one correlated typed
/// outcome. The provider result drives capability health while the outcome
/// event still carries the exact typed failure to the UI.
pub(super) fn spawn_socket_control_lane(
    workers: &WorkerRuntime,
    receiver: Receiver<Queued<SocketControlRequest>>,
    publisher: Arc<RuntimeEventPublisher>,
    mut execute: Box<SocketControlExecutor>,
) -> Result<(), WorkerSpawnError> {
    crate::spawn_lazy_typed_outcome_lane(
        workers,
        receiver,
        publisher,
        move |_, request: SocketControlRequest| {
            let result = execute(&request.command);
            (
                PlatformEvent::SocketControl(SocketControlEvent::Completed(SocketControlOutcome {
                    request_id: request.request_id,
                    target: request.command.target,
                    result: result.map_err(ProviderFailure::kind),
                })),
                result,
            )
        },
    )
}

/// Spawn the bounded socket-inventory lane. One request produces one typed
/// snapshot on its own observation lane; snapshot health follows the shared
/// port-browser availability projection.
pub(super) fn spawn_socket_inventory_lane(
    workers: &WorkerRuntime,
    receiver: Receiver<Queued<SocketInventoryRequest>>,
    publisher: Arc<RuntimeEventPublisher>,
    mut execute: Box<SocketInventoryExecutor>,
    clock_ms: fn() -> u64,
) -> Result<(), WorkerSpawnError> {
    crate::spawn_lazy_observation_lane(
        workers,
        receiver,
        publisher,
        move |request: SocketInventoryRequest| {
            let SocketInventoryRequest::Scan { bounds } = request;
            execute(&bounds, clock_ms())
        },
        |snapshot| PlatformEvent::SocketInventory(SocketInventoryEvent::Snapshot(snapshot)),
    )
}

/// Spawn the SMBIOS memory-inventory lane: one bounded executor call per
/// queued request, answered with exactly one correlated publication — real
/// slot/module rows on success, a typed failure snapshot otherwise (never a
/// fabricated inventory). Health is recorded per answer so the catalog
/// reflects the latest helper outcome, mirroring the engine-rows lane.
pub(super) fn spawn_smbios_memory_lane(
    workers: &WorkerRuntime,
    receiver: Receiver<Queued<SmbiosMemoryRequest>>,
    publisher: Arc<RuntimeEventPublisher>,
    execute: Box<SmbiosMemoryExecutor>,
) -> Result<(), WorkerSpawnError> {
    let lane = CapabilityId::TELEMETRY_MEMORY_SMBIOS.to_string();
    spawn_or_register_lane(
        workers,
        Some(CapabilityId::TELEMETRY_MEMORY_SMBIOS),
        receiver,
        publisher,
        execute,
        move |receiver, execute, publisher, shutdown, idle_timeout| {
            let _lane_exit = crate::delivery::LaneExitGuard::new(publisher.lane_exit_counter());
            let panic_notes = publisher.panic_ledger();
            while let Some(queued) = recv_or_shutdown_with_idle(&receiver, &shutdown, idle_timeout)
            {
                let (snapshot, health) = match crate::delivery::execute_isolated(
                    &panic_notes,
                    crate::delivery::ProviderPanicContext {
                        lane: lane.clone(),
                        capability: queued.capability.clone(),
                        request_id: queued.request_id,
                    },
                    || {
                        let mut execute = execute
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        execute()
                    },
                ) {
                    Ok(snapshot) => (snapshot, CapabilityHealth::Available),
                    Err(failure) => (
                        SmbiosMemorySnapshot::failed(
                            failure.kind(),
                            format!("provider failure: {failure:?}"),
                        ),
                        CapabilityHealth::Unavailable(failure),
                    ),
                };
                let event = PlatformEvent::SmbiosMemory(SmbiosMemoryEvent::Update(snapshot));
                if crate::delivery::shutdown_requested(&shutdown)
                    || publisher
                        .publish_health(
                            queued.request_id,
                            queued.capability,
                            queued.provider,
                            event,
                            health,
                        )
                        .is_stop()
                {
                    break;
                }
            }
        },
    )
}

/// Spawn the CPU package-power lane: one bounded executor call per queued
/// request, answered with exactly one correlated publication — real
/// per-package watt figures on success, a typed failure snapshot otherwise
/// (never a fabricated zero-watt reading). Health is recorded per answer so
/// the catalog reflects the latest helper outcome, mirroring the engine-rows
/// lane.
pub(super) fn spawn_rapl_power_lane(
    workers: &WorkerRuntime,
    receiver: Receiver<Queued<RaplPowerRequest>>,
    publisher: Arc<RuntimeEventPublisher>,
    execute: Box<RaplPowerExecutor>,
) -> Result<(), WorkerSpawnError> {
    let lane = CapabilityId::TELEMETRY_CPU_PACKAGE_POWER.to_string();
    spawn_or_register_lane(
        workers,
        Some(CapabilityId::TELEMETRY_CPU_PACKAGE_POWER),
        receiver,
        publisher,
        execute,
        move |receiver, execute, publisher, shutdown, idle_timeout| {
            let _lane_exit = crate::delivery::LaneExitGuard::new(publisher.lane_exit_counter());
            let panic_notes = publisher.panic_ledger();
            while let Some(queued) = recv_or_shutdown_with_idle(&receiver, &shutdown, idle_timeout)
            {
                let (snapshot, health) = match crate::delivery::execute_isolated(
                    &panic_notes,
                    crate::delivery::ProviderPanicContext {
                        lane: lane.clone(),
                        capability: queued.capability.clone(),
                        request_id: queued.request_id,
                    },
                    || {
                        let mut execute = execute
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        execute()
                    },
                ) {
                    Ok(snapshot) => (snapshot, CapabilityHealth::Available),
                    Err(failure) => (
                        RaplPowerSnapshot::failed(
                            failure.kind(),
                            format!("provider failure: {failure:?}"),
                        ),
                        CapabilityHealth::Unavailable(failure),
                    ),
                };
                let event = PlatformEvent::RaplPower(RaplPowerEvent::Update(snapshot));
                if crate::delivery::shutdown_requested(&shutdown)
                    || publisher
                        .publish_health(
                            queued.request_id,
                            queued.capability,
                            queued.provider,
                            event,
                            health,
                        )
                        .is_stop()
                {
                    break;
                }
            }
        },
    )
}

/// Spawn the CPU MSR-readout lane: one bounded executor call per queued
/// request, answered with exactly one correlated publication — real per-node
/// register rows on success, a typed failure snapshot otherwise (never a
/// fabricated zero for a register the CPU does not implement). Health is
/// recorded per answer so the catalog reflects the latest helper outcome,
/// mirroring the engine-rows lane.
pub(super) fn spawn_msr_readout_lane(
    workers: &WorkerRuntime,
    receiver: Receiver<Queued<MsrReadoutRequest>>,
    publisher: Arc<RuntimeEventPublisher>,
    execute: Box<MsrReadoutExecutor>,
) -> Result<(), WorkerSpawnError> {
    let lane = CapabilityId::TELEMETRY_CPU_MSR.to_string();
    spawn_or_register_lane(
        workers,
        Some(CapabilityId::TELEMETRY_CPU_MSR),
        receiver,
        publisher,
        execute,
        move |receiver, execute, publisher, shutdown, idle_timeout| {
            let _lane_exit = crate::delivery::LaneExitGuard::new(publisher.lane_exit_counter());
            let panic_notes = publisher.panic_ledger();
            while let Some(queued) = recv_or_shutdown_with_idle(&receiver, &shutdown, idle_timeout)
            {
                let (snapshot, health) = match crate::delivery::execute_isolated(
                    &panic_notes,
                    crate::delivery::ProviderPanicContext {
                        lane: lane.clone(),
                        capability: queued.capability.clone(),
                        request_id: queued.request_id,
                    },
                    || {
                        let mut execute = execute
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        execute()
                    },
                ) {
                    Ok(snapshot) => (snapshot, CapabilityHealth::Available),
                    Err(failure) => (
                        MsrReadoutSnapshot::failed(
                            failure.kind(),
                            format!("provider failure: {failure:?}"),
                        ),
                        CapabilityHealth::Unavailable(failure),
                    ),
                };
                let event = PlatformEvent::MsrReadout(MsrReadoutEvent::Update(snapshot));
                if crate::delivery::shutdown_requested(&shutdown)
                    || publisher
                        .publish_health(
                            queued.request_id,
                            queued.capability,
                            queued.provider,
                            event,
                            health,
                        )
                        .is_stop()
                {
                    break;
                }
            }
        },
    )
}

/// Spawn the CPU thermal-throttle counter lane: one bounded executor call per
/// queued request, answered with exactly one correlated publication — real
/// per-package counters on success (a counter this host does not expose stays
/// absent on its row), a typed failure snapshot otherwise (never a fabricated
/// zero). Health is recorded per answer so the catalog reflects the latest
/// read, mirroring the engine-rows lane.
pub(super) fn spawn_cpu_throttle_lane(
    workers: &WorkerRuntime,
    receiver: Receiver<Queued<CpuThrottleRequest>>,
    publisher: Arc<RuntimeEventPublisher>,
    execute: Box<CpuThrottleExecutor>,
) -> Result<(), WorkerSpawnError> {
    let lane = CapabilityId::TELEMETRY_CPU_THROTTLE.to_string();
    spawn_or_register_lane(
        workers,
        Some(CapabilityId::TELEMETRY_CPU_THROTTLE),
        receiver,
        publisher,
        execute,
        move |receiver, execute, publisher, shutdown, idle_timeout| {
            let _lane_exit = crate::delivery::LaneExitGuard::new(publisher.lane_exit_counter());
            let panic_notes = publisher.panic_ledger();
            while let Some(queued) = recv_or_shutdown_with_idle(&receiver, &shutdown, idle_timeout)
            {
                let (snapshot, health) = match crate::delivery::execute_isolated(
                    &panic_notes,
                    crate::delivery::ProviderPanicContext {
                        lane: lane.clone(),
                        capability: queued.capability.clone(),
                        request_id: queued.request_id,
                    },
                    || {
                        let mut execute = execute
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        execute()
                    },
                ) {
                    Ok(snapshot) => (snapshot, CapabilityHealth::Available),
                    Err(failure) => (
                        CpuThrottleSnapshot::failed(
                            failure.kind(),
                            format!("provider failure: {failure:?}"),
                        ),
                        CapabilityHealth::Unavailable(failure),
                    ),
                };
                let event = PlatformEvent::CpuThrottle(CpuThrottleEvent::Update(snapshot));
                if crate::delivery::shutdown_requested(&shutdown)
                    || publisher
                        .publish_health(
                            queued.request_id,
                            queued.capability,
                            queued.provider,
                            event,
                            health,
                        )
                        .is_stop()
                {
                    break;
                }
            }
        },
    )
}
/// Spawn the NPU accelerator inventory lane: one bounded executor call per
/// queued request, answered with exactly one correlated publication -- a
/// sorted device list on success (an empty list is the honest no-NPU host), a
/// typed failure snapshot otherwise. Health is recorded per answer so the
/// catalog reflects the latest enumeration outcome.
pub(super) fn spawn_npu_inventory_lane(
    workers: &WorkerRuntime,
    receiver: Receiver<Queued<NpuInventoryRequest>>,
    publisher: Arc<RuntimeEventPublisher>,
    execute: Box<NpuInventoryExecutor>,
    clock_ms: fn() -> u64,
) -> Result<(), WorkerSpawnError> {
    let lane = CapabilityId::ACCELERATOR_NPU.to_string();
    spawn_or_register_lane(
        workers,
        Some(CapabilityId::ACCELERATOR_NPU),
        receiver,
        publisher,
        execute,
        move |receiver, execute, publisher, shutdown, idle_timeout| {
            let _lane_exit = crate::delivery::LaneExitGuard::new(publisher.lane_exit_counter());
            let panic_notes = publisher.panic_ledger();
            while let Some(queued) = recv_or_shutdown_with_idle(&receiver, &shutdown, idle_timeout)
            {
                let observed_at_ms = clock_ms();
                let (snapshot, health) = match crate::delivery::execute_isolated(
                    &panic_notes,
                    crate::delivery::ProviderPanicContext {
                        lane: lane.clone(),
                        capability: queued.capability.clone(),
                        request_id: queued.request_id,
                    },
                    || {
                        let mut execute = execute
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        execute(observed_at_ms)
                    },
                ) {
                    Ok(snapshot) => (snapshot, CapabilityHealth::Available),
                    Err(failure) => (
                        NpuInventorySnapshot::failed(
                            failure.kind(),
                            format!("provider failure: {failure:?}"),
                            observed_at_ms,
                        ),
                        CapabilityHealth::Unavailable(failure),
                    ),
                };
                let event = PlatformEvent::NpuInventory(NpuInventoryEvent::Update(snapshot));
                if crate::delivery::shutdown_requested(&shutdown)
                    || publisher
                        .publish_health(
                            queued.request_id,
                            queued.capability,
                            queued.provider,
                            event,
                            health,
                        )
                        .is_stop()
                {
                    break;
                }
            }
        },
    )
}

impl super::SystemAuxiliaryExecutors {
    /// Attach the optional bounded socket-inventory executor (mirrors the
    /// optional binding; absence means the capability is honestly unavailable).
    #[must_use]
    pub fn with_socket_inventory<S>(mut self, socket_inventory: S) -> Self
    where
        S: FnMut(&SocketInventoryScanBounds, u64) -> Result<PortBrowserSnapshot, ProviderFailure>
            + Send
            + 'static,
    {
        self.socket_inventory = Some(Box::new(socket_inventory));
        self
    }

    /// Attach the optional controlled TCP disconnect executor (mirrors the
    /// optional binding; absence means the capability is honestly unavailable).
    #[must_use]
    pub fn with_socket_control<S>(mut self, socket_control: S) -> Self
    where
        S: FnMut(&TcpDisconnectCommand) -> Result<(), ProviderFailure> + Send + 'static,
    {
        self.socket_control = Some(Box::new(socket_control));
        self
    }
}
