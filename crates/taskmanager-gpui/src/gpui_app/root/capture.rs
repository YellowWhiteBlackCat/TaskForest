//! Capture-only state preparation and structured evidence markers.
//!
//! The production UI remains driven by live collectors. When
//! `TM_CAPTURE_EVIDENCE=1` is present, this module emits deterministic markers
//! after live telemetry and UI-list updates reach `RootView`. Strict scenario
//! tokens can also prepare otherwise hard-to-reproduce presentation states;
//! capture preparation never invokes a destructive action.

use crate::gpui_app::dashboard::{DashboardPanel, DashboardState, EventCenterState};
use taskmanager_application::ProcessDetailsSection;
use taskmanager_application::ProcessInsightFacet;
use taskmanager_application::system_timeline::{SystemHistoryWindow, SystemPageSection};

use taskforest_core::core::NpuInventorySnapshot;
use taskforest_core::core::PowerSupplySnapshot;
use taskforest_core::core::SensorCenterSnapshot;
use taskforest_core::core::ServiceId;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::process::group_aggregate::aggregate_apps_typed;
use taskforest_core::core::process::{
    ProcessBatchAction, ProcessBatchIntent, ProcessCategory, ProcessItem, ProcessLiveKey,
    process_category,
};
use taskforest_core::core::services::{ServiceItem, ServiceStatus};
use taskforest_core::core::startup::BootTimeline;
use taskforest_core::core::startup::StartupBootEvidenceSnapshot;
use taskforest_core::core::startup::StartupEntry;
use taskmanager_application::AlertEventSeed;
use taskmanager_shell::DirectTrackState;
use taskmanager_shell::fixture::seed_capture_msr_readout;
use taskmanager_telemetry_store::live_graph::{LiveGraphHistory, MAX_HISTORY_CAPACITY};
use taskmanager_telemetry_store::{
    CorrelatedSystemTelemetryHistory, CorrelatedSystemTelemetryIngestor, HistoryRetention,
    TelemetryStore,
};
use taskmanager_theme::Theme;

use super::TopPage;

use taskmanager_shell::fixture::dashboard_history::seed_system_dashboard_history;
mod dynamic_history;
mod presentation;
pub(super) mod service_logs;
pub(super) use presentation::schedule_controlled_presentation;
mod fixtures;
mod gpu_history;
mod marker;
mod process_fixtures;
mod properties;
mod scenarios;
mod session_control;
mod state;
mod system_health;

use fixtures::{
    dynamic_power_fixture, dynamic_sensor_fixture, npu_inventory_fixture, prepare_active_alert,
    prepare_gpu_engine_inventory, prepare_hotplug, prepare_intel_gpu, prepare_missing_tool_disk,
    prepare_partition_disk, prepare_permission_disk, prepare_wear_critical_disk,
};
/// Emit the resolved presentation facts of the captured frame (ADR-064).
pub(crate) use marker::emit_resolution_marker;
use marker::{emit_marker, emit_theme_marker};
use process_fixtures::{
    prepare_apps_group_expanded, prepare_apps_identity_matrix, prepare_apps_search_highlight,
    prepare_apps_zero_gray, prepare_container_groups, prepare_diagnostic_process,
    prepare_process_batch, prepare_process_properties, prepare_process_tree,
    prepare_startup_boot_markers, prepare_startup_failure_evidence, prepare_startup_impact,
};
pub use scenarios::CaptureScenario;
pub(crate) use session_control::session_control_fixture;
pub(super) use state::{
    CaptureDataReadiness, CaptureEvidence, CaptureMode, CaptureProcessAction,
    CaptureScenarioProgress, HistoryReplayOpenState, SystemHealthCaptureOutcome,
    SystemInventoryCaptureState,
};
pub(super) use state::{WindowCaptureChain, WindowCaptureSchedule};

