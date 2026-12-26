use super::*;
use taskforest_core::core::process_telemetry::{MemoryRegion, MemorySignatureKind};

fn fixture_root(label: &str) -> std::path::PathBuf {
    crate::test_support::repo_temp_dir().join(format!(
        "taskmanager-memory-probe-{label}-{}",
        std::process::id()
    ))
}

fn region(start: u64, end: u64, readable: bool, pathname: Option<&str>) -> MemoryRegion {
    MemoryRegion {
        start,
        end,
        readable,
        writable: false,
        executable: false,
        shared: false,
        file_offset: 0,
        inode: 7,
        pathname: pathname.map(ToOwned::to_owned),
    }
}

fn write_window(root: &Path, base: usize, payload: &[u8]) {
    let mut file = vec![0_u8; base.saturating_add(payload.len())];
    if let Some(slot) = file.get_mut(base..base.saturating_add(payload.len())) {
        slot.copy_from_slice(payload);
    }
    std::fs::write(root.join("mem"), file).expect("write fixture memory image");
}

#[test]
fn probes_bounded_window_and_extracts_strings_and_signatures() {
    let root = fixture_root("bounded");
    std::fs::create_dir_all(&root).expect("create fixture root");
    let mut payload = vec![0_u8; 0x2000];
    payload[..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
    payload[0x10..0x1b].copy_from_slice(b"taskforest\0");
    payload[0x7f] = b'\n';
    payload[0x80..0x8a].copy_from_slice(b"#!/bin/sh\0");
    payload[0x100..0x10c].copy_from_slice(b"config.toml\0");
    write_window(&root, 0x1000, &payload);
    let regions = [region(0x1000, 0x3000, true, Some("/bin/app"))];

    let probe = collect_memory_probe_from_proc_dir(&root, &regions, 1_000);

    assert_eq!(probe.state.status, DeviceStatus::Healthy);
    assert_eq!(probe.scanned_regions, 1);
    assert_eq!(
        probe.scanned_bytes,
        MAX_MEMORY_PROBE_BYTES_PER_REGION as u64
    );
    assert!(
        probe.truncated,
        "a window larger than the cap is marked truncated"
    );
    assert!(probe.strings.contains(&taskforest_core::MemoryStringMatch {
        address: 0x1010,
        value: "taskforest".to_owned(),
    }));
    assert!(probe.strings.contains(&taskforest_core::MemoryStringMatch {
        address: 0x1100,
        value: "config.toml".to_owned(),
    }));
    assert!(
        probe
            .signatures
            .contains(&taskforest_core::MemorySignatureMatch {
                address: 0x1000,
                kind: MemorySignatureKind::Elf,
            })
    );
    assert!(
        probe
            .signatures
            .contains(&taskforest_core::MemorySignatureMatch {
                address: 0x1080,
                kind: MemorySignatureKind::Script,
            })
    );
    std::fs::remove_dir_all(root).expect("remove fixture root");
}

#[test]
fn skips_unreadable_and_kernel_special_regions() {
    let root = fixture_root("skip");
    std::fs::create_dir_all(&root).expect("create fixture root");
    let mut payload = vec![0_u8; 0x2000];
    payload[0x10..0x16].copy_from_slice(b"hidden");
    payload[0x1010..0x1017].copy_from_slice(b"visible");
    write_window(&root, 0x1000, &payload);
    let regions = [
        region(0x1000, 0x1800, true, Some("[vvar]")),
        region(0x1800, 0x2000, false, Some("/secret")),
        region(0x2000, 0x2800, true, Some("/bin/app")),
    ];

    let probe = collect_memory_probe_from_proc_dir(&root, &regions, 1_000);

    assert_eq!(probe.state.status, DeviceStatus::Healthy);
    assert_eq!(probe.scanned_regions, 1);
    assert_eq!(probe.scanned_bytes, 0x800);
    assert_eq!(probe.strings.len(), 1);
    assert_eq!(probe.strings[0].address, 0x2010);
    assert_eq!(probe.strings[0].value, "visible");
    std::fs::remove_dir_all(root).expect("remove fixture root");
}

#[test]
fn missing_mem_file_reports_typed_unavailable_state() {
    let root = fixture_root("missing");
    std::fs::create_dir_all(&root).expect("create fixture root");
    let probe = collect_memory_probe_from_proc_dir(
        &root,
        &[region(0x1000, 0x2000, true, Some("/bin/app"))],
        1_000,
    );
    assert_eq!(probe.state.status, DeviceStatus::Stale);
    assert_eq!(probe.scanned_regions, 0);
    assert!(probe.strings.is_empty());
    assert!(probe.signatures.is_empty());
    std::fs::remove_dir_all(root).expect("remove fixture root");
}

#[test]
fn caps_scanned_regions_strings_and_signatures() {
    let root = fixture_root("caps");
    std::fs::create_dir_all(&root).expect("create fixture root");
    let mut payload = vec![0_u8; 0x800];
    for index in 0..5_usize {
        let string_offset = 0x100 + index * 0x20;
        let value = format!("string-{index}");
        payload[string_offset..string_offset + value.len()].copy_from_slice(value.as_bytes());
    }
    for index in 0..3_usize {
        let magic_offset = 0x10 + index * 0x20;
        payload[magic_offset..magic_offset + 4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
    }
    let mut image = vec![0_u8; 0x8000];
    let mut regions = Vec::new();
    for index in 0..6_u64 {
        let base = 0x1000 + index * 0x1000;
        let base_usize = usize::try_from(base).expect("fixture address fits usize");
        image[base_usize..base_usize + payload.len()].copy_from_slice(&payload);
        regions.push(region(base, base + 0x800, true, Some("/bin/app")));
    }
    std::fs::write(root.join("mem"), image).expect("write fixture memory image");

    let probe = collect_memory_probe_from_proc_dir(&root, &regions, 1_000);

    assert_eq!(probe.state.status, DeviceStatus::Healthy);
    assert_eq!(probe.scanned_regions, MAX_MEMORY_PROBE_REGIONS as u32);
    assert_eq!(probe.strings.len(), MAX_MEMORY_PROBE_STRINGS);
    assert_eq!(probe.signatures.len(), MAX_MEMORY_PROBE_SIGNATURES);
    assert!(probe.truncated);
    std::fs::remove_dir_all(root).expect("remove fixture root");
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "host-dependent: reads live /proc/self/maps and /proc/self/mem"]
fn live_proc_self_memory_probe_stays_read_only_and_bounded() {
    let maps = super::super::memory_maps::collect_memory_maps_from_proc_dir(
        Path::new("/proc/self"),
        2_000,
    );
    assert_eq!(maps.state.status, DeviceStatus::Healthy);
    let probe = maps
        .string_probe
        .expect("live maps collector attaches a probe receipt");
    assert_eq!(probe.state.status, DeviceStatus::Healthy);
    assert!(probe.scanned_regions > 0);
    assert!(probe.scanned_bytes > 0);
    assert!(
        probe.scanned_bytes
            <= (MAX_MEMORY_PROBE_REGIONS * MAX_MEMORY_PROBE_BYTES_PER_REGION) as u64
    );
    assert!(probe.strings.len() <= MAX_MEMORY_PROBE_STRINGS);
    assert!(probe.signatures.len() <= MAX_MEMORY_PROBE_SIGNATURES);
    assert!(
        !probe.strings.is_empty() || !probe.signatures.is_empty(),
        "live readable process memory yields observed matches"
    );
    assert!(
        probe
            .signatures
            .iter()
            .any(|signature| signature.kind == MemorySignatureKind::Elf),
        "the executable's ELF header is recognized: {:?}",
        probe.signatures
    );
}
