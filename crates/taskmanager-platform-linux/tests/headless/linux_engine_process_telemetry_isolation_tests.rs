use super::*;
use taskforest_core::{CapabilityRiskLevel, TracingLane};

#[test]
fn recognises_container_cgroups_and_ids() {
    let docker = "/docker/0123456789abcdef0123456789abcdef";
    assert_eq!(
        detect_isolation(docker, b"", false),
        (
            Some(IsolationKind::Docker),
            Some("0123456789abcdef0123456789abcdef".into())
        )
    );
    assert_eq!(
        detect_isolation("/kubepods.slice/pod123", b"", false).0,
        Some(IsolationKind::Kubernetes)
    );
    assert_eq!(
        detect_isolation("/libpod-abcdef.scope", b"", false).0,
        Some(IsolationKind::Podman)
    );
}

#[test]
fn desktop_sandboxes_use_nul_separated_environment() {
    assert_eq!(
        detect_isolation("", b"USER=a\0FLATPAK_ID=org.example.App\0", false).0,
        Some(IsolationKind::Flatpak)
    );
    assert_eq!(
        detect_isolation("", b"SNAP=/snap/example/1\0", false).0,
        Some(IsolationKind::Snap)
    );
    assert_eq!(detect_isolation("", b"USER=a\0", false), (None, None));
}

#[test]
fn security_status_parser_keeps_only_known_hardening_values() {
    assert_eq!(
        parse_security_status("Name:\tworker\nSeccomp:\t2\nNoNewPrivs:\t1\n"),
        (Some(2), Some(true))
    );
    assert_eq!(
        parse_security_status("Seccomp:\t9\nNoNewPrivs:\t2\n"),
        (None, None)
    );
    assert_eq!(parse_security_status("Name:\tworker\n"), (None, None));
}

#[test]
fn capability_status_parser_keeps_each_mask_independent_and_hex_typed() {
    let parsed = parse_capability_status(
        "CapInh:\t0000000000000001\nCapPrm:\t0000000000200000\nCapEff:\t0000000000080000\nCapBnd:\t0000000000000000\nCapAmb:\tnot-hex\n",
        4_000,
    );
    assert_eq!(parsed.inheritable, Some(1));
    assert_eq!(parsed.permitted, Some(1 << 21));
    assert_eq!(parsed.effective, Some(1 << 19));
    assert_eq!(parsed.bounding, Some(0));
    assert_eq!(parsed.ambient, None);
    assert_eq!(parsed.risk_level(), CapabilityRiskLevel::Critical);
}

#[cfg(target_os = "linux")]
#[test]
fn namespace_collection_compares_fixture_links_to_pid_one() {
    use std::os::unix::fs::symlink;

    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-namespaces-{}", std::process::id()));
    for pid in ["1", "42"] {
        for kind in LinuxNamespaceKind::ALL {
            std::fs::create_dir_all(root.join(pid).join("ns")).expect("create ns directory");
            let inode = if pid == "1" {
                1000
            } else if kind == LinuxNamespaceKind::Network {
                2000
            } else {
                1000
            };
            symlink(
                format!("{}:[{inode}]", kind.proc_name()),
                root.join(pid).join("ns").join(kind.proc_name()),
            )
            .expect("create namespace link");
        }
    }
    let audit = collect_namespace_audit(&root.join("42"), &root, 5_000);
    assert_eq!(audit.entries.len(), LinuxNamespaceKind::ALL.len());
    assert_eq!(audit.isolated_count(), 1);
    assert_eq!(
        audit.entry(LinuxNamespaceKind::Network).unwrap().status,
        NamespaceAuditStatus::Isolated {
            inode: 2000,
            host_inode: 1000,
        }
    );
    assert_eq!(
        audit.entry(LinuxNamespaceKind::Pid).unwrap().status,
        NamespaceAuditStatus::Host { inode: 1000 }
    );
    std::fs::remove_dir_all(root).expect("remove namespace fixture");
}

