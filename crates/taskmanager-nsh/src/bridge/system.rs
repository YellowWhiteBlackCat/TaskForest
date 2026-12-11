//! System-page section projections (GPUI System page, text form).
//!
//! The section vocabulary and order mirror GPUI's header pills
//! (Dashboard / Hardware / Health). The Hardware body folds the
//! shared system-information groups — the single cross-frontend owner
//! projection the About surface also binds — followed by the GPUI
//! System page's section facts that the owner groups do not carry
//! (Device extras, CPU identity/clocks/caches, memory module facts,
//! storage and graphics inventory), in GPUI section order and row
//! spellings, preceded by the GPUI hero identity lines and followed
//! by the parameter tile rows and SMBIOS/NPU inventory rows. Only
//! GPUI's graphical card geometry stays deferred (NSH-0701). The
//! Health body reuses the
//! system-health
//! builder behind the health bar. The Dashboard body folds the owner
//! timeline readouts (Latest/Peak per metric, GPUI pill spellings)
//! plus the process/alert summary counts; the graphical history grid,
//! window selection, and metric paging stay deferred.

use std::sync::Arc;

use taskforest_core::core::process::ProcessItem;
use taskmanager_application::snapshot_export::{
    SnapshotExportPayload, SnapshotExportState, SnapshotExportSubmitError, SnapshotExportTarget,
};

use taskforest_core::core::appearance::DesktopAppearance;
use taskforest_core::core::hardware::HardwareInfo;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::npu::{NpuDevice, NpuInventorySnapshot};
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::SmbiosMemoryState;
use taskmanager_application::i18n::npu_engine_kind_label;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::{
    SystemHistoryWindow, SystemPageSection, TimelineMetric, TimelineSelection, TimelineSeries,
    TimelineStatistic,
};
use taskmanager_application::truncate_text;
use taskmanager_ui_contract::presentation::dashboard::{DashboardMetricWindow, MetricPaging};

use super::Session;
use super::hardware_tiles::tile_rows;
use taskmanager_shell::presentation::system_information::groups;
use taskmanager_shell::presentation::{
    gigahertz, health_score_for_snapshot, health_score_summary, kernel_error_summary,
    missing_value, observed_percentage, smbios_memory_inventory_rows,
};

/// The section pill order GPUI's System header renders.
pub(crate) const SYSTEM_SECTIONS: [SystemPageSection; 3] = [
    SystemPageSection::Dashboard,
    SystemPageSection::Hardware,
    SystemPageSection::Health,
];

/// Stable view-model token for one section (pill identity).
#[must_use]
pub(crate) const fn section_token(section: SystemPageSection) -> &'static str {
    match section {
        SystemPageSection::Dashboard => "dashboard",
        SystemPageSection::Hardware => "hardware",
        SystemPageSection::Health => "health",
    }
}

/// Owner locale key for one section pill label (GPUI pill copy).
#[must_use]
pub(crate) const fn section_label_key(section: SystemPageSection) -> &'static str {
    match section {
        SystemPageSection::Dashboard => "dashboard.title",
        SystemPageSection::Hardware => "dashboard.hardware",
        SystemPageSection::Health => "health.title",
    }
}