impl CaptureEvidence {
    /// The capture scenario this frame belongs to, when the run is a capture.
    pub(crate) fn scenario(&self) -> Option<CaptureScenario> {
        self.scenario
    }

    pub(crate) fn properties_insight_facet(&self) -> ProcessInsightFacet {
        match self.scenario {
            Some(CaptureScenario::ProcessGpuDetails) => ProcessInsightFacet::Gpu,
            Some(CaptureScenario::ProcessResourceLimits) => ProcessInsightFacet::Resources,
            Some(CaptureScenario::ProcessIsolation) => ProcessInsightFacet::Isolation,
            _ => ProcessInsightFacet::Network,
        }
    }
    pub(crate) fn dashboard_history_fixture_requested(&self) -> bool {
        self.is_enabled()
            && self.telemetry_ready()
            && self.ui_data_ready()
            && !self.scenario_ready()
            && matches!(
                self.scenario,
                Some(CaptureScenario::SystemDashboard | CaptureScenario::HistorySixtyMinutes)
            )
    }

    pub(crate) fn memory_inventory_capture(&self) -> bool {
        self.scenario == Some(CaptureScenario::SystemHardware)
    }
    pub(crate) const fn is_enabled(&self) -> bool {
        self.mode.enabled()
    }

    pub(crate) const fn telemetry_ready(&self) -> bool {
        self.data_readiness.telemetry_ready()
    }

    pub(crate) const fn ui_data_ready(&self) -> bool {
        self.data_readiness.ui_data_ready()
    }

    pub(crate) const fn scenario_ready(&self) -> bool {
        self.scenario_progress.ready()
    }

    fn mark_scenario_ready(&mut self) {
        if !self.scenario_ready() {
            self.scenario_progress = CaptureScenarioProgress::Ready;
            emit_marker("scenario_ready", self.scenario);
        }
    }

    fn mark_telemetry_ready(&mut self) {
        if !self.telemetry_ready() {
            self.data_readiness = CaptureDataReadiness::TelemetryReady;
            emit_marker("telemetry_ready", self.scenario);
        }
    }

    fn mark_ui_data_ready(&mut self) {
        if !self.ui_data_ready() {
            self.data_readiness = CaptureDataReadiness::UiDataReady;
            emit_marker("ui_data_ready", self.scenario);
        }
    }

    pub fn mark_theme(&self, theme: &Theme) {
        if self.is_enabled() {
            emit_theme_marker(self.scenario, theme);
        }
    }

    /// Seed the deterministic synthetic real-time thermal-status readout into
    /// the direct track exactly once, so the capture receipt shows the row even
    /// though the privileged `telemetry.cpu.msr` lane cannot run on the
    /// disposable capture host.
    ///
    /// This is FIXTURE DATA, not a live privileged read: it is reachable only
    /// while capture evidence is enabled, so the production live path never
    /// seeds it. It drives the real request-session lifecycle, so the painted
    /// row exercises the same admission path a live read uses.
    pub(crate) fn seed_msr_readout(&mut self, shell: &mut DirectTrackState) -> bool {
        if !self.is_enabled() || self.msr_readout_seeded {
            return false;
        }
        self.msr_readout_seeded = true;
        seed_capture_msr_readout(shell);
        true
    }