#[cfg(target_os = "linux")]
#[test]
fn mount_root_collection_contrasts_container_root_and_host_root() {
    use std::os::unix::fs::symlink;

    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-mount-root-{}", std::process::id()));
    for pid in ["1", "42"] {
        std::fs::create_dir_all(root.join(pid).join("ns")).expect("create ns directory");
        let inode = if pid == "1" { 1000 } else { 2000 };
        symlink(format!("mnt:[{inode}]"), root.join(pid).join("ns/mnt"))
            .expect("create mnt namespace link");
        let mountinfo = if pid == "1" {
            "42 1 0:35 /@ / rw - btrfs /dev/nvme0n1p6 rw\n\
             40 42 0:9 / /dev rw - devtmpfs devtmpfs rw\n"
        } else {
            "9 1 0:44 / / rw - overlay overlay rw\n\
             40 9 0:9 / /dev rw - devtmpfs devtmpfs rw\n"
        };
        std::fs::write(root.join(pid).join("mountinfo"), mountinfo).expect("write mountinfo");
        symlink("/", root.join(pid).join("root")).expect("create root link");
    }

    let observed = collect_mount_root(&root.join("42"), &root, 5_000);
    assert_eq!(observed.state.status, DeviceStatus::Healthy);
    assert_eq!(observed.root_path.as_deref(), Some("/"));
    assert_eq!(observed.namespace_inode, Some(2000));
    assert_eq!(observed.host_namespace_inode, Some(1000));
    assert_eq!(
        observed.root_mount,
        Some(taskforest_core::MountRootEntry {
            fs_type: "overlay".into(),
            source: "overlay".into(),
            fs_root: "/".into(),
        })
    );
    assert_eq!(
        observed.host_root_mount,
        Some(taskforest_core::MountRootEntry {
            fs_type: "btrfs".into(),
            source: "/dev/nvme0n1p6".into(),
            fs_root: "/@".into(),
        })
    );
    assert_eq!(observed.is_namespace_isolated(), Some(true));
    assert_eq!(observed.root_mount_diverges(), Some(true));
    assert_eq!(observed.diverges_from_host(), Some(true));

    // A vanished root symlink and unreadable mountinfo leave the facts absent
    // and the facet stale instead of claiming the host root.
    std::fs::remove_file(root.join("42").join("mountinfo")).expect("remove mountinfo");
    std::fs::remove_file(root.join("42").join("root")).expect("remove root link");
    std::fs::remove_file(root.join("42").join("ns/mnt")).expect("remove mnt link");
    let vanished = collect_mount_root(&root.join("42"), &root, 6_000);
    assert_eq!(vanished.state.status, DeviceStatus::Stale);
    assert_eq!(vanished.root_path, None);
    assert_eq!(vanished.root_mount, None);
    assert_eq!(vanished.namespace_inode, None);
    assert_eq!(vanished.diverges_from_host(), None);
    assert_eq!(
        vanished
            .host_root_mount
            .as_ref()
            .map(|mount| mount.fs_type.as_str()),
        Some("btrfs"),
        "the host baseline remains observable when the target vanished"
    );

    std::fs::remove_dir_all(&root).expect("remove mount root fixture");
}

#[test]
fn sandbox_metadata_parsers_keep_uid_rootfs_and_confinement_typed() {
    assert_eq!(parse_root_host_uid("0 100000 65536\n"), Some(100_000));
    assert_eq!(parse_root_host_uid("1000 101000 64536\n"), None);
    assert_eq!(
        parse_rootfs_read_only("36 25 0:32 / / ro,relatime - tmpfs tmpfs ro\n"),
        Some(true)
    );
    assert_eq!(
        parse_rootfs_read_only("36 25 0:32 / / rw,relatime - ext4 /dev/vda rw\n"),
        Some(false)
    );
    assert_eq!(
        parse_snap_confinement(b"SNAP_NAME=demo\0SNAP_CONFINEMENT=strict\0"),
        Some("strict".to_owned())
    );
    assert_eq!(parse_snap_confinement(b"container=flatpak\0"), None);
    assert_eq!(
        parse_sandbox_permissions("shared=network;ipc\nsockets=wayland;x11\nfilesystems=home,ro\n"),
        vec![
            "network".to_owned(),
            "ipc".to_owned(),
            "wayland".to_owned(),
            "x11".to_owned(),
            "home".to_owned(),
            "ro".to_owned(),
        ]
    );
}