/// Hardware section body: grouped owner rows in group order. No
/// hardware fact renders the shared unavailable line, never a
/// fabricated group. The owner groups (shared with the About surface)
/// come first; GPUI System-page section facts the groups do not carry
/// follow in GPUI order (Device extras, CPU, Memory, Storage,
/// Graphics). Live-snapshot rows appear only when a snapshot exists.
pub(super) fn hardware_text(
    hardware: Option<&HardwareInfo>,
    appearance: DesktopAppearance,
    snapshot: Option<&SystemSnapshot>,
    units: UnitPreferences,
    smbios_state: &SmbiosMemoryState,
    npu_inventory: Option<&NpuInventorySnapshot>,
) -> String {
    let Some(hardware) = hardware else {
        return t("empty.unavailable_title").to_owned();
    };
    let mut out = String::new();
    // Hero identity lines (GPUI hero card text mirror): product or
    // hostname title, dim identity subtitle, virtualization badge.
    // The card geometry stays deferred; the facts are the same.
    let hero_title = hardware
        .product_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| hardware.hostname.clone())
        .unwrap_or_else(|| t("system.title").to_owned());
    out.push_str(&hero_title);
    let os_line = joined_optional(hardware.os_name.as_deref(), hardware.os_version.as_deref());
    let hero_subtitle = [
        hardware
            .hostname
            .as_deref()
            .map(str::trim)
            .filter(|host| !host.is_empty()),
        os_line
            .trim()
            .ne(&missing_value())
            .then_some(os_line.as_str()),
        hardware
            .kernel_version
            .as_deref()
            .map(str::trim)
            .filter(|kernel| !kernel.is_empty()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    if !hero_subtitle.is_empty() {
        out.push('\n');
        out.push_str(&hero_subtitle);
    }
    if let Some(virt) = hardware.virt.as_deref() {
        out.push_str(&format!("\n{}: {virt}", t("common.virtualization")));
    }
    for group in groups(hardware, appearance) {
        let rows = group
            .rows
            .into_iter()
            .map(|row| (t(row.label_key).to_owned(), row.value))
            .collect();
        append_group(&mut out, t(group.title_key), rows);
    }
    append_group(
        &mut out,
        t("system.section.device"),
        device_extra_rows(hardware, snapshot),
    );
    append_group(
        &mut out,
        t("system.section.cpu"),
        cpu_section_rows(hardware, snapshot, units),
    );
    if let Some(snapshot) = snapshot {
        append_group(
            &mut out,
            t("system.title"),
            tile_rows(hardware, snapshot, units),
        );
        append_group(
            &mut out,
            t("system.section.memory"),
            memory_section_rows(snapshot, units),
        );
        append_group(
            &mut out,
            t("system.memory_inventory"),
            memory_inventory_rows(smbios_state, units),
        );
        append_group(
            &mut out,
            t("system.section.storage"),
            storage_section_rows(snapshot, units),
        );
        append_group(
            &mut out,
            t("system.section.graphics"),
            graphics_section_rows(snapshot, npu_inventory, units),
        );
    }
    out
}

/// SMBIOS memory-inventory rows (GPUI card mirror): only an accepted
/// payload renders rows; loading without a last-good payload, failure,
/// and closed states paint nothing (the Settings permission center
/// owns those states, exactly like GPUI).
fn memory_inventory_rows(
    state: &SmbiosMemoryState,
    units: UnitPreferences,
) -> Vec<(String, String)> {
    match state {
        SmbiosMemoryState::Ready(ready) => smbios_memory_inventory_rows(&ready.snapshot, units),
        SmbiosMemoryState::Loading {
            last_good: Some(ready),
            ..
        } => smbios_memory_inventory_rows(&ready.snapshot, units),
        _ => Vec::new(),
    }
}

/// GPUI NPU inventory rows (identity, utilization, engines, split
/// memory facts) for one successful discovered inventory; no
/// inventory or a typed failure renders nothing.
fn npu_inventory_rows(
    inventory: Option<&NpuInventorySnapshot>,
    units: UnitPreferences,
) -> Vec<(String, String)> {
    let Some(inventory) = inventory.filter(|inventory| inventory.is_success()) else {
        return Vec::new();
    };
    inventory
        .devices
        .iter()
        .flat_map(|device| npu_device_rows(device, units))
        .collect()
}

fn npu_device_rows(device: &NpuDevice, units: UnitPreferences) -> Vec<(String, String)> {
    let prefix = format!("{} {}", t("npu.title"), device.device_id.as_str());
    let qualified = |fact: &str| format!("{prefix} · {fact}");
    let brand = device
        .brand
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| t("npu.device_title"));
    let driver = device
        .driver
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map_or_else(String::new, |driver| format!(" ({driver})"));
    let mut rows = vec![
        (prefix.clone(), format!("{brand}{driver}")),
        (
            qualified(t("common.utilization")),
            observed_percentage(device.utilization_pct.current_value().copied()),
        ),
    ];
    for engine in &device.engines {
        rows.push((
            qualified(npu_engine_kind_label(engine.kind)),
            observed_percentage(engine.utilization_pct.current_value().copied()),
        ));
    }
    for (label_key, bytes) in [
        (
            "npu.dedicated_memory",
            device.memory.dedicated_total_bytes.current_value().copied(),
        ),
        (
            "npu.shared_memory",
            device.memory.shared_total_bytes.current_value().copied(),
        ),
        (
            "npu.sram",
            device.memory.sram_total_bytes.current_value().copied(),
        ),
    ] {
        if let Some(bytes) = bytes {
            rows.push((
                qualified(t(label_key)),
                units.format_quantity(bytes, QuantityFamily::Memory, false),
            ));
        }
    }
    rows
}