    pub fn on_snapshot(&mut self, snapshot: &mut SystemSnapshot) {
        if !self.is_enabled() {
            return;
        }

        self.snapshot_count = self.snapshot_count.saturating_add(1);
        match self.scenario {
            Some(CaptureScenario::SmartMissingTool) => prepare_missing_tool_disk(snapshot),
            Some(CaptureScenario::SmartPermission) => prepare_permission_disk(snapshot),
            Some(CaptureScenario::SmartWearCritical) => prepare_wear_critical_disk(snapshot),
            Some(CaptureScenario::DeviceHotplug) => prepare_hotplug(snapshot, self.snapshot_count),
            Some(CaptureScenario::GpuEngineInventory) => prepare_gpu_engine_inventory(snapshot),
            Some(CaptureScenario::PartitionDiskUsage) => prepare_partition_disk(snapshot),
            Some(CaptureScenario::IntelGpuTelemetry) => prepare_intel_gpu(snapshot),
            Some(CaptureScenario::ActiveAlert) => prepare_active_alert(snapshot),
            _ => {}
        }

        self.mark_telemetry_ready();
        let snapshot_scenario_ready = matches!(
            self.scenario,
            Some(
                CaptureScenario::SmartMissingTool
                    | CaptureScenario::SmartPermission
                    | CaptureScenario::SmartWearCritical
                    | CaptureScenario::PartitionDiskUsage
                    | CaptureScenario::IntelGpuTelemetry
            )
        ) || (self.scenario == Some(CaptureScenario::DeviceHotplug)
            && self.snapshot_count >= 2)
            || (self.scenario == Some(CaptureScenario::PartitionLiveUsage)
                && snapshot.disks.iter().any(|disk| disk.partitions.len() >= 2));
        if snapshot_scenario_ready {
            self.mark_scenario_ready();
        }
    }

    /// Keep the stable selected-device key while the hot-plug fixture is in
    /// its disconnected settle window. The normal refresh path re-seeds an
    /// index selection from the current snapshot; doing that after the disk
    /// list is intentionally cleared would erase the key that the reconnect
    /// card needs to render and that the recovery frame needs to resolve.
    pub fn preserve_hotplug_selection(&self) -> bool {
        self.scenario == Some(CaptureScenario::DeviceHotplug) && self.scenario_ready()
    }

    /// Whether the Apps search-highlight fixture has reached the point where
    /// the RootView should select the Apps page and install its query.
    pub fn apps_search_highlight_requested(&self) -> bool {
        self.scenario == Some(CaptureScenario::AppsSearchHighlight) && self.scenario_ready()
    }

    /// Whether the Services search-highlight fixture has reached the point
    /// where the RootView should select the Services page and install its
    /// query.
    pub fn services_search_highlight_requested(&self) -> bool {
        self.scenario == Some(CaptureScenario::ServicesSearchHighlight) && self.scenario_ready()
    }