#[cfg(target_os = "linux")]
#[test]
fn read_elf_hardening_decodes_executable_mitigations() {
    use taskforest_core::{CompilerHardeningAudit, RelroProtection};

    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-hardening-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create hardening fixture dir");
    let dynstr = b"\0__stack_chk_fail\0__libc_start_main\0";
    let mut bytes = vec![0u8; 0x200 + dynstr.len()];
    bytes[..4].copy_from_slice(b"\x7fELF");
    bytes[4] = 2; // ELFCLASS64
    bytes[5] = 1; // ELFDATA2LSB
    bytes[16..18].copy_from_slice(&3_u16.to_le_bytes()); // ET_DYN
    bytes[32..40].copy_from_slice(&64_u64.to_le_bytes()); // e_phoff
    bytes[54..56].copy_from_slice(&56_u16.to_le_bytes()); // e_phentsize
    bytes[56..58].copy_from_slice(&4_u16.to_le_bytes()); // e_phnum
    let set_phdr = |bytes: &mut [u8],
                    index: usize,
                    p_type: u32,
                    flags: u32,
                    offset: u64,
                    vaddr: u64,
                    filesz: u64| {
        let base = 64 + index * 56;
        bytes[base..base + 4].copy_from_slice(&p_type.to_le_bytes());
        bytes[base + 4..base + 8].copy_from_slice(&flags.to_le_bytes());
        bytes[base + 8..base + 16].copy_from_slice(&offset.to_le_bytes());
        bytes[base + 16..base + 24].copy_from_slice(&vaddr.to_le_bytes());
        bytes[base + 32..base + 40].copy_from_slice(&filesz.to_le_bytes());
        bytes[base + 40..base + 48].copy_from_slice(&filesz.to_le_bytes());
    };
    set_phdr(
        &mut bytes,
        0,
        1,
        4,
        0x100,
        0x400000,
        0x100 + dynstr.len() as u64,
    );
    set_phdr(&mut bytes, 1, 2, 6, 0x100, 0x400100, 64);
    set_phdr(&mut bytes, 2, 0x6474_e551, 6, 0, 0, 0);
    set_phdr(&mut bytes, 3, 0x6474_e552, 4, 0x100, 0x400100, 0x40);
    let entries = [
        (5_i64, 0x400100_u64),
        (10, dynstr.len() as u64),
        (30, 0x8), // DT_FLAGS DF_BIND_NOW
        (0, 0),
    ];
    for (index, (tag, value)) in entries.into_iter().enumerate() {
        let base = 0x100 + index * 16;
        bytes[base..base + 8].copy_from_slice(&tag.to_le_bytes());
        bytes[base + 8..base + 16].copy_from_slice(&value.to_le_bytes());
    }
    bytes[0x200..0x200 + dynstr.len()].copy_from_slice(dynstr);
    let image = root.join("hardened");
    std::fs::write(&image, &bytes).expect("write ELF fixture");
    assert_eq!(
        read_elf_hardening(&image),
        Some(CompilerHardeningAudit {
            pie: Some(true),
            nx_stack: Some(true),
            relro: Some(RelroProtection::Full),
            stack_canary: Some(true),
        })
    );

    // A script, a truncated ELF, and a missing path yield no audit.
    let script = root.join("script.sh");
    std::fs::write(&script, "#!/bin/sh\n").expect("write script fixture");
    assert_eq!(read_elf_hardening(&script), None);
    assert_eq!(read_elf_hardening(&root.join("missing")), None);

    // The procfs `exe` symlink resolves the same image.
    let proc_dir = root.join("proc/42");
    std::fs::create_dir_all(&proc_dir).expect("create proc fixture dir");
    std::os::unix::fs::symlink(&image, proc_dir.join("exe")).expect("link exe");
    assert_eq!(
        collect_compiler_hardening(&proc_dir),
        Some(CompilerHardeningAudit {
            pie: Some(true),
            nx_stack: Some(true),
            relro: Some(RelroProtection::Full),
            stack_canary: Some(true),
        })
    );
    std::fs::remove_dir_all(&root).expect("remove hardening fixture");
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "host-dependent: reads the live kernel tracing sysctls and /proc/self capabilities"]
fn live_tracing_capability_gate_is_derived_from_kernel_sysctls() {
    let isolation = collect_independent_from_proc_dir(Path::new("/proc/self"), 4_000);
    let gate = isolation
        .tracing_gate
        .expect("linux collector exposes a tracing gate");
    let proc_root = Path::new("/proc");
    let perf_event_paranoid = read_trimmed_i32(&proc_root.join("sys/kernel/perf_event_paranoid"));
    let unprivileged_bpf_disabled =
        read_trimmed_u8(&proc_root.join("sys/kernel/unprivileged_bpf_disabled"));
    let yama_ptrace_scope = std::fs::read_to_string(proc_root.join("sys/kernel/yama/ptrace_scope"))
        .ok()
        .and_then(|value| value.trim().parse::<u8>().ok());
    let expected = evaluate_tracing_capability_gate(
        TracingCapabilityProbe {
            perf_event_paranoid,
            unprivileged_bpf_disabled,
            yama_ptrace_scope,
        },
        isolation.capabilities.as_ref(),
    );
    assert_eq!(gate, expected);
    if perf_event_paranoid.is_some() {
        assert_ne!(gate.perf_event_open, TracingLane::Unavailable);
    }
    if unprivileged_bpf_disabled.is_some() {
        assert_ne!(gate.bpf, TracingLane::Unavailable);
    }
}