/// Append one titled group of `label: value` rows; an empty group
/// renders nothing (GPUI section-omission discipline).
fn append_group(out: &mut String, title: &str, rows: Vec<(String, String)>) {
    if rows.is_empty() {
        return;
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(title);
    for (label, value) in rows {
        out.push_str(&format!("\n{label}: {value}"));
    }
}

/// GPUI Device-section facts the owner groups do not carry: kernel
/// module count, truncated boot args, kernel errors, product/chipset
/// identity, firmware, secure boot, and the health score.
fn device_extra_rows(
    hardware: &HardwareInfo,
    snapshot: Option<&SystemSnapshot>,
) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let Some(count) = hardware.kernel_modules_count {
        rows.push((t("system.kernel_modules").to_owned(), count.to_string()));
    }
    if let Some(args) = hardware.kernel_cmdline.as_deref() {
        rows.push((t("system.boot_args").to_owned(), truncate_text(args, 80)));
    }
    if let Some(errors) = kernel_error_summary(hardware) {
        rows.push((t("system.kernel_errors").to_owned(), errors));
    }
    rows.push((
        t("system.model").to_owned(),
        hardware.product_name.clone().unwrap_or_else(missing_value),
    ));
    if let Some(version) = hardware
        .product_version
        .as_deref()
        .map(str::trim)
        .filter(|version| !version.is_empty())
    {
        rows.push((t("system.product_version").to_owned(), version.to_owned()));
    }
    if let Some(chipset) = hardware
        .chipset
        .as_deref()
        .map(str::trim)
        .filter(|chipset| !chipset.is_empty())
    {
        rows.push((t("system.field.chipset").to_owned(), chipset.to_owned()));
    }
    rows.push((
        t("system.firmware").to_owned(),
        joined_optional(
            hardware.firmware_vendor.as_deref(),
            hardware.firmware_version.as_deref(),
        ),
    ));
    if let Some(secure_boot) = hardware.secure_boot {
        rows.push((
            t("system.secure_boot").to_owned(),
            t(if secure_boot {
                "common.enabled"
            } else {
                "common.disabled"
            })
            .to_owned(),
        ));
    }
    if let Some(snapshot) = snapshot
        && let Some(score) = health_score_for_snapshot(snapshot)
    {
        rows.push((
            t("system.health_score").to_owned(),
            health_score_summary(&score),
        ));
    }
    rows
}

/// Join two optional facts with a space; both absent renders the
/// shared missing-value dash (GPUI `joined_optional_text` mirror).
fn joined_optional(first: Option<&str>, second: Option<&str>) -> String {
    let parts: Vec<&str> = [first, second]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        missing_value()
    } else {
        parts.join(" ")
    }
}