    /// Record that a real background process-list update reached RootView and,
    /// for the force-kill scenario, return a typed intent for the first live
    /// process. Returning an intent only prepares the dialog; execution remains
    /// exclusively behind the dialog's confirm button. `processes_observed_at_ms`
    /// is the accepted-snapshot timestamp behind `processes`.
    pub fn on_processes_update(
        &mut self,
        processes_updated: bool,
        processes_observed_at_ms: u64,
        processes: &mut Vec<ProcessItem>,
    ) -> Option<CaptureProcessAction> {
        if !self.is_enabled() || !processes_updated {
            return None;
        }
        self.mark_ui_data_ready();
        if self.scenario == Some(CaptureScenario::AppsSearchHighlight) {
            prepare_apps_search_highlight(processes);
            self.mark_scenario_ready();
            return None;
        }
        if self
            .scenario
            .is_some_and(CaptureScenario::is_process_properties)
        {
            let identity = prepare_process_properties(processes)?;
            self.scenario_process_identity = Some(identity);
            if !self.telemetry_ready() {
                return None;
            }
            return match self.scenario {
                Some(CaptureScenario::ProcessPropertiesPerformance) => Some(
                    CaptureProcessAction::Properties(identity, ProcessDetailsSection::Performance),
                ),
                Some(CaptureScenario::ProcessMemoryPssSwap) => Some(
                    CaptureProcessAction::Properties(identity, ProcessDetailsSection::Overview),
                ),
                _ => Some(CaptureProcessAction::Insights(identity)),
            };
        }
        if self.scenario == Some(CaptureScenario::AppsZeroGray) && self.scenario_ready() {
            prepare_apps_zero_gray(processes);
            return None;
        }
        if self.scenario == Some(CaptureScenario::AppsGroupExpanded) && self.scenario_ready() {
            prepare_apps_group_expanded(processes);
            return None;
        }
        if self.scenario == Some(CaptureScenario::AppsContainerGroup) && self.scenario_ready() {
            prepare_container_groups(processes);
            return None;
        }
        if self.scenario == Some(CaptureScenario::AppsIdentityMatrix) && self.scenario_ready() {
            prepare_apps_identity_matrix(processes);
            return None;
        }
        if self.scenario_ready() {
            return None;
        }

        if self.scenario == Some(CaptureScenario::ProcessSelection) {
            let application_processes: Vec<&ProcessItem> = processes
                .iter()
                .filter(|process| process_category(process) == ProcessCategory::Application)
                .collect();
            let process = application_processes
                .iter()
                .copied()
                .find(|process| process.pid > 1 && process.name == "taskmanager")
                .or_else(|| {
                    application_processes
                        .iter()
                        .copied()
                        .filter(|process| {
                            process.pid > 1
                                && !process.name.starts_with("worker/")
                                && !process.name.starts_with("kworker")
                                && !process.name.starts_with('[')
                        })
                        .max_by(|left, right| {
                            left.current_cpu_percentage()
                                .partial_cmp(&right.current_cpu_percentage())
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                })
                .or_else(|| {
                    application_processes
                        .iter()
                        .copied()
                        .find(|process| process.pid > 1)
                })?;
            let selected_identity = ProcessLiveKey::from_process(process)?;
            let root_identity =
                aggregate_apps_typed(&application_processes, processes_observed_at_ms)
                    .into_iter()
                    .find(|group| group.member_identities().contains(&selected_identity))?
                    .main_identity()?;
            self.scenario_process_identity = Some(root_identity);
            self.mark_scenario_ready();
            return Some(CaptureProcessAction::ApplicationSelection(root_identity));
        }

        if self.scenario == Some(CaptureScenario::AppsZeroGray) {
            prepare_apps_zero_gray(processes);
            self.mark_scenario_ready();
            return None;
        }

        if self.scenario == Some(CaptureScenario::AppsGroupExpanded) {
            prepare_apps_group_expanded(processes);
            return None;
        }

        if self.scenario == Some(CaptureScenario::AppsContainerGroup) {
            prepare_container_groups(processes);
            return None;
        }

        if self.scenario == Some(CaptureScenario::AppsIdentityMatrix) {
            prepare_apps_identity_matrix(processes);
            return None;
        }

        if self.scenario == Some(CaptureScenario::ProcessTreeConfirm) {
            prepare_process_tree(processes);
            self.mark_scenario_ready();
            let identity = processes
                .iter()
                .find(|process| process.pid == 90_000)
                .and_then(ProcessLiveKey::from_process)?;
            let intent = ProcessBatchIntent::freeze_tree(
                processes,
                identity,
                ProcessBatchAction::EndProcessTree,
            );
            return (!intent.targets.is_empty()).then_some(CaptureProcessAction::Batch(intent));
        }

        if self.scenario == Some(CaptureScenario::ProcessBatchConfirm) {
            prepare_process_batch(processes);
            let intent = ProcessBatchIntent::freeze(
                processes,
                [91_001, 91_002, 91_003].into_iter().filter_map(|pid| {
                    processes
                        .iter()
                        .find(|process| process.pid == pid)
                        .and_then(ProcessLiveKey::from_process)
                }),
                ProcessBatchAction::Suspend,
            );
            return Some(CaptureProcessAction::Batch(intent));
        }

        if self.scenario == Some(CaptureScenario::DiagnosticPreview) {
            prepare_diagnostic_process(processes);
            return None;
        }

        let process = processes
            .iter()
            .find(|process| process.pid > 1 && process.name == "taskmanager")
            .or_else(|| {
                processes.iter().find(|process| {
                    process.pid > 1
                        && !process.name.starts_with("worker/")
                        && !process.name.starts_with("kworker")
                        && !process.name.starts_with('[')
                })
            })
            .or_else(|| processes.iter().find(|process| process.pid > 1))?;
        if self.scenario != Some(CaptureScenario::ProcessForceKill) {
            return None;
        }
        self.mark_scenario_ready();
        ProcessLiveKey::from_process(process).and_then(|identity| {
            let intent =
                ProcessBatchIntent::freeze(processes, [identity], ProcessBatchAction::Kill);
            (!intent.targets.is_empty()).then_some(CaptureProcessAction::Batch(intent))
        })
    }

    pub fn on_services_update(
        &mut self,
        services_updated: bool,
        services: &mut Vec<ServiceItem>,
    ) -> Option<ServiceId> {
        if !self.is_enabled() || !services_updated {
            return None;
        }
        if self.scenario == Some(CaptureScenario::ServicesSearchHighlight) {
            let fixture_id = ServiceId::new("fixture.service:p-4000".to_owned());
            services.retain(|service| service.id != fixture_id);
            services.push(ServiceItem::from_inventory(
                fixture_id,
                "p-4000",
                ServiceStatus::Active,
                "cap P-core (CPU 0-3) max frequency to 4000 MHz",
                "loaded",
                "active",
                "running",
            ));
            self.mark_scenario_ready();
            return None;
        }
        if self.scenario != Some(CaptureScenario::ServiceDetailsLogs) {
            return None;
        }
        let id = ServiceId::new("fixture.service:taskmanager-capture.service");
        services.retain(|service| service.id != id);
        services.push(ServiceItem::from_inventory(
            id.clone(),
            "taskmanager-capture.service",
            ServiceStatus::Active,
            "TaskForest capture service",
            "loaded",
            "active",
            "running",
        ));
        Some(id)
    }

    pub fn on_startup_update(
        &mut self,
        startup_updated: bool,
        entries: &mut Vec<StartupEntry>,
        evidence: &mut Option<StartupBootEvidenceSnapshot>,
    ) -> bool {
        if !self.is_enabled()
            || !startup_updated
            || !matches!(
                self.scenario,
                Some(
                    CaptureScenario::StartupImpact
                        | CaptureScenario::StartupFailureEvidence
                        | CaptureScenario::StartupBootMarkers,
                )
            )
            || self.scenario_ready()
        {
            return false;
        }
        match self.scenario {
            Some(CaptureScenario::StartupBootMarkers) => {
                prepare_startup_boot_markers(entries, evidence, &mut self.startup_boot_baseline);
            }
            Some(CaptureScenario::StartupFailureEvidence) => {
                prepare_startup_failure_evidence(
                    entries,
                    evidence,
                    &mut self.startup_boot_baseline,
                );
            }
            _ => prepare_startup_impact(entries),
        }
        true
    }

    /// Keep a startup evidence fixture authoritative until the screenshot is
    /// taken. The live worker may publish a later systemd result after the
    /// inventory update that first triggered the scenario; without this
    /// re-application the readiness marker could describe a frame that the
    /// next platform event silently replaced.
    pub fn restore_startup_fixture(
        &mut self,
        entries: &mut Vec<StartupEntry>,
        evidence: &mut Option<StartupBootEvidenceSnapshot>,
    ) {
        match self.scenario {
            Some(CaptureScenario::StartupFailureEvidence) => {
                prepare_startup_failure_evidence(
                    entries,
                    evidence,
                    &mut self.startup_boot_baseline,
                );
            }
            Some(CaptureScenario::StartupBootMarkers) => {
                prepare_startup_boot_markers(entries, evidence, &mut self.startup_boot_baseline);
            }
            _ => {}
        }
    }

    pub fn startup_boot_baseline(&self) -> Option<&BootTimeline> {
        self.startup_boot_baseline.as_ref()
    }

    /// Take the capture-only alert history handoff after the dashboard state
    /// has requested the Event Center. No renderer-local history is retained.
    pub fn take_event_history_fixture(&mut self) -> Option<Vec<AlertEventSeed>> {
        self.event_history_fixture.take()
    }

    pub fn system_hardware_npu_fixture(&self) -> Option<NpuInventorySnapshot> {
        self.system_inventory_fixture_requested()
            .then(npu_inventory_fixture)
    }

    pub fn mark_system_inventory_fixture_ready(&mut self, installed: bool) {
        if matches!(
            self.scenario,
            Some(CaptureScenario::SystemNpu | CaptureScenario::SystemHardware)
        ) && installed
            && self.system_inventory_state == SystemInventoryCaptureState::AwaitingFixture
        {
            self.system_inventory_state = SystemInventoryCaptureState::AwaitingLayout;
        }
    }

    pub fn system_inventory_layout_requested(&self) -> bool {
        matches!(
            self.scenario,
            Some(CaptureScenario::SystemNpu | CaptureScenario::SystemHardware)
        ) && self.telemetry_ready()
            && self.ui_data_ready()
            && !self.scenario_ready()
            && self.system_inventory_state == SystemInventoryCaptureState::AwaitingLayout
    }

    /// Atomically claim one post-layout scroll attempt. Repeated renders before
    /// the next frame cannot queue duplicate callbacks.
    pub fn schedule_system_inventory_scroll(&mut self) -> bool {
        if !self.system_inventory_layout_requested() {
            return false;
        }
        self.system_inventory_state = SystemInventoryCaptureState::ScrollScheduled;
        true
    }

    pub fn mark_system_inventory_scroll_applied(&mut self, inventory_visible: bool) {
        if !matches!(
            self.scenario,
            Some(CaptureScenario::SystemNpu | CaptureScenario::SystemHardware)
        ) || self.system_inventory_state != SystemInventoryCaptureState::ScrollScheduled
        {
            return;
        }
        if inventory_visible {
            self.system_inventory_state = SystemInventoryCaptureState::Ready;
            self.mark_scenario_ready();
        } else {
            self.system_inventory_state = SystemInventoryCaptureState::AwaitingLayout;
        }
    }

    pub fn seed_gpu_engine_inventory_history(
        &mut self,
        history: &CorrelatedSystemTelemetryHistory,
        ingestor: &CorrelatedSystemTelemetryIngestor,
        anchor_timestamp_ms: u64,
    ) -> bool {
        if self.scenario != Some(CaptureScenario::GpuEngineInventory)
            || !self.telemetry_ready()
            || !self.ui_data_ready()
            || self.scenario_ready()
        {
            return false;
        }
        let ready = gpu_history::seed(history, ingestor, anchor_timestamp_ms);
        if ready {
            self.mark_scenario_ready();
        }
        ready
    }

    /// Prepare one of the dashboard-owned controlled states. The special marker
    /// is deliberately delayed until both live telemetry and a real UI-list
    /// update reached RootView; callers invoke this after each kind of update.
    pub fn on_dashboard_state(
        &mut self,
        dashboard: &mut DashboardState,
        history: &CorrelatedSystemTelemetryHistory,
        ingestor: &CorrelatedSystemTelemetryIngestor,
        anchor_timestamp_ms: u64,
    ) -> Option<DashboardPanel> {
        if !self.is_enabled()
            || !self.telemetry_ready()
            || !self.ui_data_ready()
            || self.scenario_ready()
        {
            return None;
        }
        let (handled, panel) = match self.scenario {
            Some(CaptureScenario::SystemDashboard) => {
                dashboard.section = SystemPageSection::Dashboard;
                dashboard.history_window = SystemHistoryWindow::FifteenMinutes;
                (
                    seed_system_dashboard_history(history, ingestor, anchor_timestamp_ms),
                    None,
                )
            }
            Some(CaptureScenario::SystemHardware) => {
                dashboard.section = SystemPageSection::Hardware;
                (false, None)
            }
            Some(CaptureScenario::SystemNpu) => {
                dashboard.section = SystemPageSection::Hardware;
                // Readiness belongs to the post-layout scroll state above.
                (false, None)
            }
            Some(CaptureScenario::HistorySixtyMinutes) => {
                dashboard.section = SystemPageSection::Dashboard;
                dashboard.history_window = SystemHistoryWindow::SixtyMinutes;
                (
                    seed_system_dashboard_history(history, ingestor, anchor_timestamp_ms),
                    None,
                )
            }
            Some(CaptureScenario::AlertRulesManager) => {
                dashboard.section = SystemPageSection::Dashboard;
                (true, Some(DashboardPanel::AlertRules))
            }
            Some(CaptureScenario::EventCenter) => {
                dashboard.section = SystemPageSection::Dashboard;
                self.event_history_fixture = Some(EventCenterState::capture_event_fixture());
                (true, Some(DashboardPanel::Events))
            }
            Some(CaptureScenario::SavedViewPresets) => {
                dashboard.section = SystemPageSection::Dashboard;
                dashboard.add_capture_saved_view();
                (true, Some(DashboardPanel::SavedViews))
            }
            _ => (false, None),
        };
        if handled {
            self.mark_scenario_ready();
        }
        panel
    }

    /// Prepare deterministic runtime power/fan pages after the normal live
    /// telemetry and process-list readiness gates. The fixture remains inside
    /// the dynamic capability projection; it never mutates static hardware
    /// inventory and does not perform provider I/O.
    pub fn dynamic_device_fixture_requested(&self) -> bool {
        matches!(
            self.scenario,
            Some(CaptureScenario::BatteryFanPerformance | CaptureScenario::BatteryLivePerformance)
        )
    }

    pub fn on_dynamic_device_state(
        &mut self,
        page: &mut TopPage,
        power_supplies: &mut PowerSupplySnapshot,
        sensors: &mut SensorCenterSnapshot,
    ) -> bool {
        if !self.is_enabled()
            || !self.telemetry_ready()
            || !self.ui_data_ready()
            || !self.dynamic_device_fixture_requested()
        {
            return false;
        }
        if self.scenario_ready()
            && power_supplies
                .batteries
                .first()
                .is_some_and(|battery| battery.id == "power-supply:capture-battery")
        {
            return false;
        }
        *page = TopPage::Performance;
        *power_supplies = dynamic_power_fixture();
        *sensors = dynamic_sensor_fixture();
        true
    }
    pub(crate) fn seed_dynamic_capture_history(
        &mut self,
        history: &CorrelatedSystemTelemetryHistory,
        ingestor: &CorrelatedSystemTelemetryIngestor,
        anchor: u64,
    ) -> bool {
        if !self.dynamic_device_fixture_requested() {
            return false;
        }
        if !self.dynamic_history_seeded {
            if !dynamic_history::seed(history, ingestor, anchor) {
                return false;
            }
            self.dynamic_history_seeded = true;
        }
        self.mark_scenario_ready();
        true
    }
}

impl super::RootView {
    /// Isolate controlled capture observations from host samples collected at startup.
    pub(crate) fn prepare_dashboard_capture_history(&mut self) {
        if !self.capture_evidence.dashboard_history_fixture_requested() {
            return;
        }
        let (telemetry, ingestor) =
            TelemetryStore::shared_with_correlated_ingestion(HistoryRetention::PRODUCT);
        self.live_graph_history =
            LiveGraphHistory::from_store(telemetry.clone(), MAX_HISTORY_CAPACITY);
        self.telemetry = telemetry;
        self.telemetry_ingestor = ingestor;
    }
}

#[cfg(test)]
#[path = "../../../tests/gui/gpui_app/root/capture/tests.rs"]
mod tests;