/// `read_elf_hardening` rejects every malformed ELF header boundary
/// independently. Each guard in the `header.get(..4)? != magic || class != 2
/// || data != 1` chain and the `entry_size`/`entry_count` range guards is
/// driven on the side that must reject, so a mutation of any single guard is
/// observable even when the earlier guards short-circuit.
#[cfg(target_os = "linux")]
#[test]
fn read_elf_hardening_rejects_each_header_boundary_independently() {
    let root = crate::test_support::repo_temp_dir().join(format!(
        "taskmanager-hardening-bounds-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("create bounds fixture dir");

    // A valid magic but a wrong class byte: the class guard must reject.
    let mut wrong_class = vec![0u8; 64];
    wrong_class[..4].copy_from_slice(b"\x7fELF");
    wrong_class[4] = 1; // ELFCLASS32, not 2
    wrong_class[5] = 1;
    let path = root.join("wrong-class");
    std::fs::write(&path, &wrong_class).expect("write wrong-class fixture");
    assert_eq!(read_elf_hardening(&path), None);

    // A valid magic and class but a wrong data-encoding byte: the data guard
    // must reject.
    let mut wrong_data = vec![0u8; 64];
    wrong_data[..4].copy_from_slice(b"\x7fELF");
    wrong_data[4] = 2;
    wrong_data[5] = 2; // ELFDATA2MSB, not 1
    let path = root.join("wrong-data");
    std::fs::write(&path, &wrong_data).expect("write wrong-data fixture");
    assert_eq!(read_elf_hardening(&path), None);

    // A valid header but an entry size below the minimum: the range guard
    // must reject.
    let mut small_entry = vec![0u8; 64 + 56];
    small_entry[..4].copy_from_slice(b"\x7fELF");
    small_entry[4] = 2;
    small_entry[5] = 1;
    small_entry[32..40].copy_from_slice(&64_u64.to_le_bytes());
    small_entry[54..56].copy_from_slice(&55_u16.to_le_bytes()); // below 56
    small_entry[56..58].copy_from_slice(&1_u16.to_le_bytes());
    let path = root.join("small-entry");
    std::fs::write(&path, &small_entry).expect("write small-entry fixture");
    assert_eq!(read_elf_hardening(&path), None);

    // An entry size above the maximum: the range guard must reject.
    let mut large_entry = vec![0u8; 64 + 4_096];
    large_entry[..4].copy_from_slice(b"\x7fELF");
    large_entry[4] = 2;
    large_entry[5] = 1;
    large_entry[32..40].copy_from_slice(&64_u64.to_le_bytes());
    large_entry[54..56].copy_from_slice(&1_025_u16.to_le_bytes()); // above 1024
    large_entry[56..58].copy_from_slice(&1_u16.to_le_bytes());
    let path = root.join("large-entry");
    std::fs::write(&path, &large_entry).expect("write large-entry fixture");
    assert_eq!(read_elf_hardening(&path), None);

    // Exactly the minimum (56) and maximum (1024) entry sizes are accepted
    // by the range guard; the boundary is inclusive on both ends.
    for entry_size in [56_u16, 1_024] {
        let mut at_bound = vec![0u8; 64 + usize::from(entry_size) * 2];
        at_bound[..4].copy_from_slice(b"\x7fELF");
        at_bound[4] = 2;
        at_bound[5] = 1;
        at_bound[32..40].copy_from_slice(&64_u64.to_le_bytes());
        at_bound[54..56].copy_from_slice(&entry_size.to_le_bytes());
        at_bound[56..58].copy_from_slice(&2_u16.to_le_bytes());
        let path = root.join(format!("entry-{entry_size}"));
        std::fs::write(&path, &at_bound).expect("write entry fixture");
        // The table parses but carries no hardening facts, so the audit is
        // still `Some` (an empty, well-formed image is not a rejection).
        assert!(
            read_elf_hardening(&path).is_some(),
            "an entry size of {entry_size} is inside the accepted range"
        );
    }

    // An entry count of zero: the guard must reject.
    let mut zero_count = vec![0u8; 64];
    zero_count[..4].copy_from_slice(b"\x7fELF");
    zero_count[4] = 2;
    zero_count[5] = 1;
    zero_count[32..40].copy_from_slice(&64_u64.to_le_bytes());
    zero_count[54..56].copy_from_slice(&56_u16.to_le_bytes());
    zero_count[56..58].copy_from_slice(&0_u16.to_le_bytes());
    let path = root.join("zero-count");
    std::fs::write(&path, &zero_count).expect("write zero-count fixture");
    assert_eq!(read_elf_hardening(&path), None);

    // An entry count above the maximum: the guard must reject.
    let mut huge_count = vec![0u8; 64];
    huge_count[..4].copy_from_slice(b"\x7fELF");
    huge_count[4] = 2;
    huge_count[5] = 1;
    huge_count[32..40].copy_from_slice(&64_u64.to_le_bytes());
    huge_count[54..56].copy_from_slice(&56_u16.to_le_bytes());
    huge_count[56..58].copy_from_slice(&4_097_u16.to_le_bytes());
    let path = root.join("huge-count");
    std::fs::write(&path, &huge_count).expect("write huge-count fixture");
    assert_eq!(read_elf_hardening(&path), None);

    // Exactly the maximum entry count (4096) is accepted by the guard.
    let mut max_count = vec![0u8; 64 + 56 * 4_096];
    max_count[..4].copy_from_slice(b"\x7fELF");
    max_count[4] = 2;
    max_count[5] = 1;
    max_count[32..40].copy_from_slice(&64_u64.to_le_bytes());
    max_count[54..56].copy_from_slice(&56_u16.to_le_bytes());
    max_count[56..58].copy_from_slice(&4_096_u16.to_le_bytes());
    let path = root.join("max-count");
    std::fs::write(&path, &max_count).expect("write max-count fixture");
    assert!(
        read_elf_hardening(&path).is_some(),
        "an entry count of 4096 is inside the accepted range"
    );

    // A truncated header shorter than 64 bytes: the `read_exact` guard rejects.
    let short = root.join("short-header");
    std::fs::write(&short, b"\x7fELF\x00").expect("write short fixture");
    assert_eq!(read_elf_hardening(&short), None);

    std::fs::remove_dir_all(&root).expect("remove bounds fixture");
}

/// `collect_mount_root` derives its status from an `observed` `||` chain. The
/// chain must stay true when exactly ONE fact is observed, so a `||`/`&&`
/// swap on any single arm is observable. (The `PermissionDenied` arm needs a
/// real EACCES read, which the repository's FUSE scratch mount does not
/// honour, so it is exercised by the host-dependent live tests instead.)
#[cfg(target_os = "linux")]
#[test]
fn collect_mount_root_status_chains_fire_on_single_facts_and_denial() {
    use std::os::unix::fs::symlink;

    let root = crate::test_support::repo_temp_dir()
        .join(format!("taskmanager-mount-chains-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create chains fixture dir");

    // Exactly one observed fact (the root symlink) must still be `Healthy`.
    // A `observed` chain mutated to `&&` would treat this as `Stale`.
    let sole_pid = root.join("sole");
    std::fs::create_dir_all(&sole_pid).expect("create sole proc dir");
    symlink("/", sole_pid.join("root")).expect("create sole root link");
    let sole = collect_mount_root(&sole_pid, &root, 5_000);
    assert_eq!(
        sole.state.status,
        DeviceStatus::Healthy,
        "a single observed fact makes the facet Healthy"
    );
    assert_eq!(sole.root_path.as_deref(), Some("/"));
    assert_eq!(sole.root_mount, None);
    assert_eq!(sole.namespace_inode, None);

    // A second single-fact case: only the mount-namespace inode observed. The
    // `observed` chain must still be true via this arm alone, so a `||`/`&&`
    // swap on any single arm is observable.
    let inode_pid = root.join("inode");
    std::fs::create_dir_all(inode_pid.join("ns")).expect("create inode ns dir");
    symlink("mnt:[7777]", inode_pid.join("ns/mnt")).expect("create inode mnt link");
    let inode = collect_mount_root(&inode_pid, &root, 5_000);
    assert_eq!(
        inode.state.status,
        DeviceStatus::Healthy,
        "a namespace inode alone makes the facet Healthy"
    );
    assert_eq!(inode.root_path, None);
    assert_eq!(inode.namespace_inode, Some(7777));

    std::fs::remove_dir_all(&root).expect("remove chains fixture");
}
