//! Structured Hardware body assembly (Stage 30 split from
//! `system.rs` by the line guard): hero identity fields, parameter
//! tiles, and section groups in GPUI page order, folded from the
//! row builders in `super::system` and `super::hardware_tiles`.

use taskforest_core::core::appearance::DesktopAppearance;
use taskforest_core::core::hardware::HardwareInfo;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::npu::NpuInventorySnapshot;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::SmbiosMemoryState;
use taskmanager_application::i18n::t;
use taskmanager_shell::ShellApp;
use taskmanager_shell::presentation::missing_value;
use taskmanager_shell::presentation::system_information::groups;

use super::hardware_tiles::tile_rows;
use super::system::{
    accepted_dmi_identity, cpu_section_rows, device_extra_rows, graphics_section_rows,
    joined_optional, memory_inventory_rows, memory_section_rows, storage_section_rows,
};

/// One titled Hardware section group (GPUI section card mirror):
/// owner title plus ordered label/value rows. The owner groups
/// (shared with the About surface) come first; GPUI System-page
/// section facts the groups do not carry follow in GPUI order
/// (Device extras, CPU, Memory, Storage, Graphics).
/// Live-snapshot rows appear only when a snapshot exists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HardwareGroupView {
    pub title: String,
    pub rows: Vec<(String, String)>,
}

/// Structured Hardware body for the graphical card rendering: hero
/// identity lines, parameter tiles, and section groups in GPUI page
/// order. The flattened text form is derived from this same
/// structure, so the copy text and the cards can never drift.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HardwareView {
    pub hero_title: String,
    pub hero_subtitle: String,
    pub hero_badge: Option<String>,
    pub tiles: Vec<(String, String)>,
    pub groups: Vec<HardwareGroupView>,
}

/// Push one non-empty group (GPUI section-omission discipline).
fn push_group(groups: &mut Vec<HardwareGroupView>, title: &str, rows: Vec<(String, String)>) {
    if !rows.is_empty() {
        groups.push(HardwareGroupView {
            title: title.to_owned(),
            rows,
        });
    }
}

/// Structured Hardware body; `None` without a hardware fact (the
/// text form renders the shared unavailable line instead).
pub(super) fn build_hardware_view(
    hardware: Option<&HardwareInfo>,
    appearance: DesktopAppearance,
    snapshot: Option<&SystemSnapshot>,
    units: UnitPreferences,
    smbios_state: &SmbiosMemoryState,
    npu_inventory: Option<&NpuInventorySnapshot>,
) -> Option<HardwareView> {
    let hardware = hardware?;
    // Hero identity lines (GPUI hero card mirror).
    let hero_title = hardware
        .product_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| hardware.hostname.clone())
        .unwrap_or_else(|| t("system.title").to_owned());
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
    let hero_badge = hardware
        .virt
        .as_deref()
        .map(|virt| format!("{}: {virt}", t("common.virtualization")));
    let mut section_groups = Vec::new();
    for group in groups(hardware, appearance) {
        let rows = group
            .rows
            .into_iter()
            .map(|row| (t(row.label_key).to_owned(), row.value))
            .collect();
        push_group(&mut section_groups, t(group.title_key), rows);
    }
    push_group(
        &mut section_groups,
        t("system.section.device"),
        device_extra_rows(hardware, snapshot, accepted_dmi_identity(smbios_state)),
    );
    push_group(
        &mut section_groups,
        t("system.section.cpu"),
        cpu_section_rows(hardware, snapshot, units),
    );
    let mut tiles = Vec::new();
    if let Some(snapshot) = snapshot {
        tiles = tile_rows(hardware, snapshot, units);
        let mut memory_rows = memory_section_rows(snapshot, units);
        let installed = hardware
            .total_memory_mb
            .and_then(|mb| mb.checked_mul(1024 * 1024))
            .map_or_else(missing_value, |bytes| {
                units.format_quantity(bytes, QuantityFamily::Memory, false)
            });
        memory_rows.insert(0, (t("common.memory").to_owned(), installed));
        push_group(
            &mut section_groups,
            t("system.section.memory"),
            memory_rows,
        );
        push_group(
            &mut section_groups,
            t("system.memory_inventory"),
            memory_inventory_rows(smbios_state, units),
        );
        push_group(
            &mut section_groups,
            t("system.section.storage"),
            storage_section_rows(snapshot, units),
        );
        push_group(
            &mut section_groups,
            t("system.section.graphics"),
            graphics_section_rows(snapshot, npu_inventory, units),
        );
    }
    Some(HardwareView {
        hero_title,
        hero_subtitle,
        hero_badge,
        tiles,
        groups: section_groups,
    })
}

/// Section-gated builder for the view-model field: the shell owns
/// the SMBIOS lane state, so callers pass the shell, not the state.
pub(super) fn build_for(
    shell: &ShellApp,
    hardware: Option<&HardwareInfo>,
    appearance: DesktopAppearance,
    snapshot: Option<&SystemSnapshot>,
    units: UnitPreferences,
    npu_inventory: Option<&NpuInventorySnapshot>,
) -> Option<HardwareView> {
    build_hardware_view(
        hardware,
        appearance,
        snapshot,
        units,
        shell.smbios_memory_state(),
        npu_inventory,
    )
}

pub(super) fn flatten_hardware_view(view: &HardwareView) -> String {
    let mut lines = vec![view.hero_title.clone()];
    if !view.hero_subtitle.is_empty() {
        lines.push(view.hero_subtitle.clone());
    }
    if let Some(badge) = &view.hero_badge {
        lines.push(badge.clone());
    }
    if !view.tiles.is_empty() {
        lines.push(t("system.title").to_owned());
        for (label, value) in &view.tiles {
            lines.push(format!("{label}: {value}"));
        }
    }
    for group in &view.groups {
        lines.push(group.title.clone());
        for (label, value) in &group.rows {
            lines.push(format!("{label}: {value}"));
        }
    }
    lines.join("\n")
}
/// View-model entry: section gate plus the shell projection folds
/// (hardware fact, snapshot, NPU inventory) resolved in one place.
pub(super) fn build_for_shell(
    shell: &ShellApp,
    appearance: DesktopAppearance,
    snapshot: Option<&SystemSnapshot>,
    units: UnitPreferences,
    active: bool,
) -> Option<HardwareView> {
    active
        .then(|| {
            build_for(
                shell,
                shell.projection().hardware.as_ref(),
                appearance,
                snapshot,
                units,
                shell.projection().npu_inventory.as_ref(),
            )
        })
        .flatten()
}