/// GPUI CPU-section rows the owner groups do not carry: identity
/// rows, heterogeneous classes, sockets, clocks, multiplier, caches.
/// Snapshot-fed rows render only when a snapshot exists.
fn cpu_section_rows(
    hardware: &HardwareInfo,
    snapshot: Option<&SystemSnapshot>,
    units: UnitPreferences,
) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let Some(codename) = hardware.cpu_identity.codename() {
        rows.push((t("system.cpu_codename").to_owned(), codename.to_owned()));
    }
    if let Some(process) = hardware.cpu_identity.process_node() {
        rows.push((t("system.cpu_process").to_owned(), process.to_owned()));
    }
    if let Some(vendor) = hardware.cpu_identity.vendor_id.as_deref() {
        rows.push((t("system.cpu_vendor").to_owned(), vendor.to_owned()));
    }
    if let Some(code) = hardware.cpu_identity.code() {
        rows.push((t("system.cpu_identity").to_owned(), code));
    }
    let core = &hardware.core_breakdown;
    if core.e_cores > 0 || core.lp_cores > 0 {
        for (label_key, count) in [
            ("cpu.performance_cores", core.p_cores),
            ("cpu.efficiency_cores", core.e_cores),
            ("cpu.low_power_cores", core.lp_cores),
        ] {
            if count > 0 {
                rows.push((t(label_key).to_owned(), count.to_string()));
            }
        }
    }
    rows.push((
        t("common.sockets").to_owned(),
        hardware
            .sockets
            .map_or_else(missing_value, |count| count.to_string()),
    ));
    rows.push((
        t("system.base_clock").to_owned(),
        hardware
            .base_freq_mhz
            .map_or_else(missing_value, |mhz| gigahertz(mhz as f64)),
    ));
    if let Some(snapshot) = snapshot {
        rows.push((
            t("cpu.multiplier").to_owned(),
            snapshot
                .cpu
                .clock_multiplier(hardware.base_freq_mhz)
                .map_or_else(missing_value, |multiplier| format!("×{multiplier:.1}")),
        ));
        rows.push((
            t("system.max_clock").to_owned(),
            snapshot
                .cpu
                .current_max_frequency_mhz()
                .filter(|mhz| *mhz > 0)
                .map_or_else(missing_value, |mhz| gigahertz(mhz as f64)),
        ));
        for (label_key, kb) in [
            ("common.l1_data_cache", snapshot.cpu.l1d_cache_kb),
            ("common.l1_instruction_cache", snapshot.cpu.l1i_cache_kb),
            ("common.l2_cache", snapshot.cpu.l2_cache_kb),
            ("common.l3_cache", snapshot.cpu.l3_cache_kb),
        ] {
            rows.push((
                t(label_key).to_owned(),
                kb.map_or_else(missing_value, |value| {
                    units.format_quantity(value * 1024, QuantityFamily::Memory, false)
                }),
            ));
        }
    }
    if !hardware.instruction_features.is_empty() {
        rows.push((
            t("system.field.instruction_features").to_owned(),
            hardware
                .instruction_features
                .iter()
                .map(|feature| feature.label().to_string())
                .collect::<Vec<_>>()
                .join(" · "),
        ));
    }
    rows
}

/// GPUI Memory-section conditional rows (installed capacity already
/// renders in the owner hardware group).
fn memory_section_rows(snapshot: &SystemSnapshot, units: UnitPreferences) -> Vec<(String, String)> {
    let memory = &snapshot.memory;
    let mut rows = Vec::new();
    if let Some(total) = memory.current_swap_total_bytes().filter(|total| *total > 0) {
        rows.push((
            t("mem.swap").to_owned(),
            units.format_quantity(total, QuantityFamily::Memory, false),
        ));
    }
    if let Some(mhz) = memory.current_speed_mhz().filter(|mhz| *mhz > 0) {
        rows.push((t("system.ram_speed").to_owned(), format!("{mhz} MT/s")));
    }
    for (label_key, value) in [
        ("system.memory_type", memory.current_module_type()),
        (
            "system.memory_manufacturer",
            memory.current_module_manufacturer(),
        ),
        (
            "system.memory_form_factor",
            memory.current_module_form_factor(),
        ),
        (
            "system.memory_part_number",
            memory.current_module_part_number(),
        ),
        (
            "system.memory_serial",
            memory.current_module_serial_number(),
        ),
    ] {
        if let Some(value) = value {
            rows.push((t(label_key).to_owned(), value.to_owned()));
        }
    }
    if let (Some(used), Some(total)) = (memory.current_slots_used(), memory.current_slots_total()) {
        rows.push((
            t("system.memory_slots").to_owned(),
            format!("{used} / {total} {}", t("common.used")),
        ));
    }
    rows
}

