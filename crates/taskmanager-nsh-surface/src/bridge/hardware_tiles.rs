//! GPUI System-page static parameter tiles as text rows (Stage 23
//! split from `system.rs` by the line guard): CPU / Memory /
//! Storage / Graphics value+note folds over the hardware and
//! snapshot facts, mirroring GPUI `build_tiles`.

use taskforest_core::core::hardware::HardwareInfo;
use taskforest_core::core::metrics::SystemSnapshot;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences};
use taskmanager_application::i18n::t;
use taskmanager_application::truncate_text;
use taskmanager_shell::presentation::{gigahertz, missing_value};

/// GPUI static parameter tiles as text rows (title: value · note):
/// CPU, Memory, Storage, Graphics — always four rows when a snapshot
/// exists, with honest dashes for absent facts (GPUI `build_tiles`
/// mirror). The hero card itself is a graphical composition of
/// facts the owner groups already carry, so it stays deferred.
pub(super) fn tile_rows(
    hardware: &HardwareInfo,
    snapshot: &SystemSnapshot,
    units: UnitPreferences,
) -> Vec<(String, String)> {
    let mut cpu_note = Vec::new();
    if let Some(physical) = snapshot.cpu.physical_cores {
        cpu_note.push(format!("{physical} {}", t("common.physical")));
    }
    if let Some(logical) = hardware.cpu_cores.or(snapshot.cpu.logical_cores) {
        cpu_note.push(format!("{logical} {}", t("common.logical")));
    }
    if let Some(base) = hardware.base_freq_mhz {
        cpu_note.push(gigahertz(base as f64));
    }
    let cpu_row = (
        t("common.cpu").to_owned(),
        format!(
            "{} · {}",
            compact_cpu_label(hardware.cpu_brand.as_deref()),
            if cpu_note.is_empty() {
                missing_value()
            } else {
                cpu_note.join(" · ")
            }
        ),
    );
    let memory_value = hardware
        .total_memory_mb
        .and_then(|mb| mb.checked_mul(1024 * 1024))
        .map_or_else(missing_value, |bytes| {
            units.format_quantity(bytes, QuantityFamily::Memory, false)
        });
    let memory_note = snapshot
        .memory
        .current_module_type()
        .map(str::to_owned)
        .or_else(|| {
            snapshot
                .memory
                .current_speed_mhz()
                .filter(|mhz| *mhz > 0)
                .map(|mhz| format!("{mhz} MT/s"))
        })
        .unwrap_or_else(missing_value);
    let memory_row = (
        t("common.memory").to_owned(),
        format!("{memory_value} · {memory_note}"),
    );
    let storage_count = snapshot.disks.len();
    let storage_value = match storage_count {
        0 => missing_value(),
        1 => {
            let disk = &snapshot.disks[0];
            if !disk.model.trim().is_empty() {
                disk.model.trim().to_owned()
            } else if !disk.name.trim().is_empty() {
                disk.name.trim().to_owned()
            } else {
                missing_value()
            }
        }
        count => format!("{count} {}", t("common.disk")),
    };
    let storage_total = snapshot
        .disks
        .iter()
        .filter_map(|disk| disk.current_capacity_bytes())
        .fold(0_u64, u64::saturating_add);
    let storage_row = (
        t("system.storage").to_owned(),
        format!(
            "{storage_value} · {}",
            if storage_total > 0 {
                units.format_quantity(storage_total, QuantityFamily::Drive, false)
            } else {
                missing_value()
            }
        ),
    );
    let graphics_count = snapshot.gpu.len();
    let graphics_value = snapshot.gpu.first().map_or_else(missing_value, |gpu| {
        let name = gpu
            .marketing_name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| (!gpu.brand.trim().is_empty()).then_some(gpu.brand.as_str()));
        name.map_or_else(missing_value, str::to_owned)
    });
    let graphics_note = if graphics_count == 0 {
        missing_value()
    } else {
        match snapshot.gpu.first().and_then(|gpu| {
            gpu.current_dedicated_vram_total_bytes()
                .or_else(|| gpu.current_memory_total_bytes())
        }) {
            Some(memory) => format!(
                "{graphics_count} {} · {}",
                t("common.gpu"),
                units.format_quantity(memory, QuantityFamily::Memory, false)
            ),
            None => format!("{graphics_count} {}", t("common.gpu")),
        }
    };
    vec![
        cpu_row,
        memory_row,
        storage_row,
        (
            t("common.gpu").to_owned(),
            format!("{graphics_value} · {graphics_note}"),
        ),
    ]
}

/// Compact CPU brand for the tile value (GPUI `compact_cpu_label`
/// mirror): strip trademark tokens, collapse whitespace, truncate
/// through the application owner at 28 chars.
fn compact_cpu_label(value: Option<&str>) -> String {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return missing_value();
    };
    let compact = value
        .replace("(R)", "")
        .replace("(TM)", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    truncate_text(&compact, 28)
}