/// GPUI Storage-section rows: one identity row per disk plus
/// conditional revision/serial rows.
fn storage_section_rows(
    snapshot: &SystemSnapshot,
    units: UnitPreferences,
) -> Vec<(String, String)> {
    let disk_count = snapshot.disks.len();
    let mut rows = Vec::new();
    for (index, disk) in snapshot.disks.iter().enumerate() {
        let label = if disk_count > 1 {
            format!("{} {}", t("common.disk"), index + 1)
        } else {
            t("common.disk").to_owned()
        };
        let identity = if !disk.model.trim().is_empty() {
            disk.model.trim().to_owned()
        } else if !disk.name.trim().is_empty() {
            disk.name.trim().to_owned()
        } else {
            missing_value()
        };
        let mut details = vec![identity];
        if !disk.disk_type.trim().is_empty() {
            details.push(disk.disk_type.trim().to_owned());
        }
        if let Some(capacity) = disk.current_capacity_bytes() {
            details.push(units.format_quantity(capacity, QuantityFamily::Drive, false));
        }
        rows.push((label, details.join(" · ")));
        if let Some(revision) = disk
            .revision
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            rows.push((t("disk.revision").to_owned(), revision.to_owned()));
        }
        if let Some(serial) = disk
            .serial
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            rows.push((t("disk.serial").to_owned(), serial.to_owned()));
        }
    }
    rows
}

/// GPUI Graphics-section rows: one identity row per GPU plus
/// conditional memory and slot rows, followed by the discovered NPU
/// inventory rows when a successful inventory exists.
fn graphics_section_rows(
    snapshot: &SystemSnapshot,
    npu_inventory: Option<&NpuInventorySnapshot>,
    units: UnitPreferences,
) -> Vec<(String, String)> {
    let gpu_count = snapshot.gpu.len();
    let mut rows = Vec::new();
    for (index, gpu) in snapshot.gpu.iter().enumerate() {
        let label = if gpu_count > 1 {
            format!("{} {index}", t("common.gpu"))
        } else {
            t("common.gpu").to_owned()
        };
        let marketing = gpu
            .marketing_name
            .as_deref()
            .filter(|name| !name.trim().is_empty());
        let mut value = marketing.map_or_else(
            || {
                let brand = gpu.brand.trim();
                if brand.is_empty() {
                    missing_value()
                } else {
                    brand.to_owned()
                }
            },
            str::to_owned,
        );
        if let Some(brand) = marketing.and_then(|marketing| {
            (!gpu.brand.trim().is_empty() && gpu.brand.trim() != marketing.trim())
                .then_some(gpu.brand.trim())
        }) {
            value.push_str(" · ");
            value.push_str(brand);
        }
        rows.push((label, value));
        if let Some(memory) = gpu
            .current_dedicated_vram_total_bytes()
            .or_else(|| gpu.current_memory_total_bytes())
        {
            let memory_label = if gpu_count > 1 {
                format!("{} {}", t("system.graphics_memory"), index + 1)
            } else {
                t("system.graphics_memory").to_owned()
            };
            rows.push((
                memory_label,
                units.format_quantity(memory, QuantityFamily::Memory, false),
            ));
        }
        if let Some(slot) = gpu
            .pci_slot
            .as_deref()
            .filter(|slot| !slot.trim().is_empty())
        {
            rows.push((t("system.graphics_slot").to_owned(), slot.to_owned()));
        }
    }
    rows.extend(npu_inventory_rows(npu_inventory, units));
    rows
}

/// GPUI history-card label/unit vocabulary per metric.
const METRIC_UNITS: [(TimelineMetric, &str, &str); 4] = [
    (TimelineMetric::Cpu, "common.cpu", "%"),
    (TimelineMetric::Memory, "common.memory", "%"),
    (TimelineMetric::Disk, "dashboard.disk_io", "MiB/s"),
    (TimelineMetric::Network, "dashboard.network_io", "MiB/s"),
];

/// Dashboard section body: the summary counts line (GPUI Counts form)
/// followed by one Latest/Peak readout line per visible metric.
/// Missing readouts render the typed unavailable copy, never a zero.
pub(super) fn dashboard_text(
    series: &TimelineSeries,
    process_count: Option<usize>,
    active_alerts: usize,
    visible: &[TimelineMetric],
) -> String {
    let mut out = format!(
        "{} {} · {} {}",
        t("dashboard.processes"),
        process_count.map_or_else(missing_value, |count| count.to_string()),
        t("dashboard.active_alerts"),
        active_alerts,
    );
    for (metric, label_key, unit) in METRIC_UNITS
        .into_iter()
        .filter(|(metric, _, _)| visible.contains(metric))
    {
        out.push_str(&format!(
            "\n{}: {} {} · {} {}",
            t(label_key),
            t("dashboard.latest"),
            format_readout(series, metric, TimelineStatistic::Latest, unit),
            t("dashboard.peak"),
            format_readout(series, metric, TimelineStatistic::Peak, unit),
        ));
    }
    out
}

/// GPUI `format_readout`: one-decimal value with its unit, or the
/// typed unavailable line.
fn format_readout(
    series: &TimelineSeries,
    metric: TimelineMetric,
    statistic: TimelineStatistic,
    unit: &str,
) -> String {
    series
        .readout(TimelineSelection::new(metric, statistic))
        .map_or_else(
            || t("dashboard.unavailable").to_owned(),
            |readout| format!("{:.1} {unit}", readout.value),
        )
}

impl Session {
    /// Set the dashboard history window (frontend-local state, GPUI
    /// `DashboardState.history_window` parity).
    pub fn set_dashboard_window(&mut self, window: SystemHistoryWindow) {
        self.dashboard_window = window;
        self.dashboard_first_metric = 0;
    }

    /// Current dashboard metric window (two visible metrics, the
    /// text-grid page size) resolved through the owner rule.
    pub(crate) fn dashboard_metric_window(&self) -> DashboardMetricWindow {
        DashboardMetricWindow::resolve(self.dashboard_first_metric, 2)
    }

    /// Page the dashboard metric window (GPUI paging pills parity;
    /// owner `paged` clamps at both ends).
    pub fn page_dashboard_metrics(&mut self, step: MetricPaging) {
        self.dashboard_first_metric = self.dashboard_metric_window().paged(step).first;
    }

    /// Select the dashboard readout statistic (GPUI readout pills
    /// parity).
    pub fn set_dashboard_selection(&mut self, selection: TimelineSelection) {
        self.dashboard_selection = selection;
    }

    /// Queue a snapshot export of the current system snapshot and
    /// process table (GPUI System page Export pill mirror). Without
    /// a live snapshot or an export session the typed unavailable
    /// notice renders instead; submit outcomes map to the GPUI keys.
    pub fn export_system_snapshot(&mut self) {
        let snapshot = self.shell.projection().snapshot.clone();
        let processes: Arc<[ProcessItem]> = self
            .shell
            .projection()
            .processes
            .as_ref()
            .map_or_else(Arc::default, |rows| {
                Arc::<[ProcessItem]>::from(rows.as_slice())
            });
        let (Some(session), Some(snapshot)) = (self.snapshot_export.as_mut(), snapshot) else {
            self.snapshot_export_notice = Some(t("system.export_unavailable").to_owned());
            return;
        };
        let payload = SnapshotExportPayload::new(
            snapshot,
            processes,
            SnapshotExportTarget::current_directory("taskmanager-snapshot"),
        );
        self.snapshot_export_notice = Some(match session.submit(payload) {
            Ok(_) => t("system.export_queued").to_owned(),
            Err(SnapshotExportSubmitError::Busy(_)) => t("system.export_busy").to_owned(),
            Err(SnapshotExportSubmitError::RequestSpaceExhausted) => {
                t("system.export_unavailable").to_owned()
            }
            Err(SnapshotExportSubmitError::Rejected(error)) => {
                t("system.export_failed").replace("{}", error.detail())
            }
        });
    }

    /// Fold snapshot-export completions into the notice line (GPUI
    /// `drain_snapshot_export_completions` mirror); called from the
    /// bounded drain tick.
    pub(super) fn drain_snapshot_export(&mut self) {
        let Some(session) = self.snapshot_export.as_mut() else {
            return;
        };
        if session.drain() == 0 {
            return;
        }
        match session.state().clone() {
            SnapshotExportState::Ready { base, .. } => {
                self.snapshot_export_notice = Some(t("system.export_success").replace("{}", &base));
            }
            SnapshotExportState::Failed { error, .. } => {
                self.snapshot_export_notice =
                    Some(t("system.export_failed").replace("{}", error.detail()));
            }
            _ => {}
        }
    }
}
