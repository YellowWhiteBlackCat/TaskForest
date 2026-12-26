//! Process isolation facts: sandbox identity, hardening bits, capability
//! masks, the seven-class namespace audit, the mount-namespace root
//! boundary resolved from procfs, and ELF compiler hardening mitigations.

use serde::{Deserialize, Serialize};

use super::capabilities::ProcessCapabilities;
use super::namespaces::{LinuxNamespaceAudit, MountNamespaceRoot};
use super::tracing_gate::TracingCapabilityGate;
use crate::core::device_state::DeviceState;

/// GNU RELRO coverage decoded from an executable's program and dynamic
/// headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelroProtection {
    /// A `PT_GNU_RELRO` segment is present and relocation binding is immediate
    /// (`BIND_NOW`).
    Full,
    /// A `PT_GNU_RELRO` segment is present without `BIND_NOW`; only the
    /// non-PLT GOT entries are protected.
    Partial,
    /// The image has no `PT_GNU_RELRO` segment.
    Absent,
}

/// Compiler hardening mitigations decoded from the process executable's ELF
/// image.
///
/// Every fact is independently optional: an unresolvable image leaves the
/// whole audit absent, and a mitigation the static file cannot prove (for
/// example a stack canary in a statically linked image) stays `None` rather
/// than being guessed absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CompilerHardeningAudit {
    /// The executable is position-independent (`ET_DYN`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pie: Option<bool>,
    /// The stack is non-executable: a `PT_GNU_STACK` header is present
    /// without the execute flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nx_stack: Option<bool>,
    /// GNU RELRO coverage from `PT_GNU_RELRO` and immediate binding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relro: Option<RelroProtection>,
    /// The dynamic string table names the stack-protector failure handler.
    /// `None` means not proven rather than absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_canary: Option<bool>,
}

/// One byte range inside the executable file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElfFileRange {
    /// Byte offset from the start of the file.
    pub offset: u64,
    /// Range length in bytes, already bounded by the parser.
    pub size: u64,
}

/// One executable `PT_LOAD` mapping used to translate a virtual address to
/// its file offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElfLoadRange {
    /// File offset of the segment.
    pub offset: u64,
    /// Virtual address of the segment.
    pub vaddr: u64,
    /// File-backed size of the segment.
    pub size: u64,
}

/// Header-derived hardening layout of a 64-bit little-endian ELF image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfHardeningLayout {
    /// The image is position-independent (`ET_DYN`).
    pub pie: bool,
    /// The stack is non-executable when `PT_GNU_STACK` is present; `None`
    /// when the image carries no stack header.
    pub nx_stack: Option<bool>,
    /// A `PT_GNU_RELRO` program header is present.
    pub relro_present: bool,
    /// Bounded file range of the `PT_DYNAMIC` segment, when present.
    pub dynamic: Option<ElfFileRange>,
    /// Executable `PT_LOAD` file mappings for dynamic-table address lookup.
    pub load_ranges: Vec<ElfLoadRange>,
}

/// Facts decoded from the executable's `PT_DYNAMIC` entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ElfDynamicSection {
    /// Relocations must bind immediately (`BIND_NOW` / `DF_BIND_NOW` /
    /// `DF_1_NOW`).
    pub bind_now: bool,
    /// Bounded file range of the dynamic string table, when resolvable.
    pub strtab: Option<ElfFileRange>,
}

const ELFCLASS64: u8 = 2;
const ELFDATA2LSB: u8 = 1;
const ET_DYN: u16 = 3;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_GNU_STACK: u32 = 0x6474_e551;
const PT_GNU_RELRO: u32 = 0x6474_e552;
const PF_X: u32 = 1;
const ELF64_PHDR_MIN_SIZE: usize = 56;
const ELF_MAX_PHDR_COUNT: usize = 4_096;
const DT_NULL: i64 = 0;
const DT_STRTAB: i64 = 5;
const DT_STRSZ: i64 = 10;
const DT_BIND_NOW: i64 = 24;
const DT_FLAGS: i64 = 30;
const DT_FLAGS_1: i64 = 0x6fff_fffb;
const DF_BIND_NOW: u64 = 0x8;
const DF_1_NOW: u64 = 0x1;
const MAX_DYNAMIC_BYTES: u64 = 1024 * 1024;
const MAX_DYNSTR_BYTES: u64 = 4 * 1024 * 1024;

fn elf_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn elf_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn elf_u64_le(bytes: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        bytes.get(offset..offset.checked_add(8)?)?.try_into().ok()?,
    ))
}

fn elf_i64_le(bytes: &[u8], offset: usize) -> Option<i64> {
    Some(i64::from_le_bytes(
        bytes.get(offset..offset.checked_add(8)?)?.try_into().ok()?,
    ))
}

/// Parse the executable's ELF64 little-endian header and program-header table
/// into the header-level hardening layout: position independence, stack
/// executability, RELRO segment presence, the dynamic-segment file range, and
/// the load mappings needed to resolve dynamic virtual addresses.
///
/// Returns `None` for a non-ELF64 little-endian header, a malformed table, or
/// a table with no entries; absent facts are never fabricated.
#[must_use]
pub fn parse_elf_hardening_layout(
    header: &[u8],
    program_headers: &[u8],
) -> Option<ElfHardeningLayout> {
    if header.len() < 64
        || header.get(..4)? != b"\x7fELF"
        || header.get(4)? != &ELFCLASS64
        || header.get(5)? != &ELFDATA2LSB
    {
        return None;
    }
    let pie = elf_u16_le(header, 16)? == ET_DYN;
    let entry_size = usize::from(elf_u16_le(header, 54)?);
    let entry_count = usize::from(elf_u16_le(header, 56)?);
    if !(ELF64_PHDR_MIN_SIZE..=1_024).contains(&entry_size)
        || entry_count == 0
        || entry_count > ELF_MAX_PHDR_COUNT
    {
        return None;
    }
    let table_len = entry_size.checked_mul(entry_count)?;
    if program_headers.len() < table_len {
        return None;
    }
    let mut nx_stack = None;
    let mut relro_present = false;
    let mut dynamic = None;
    let mut load_ranges = Vec::new();
    for index in 0..entry_count {
        let start = index.checked_mul(entry_size)?;
        let entry = program_headers.get(start..start + entry_size)?;
        let p_type = elf_u32_le(entry, 0)?;
        let p_offset = elf_u64_le(entry, 8)?;
        let p_vaddr = elf_u64_le(entry, 16)?;
        let p_filesz = elf_u64_le(entry, 32)?;
        match p_type {
            PT_LOAD => {
                if load_ranges.len() < 64 && p_filesz > 0 {
                    load_ranges.push(ElfLoadRange {
                        offset: p_offset,
                        vaddr: p_vaddr,
                        size: p_filesz,
                    });
                }
            }
            PT_DYNAMIC => {
                if dynamic.is_none() && p_filesz > 0 {
                    dynamic = Some(ElfFileRange {
                        offset: p_offset,
                        size: p_filesz.min(MAX_DYNAMIC_BYTES),
                    });
                }
            }
            PT_GNU_STACK => {
                nx_stack = Some(elf_u32_le(entry, 4)? & PF_X == 0);
            }
            PT_GNU_RELRO => relro_present = true,
            _ => {}
        }
    }
    Some(ElfHardeningLayout {
        pie,
        nx_stack,
        relro_present,
        dynamic,
        load_ranges,
    })
}

/// Decode immediate-binding tags and the dynamic string table range from the
/// `PT_DYNAMIC` segment bytes. A string-table virtual address is translated
/// through the executable load ranges and clamped to the segment remainder
/// and a fixed byte ceiling.
#[must_use]
pub fn parse_elf_dynamic_section(
    dynamic: &[u8],
    load_ranges: &[ElfLoadRange],
) -> ElfDynamicSection {
    let mut bind_now = false;
    let mut strtab_vaddr = None;
    let mut strtab_size = None;
    for entry in dynamic.as_chunks::<16>().0 {
        let Some(tag) = elf_i64_le(entry, 0) else {
            continue;
        };
        let Some(value) = elf_u64_le(entry, 8) else {
            continue;
        };
        match tag {
            DT_NULL => break,
            DT_STRTAB => strtab_vaddr = Some(value),
            DT_STRSZ => strtab_size = Some(value),
            DT_BIND_NOW => bind_now = true,
            DT_FLAGS if value & DF_BIND_NOW != 0 => bind_now = true,
            DT_FLAGS_1 if value & DF_1_NOW != 0 => bind_now = true,
            _ => {}
        }
    }
    let strtab = match (strtab_vaddr, strtab_size) {
        (Some(vaddr), Some(size)) if size > 0 => load_ranges.iter().find_map(|range| {
            let end = range.vaddr.checked_add(range.size)?;
            if vaddr < range.vaddr || vaddr >= end {
                return None;
            }
            let delta = vaddr - range.vaddr;
            let available = range.size - delta;
            let clamped = size.min(available).min(MAX_DYNSTR_BYTES);
            (clamped > 0).then_some(ElfFileRange {
                offset: range.offset.checked_add(delta)?,
                size: clamped,
            })
        }),
        _ => None,
    };
    ElfDynamicSection { bind_now, strtab }
}

/// Whether the dynamic string table names a stack-protector handler.
/// Only a positive match proves the dynamic symbol is referenced; absence
/// stays unproven rather than claiming the binary lacks a canary.
#[must_use]
pub fn parse_elf_has_stack_canary(dynstr: &[u8]) -> bool {
    dynstr
        .split(|byte| *byte == 0)
        .any(|name| name == b"__stack_chk_fail" || name == b"__stack_chk_guard")
}

/// Combine the header layout with the read dynamic segment and dynamic
/// string table into the typed hardening audit.
///
/// An unreadable dynamic section leaves RELRO coverage unknown; a stack
/// canary that the dynamic symbols do not name stays unknown.
#[must_use]
pub fn resolve_compiler_hardening(
    layout: &ElfHardeningLayout,
    dynamic: Option<&[u8]>,
    dynstr: Option<&[u8]>,
) -> CompilerHardeningAudit {
    let parsed_dynamic = dynamic.map(|bytes| parse_elf_dynamic_section(bytes, &layout.load_ranges));
    let relro = if layout.relro_present {
        parsed_dynamic.map(|section| {
            if section.bind_now {
                RelroProtection::Full
            } else {
                RelroProtection::Partial
            }
        })
    } else {
        Some(RelroProtection::Absent)
    };
    let stack_canary = dynstr
        .filter(|bytes| parse_elf_has_stack_canary(bytes))
        .map(|_| true);
    CompilerHardeningAudit {
        pie: Some(layout.pie),
        nx_stack: layout.nx_stack,
        relro,
        stack_canary,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IsolationKind {
    Docker,
    Podman,
    Kubernetes,
    Lxc,
    SystemdNspawn,
    Flatpak,
    Snap,
    Wsl,
    OtherContainer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProcessIsolation {
    pub state: DeviceState,
    pub kind: Option<IsolationKind>,
    pub container_id: Option<String>,
    pub sandboxed: Option<bool>,
    /// Linux seccomp mode: 0 disabled, 1 strict, 2 filtered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seccomp_mode: Option<u8>,
    /// Linux `NoNewPrivs` hardening bit, when exposed by procfs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_new_privs: Option<bool>,
    /// Whether this process is a Linux child subreaper. Linux exposes this
    /// prctl flag only to the calling process; other PIDs remain `None`
    /// instead of being inferred from namespace shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_subreaper: Option<bool>,
    /// AppArmor profile or SELinux context from `/proc/<pid>/attr/current`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security_profile: Option<String>,
    /// System Yama ptrace scope, when the host kernel exposes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yama_ptrace_scope: Option<u8>,
    /// Resolved tracing capability gate over the observed BPF, perf-event,
    /// and ptrace lanes. `None` when the provider did not expose enough
    /// kernel facts to evaluate any lane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracing_gate: Option<TracingCapabilityGate>,
    /// Linux capability masks, when `/proc/<pid>/status` exposes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<ProcessCapabilities>,
    /// Seven Linux namespace inode comparisons against host PID 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespaces: Option<LinuxNamespaceAudit>,
    /// Linux mount-namespace root boundary resolved from `/proc/<pid>/root`,
    /// `/proc/<pid>/ns/mnt`, and both processes' root `mountinfo` entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mount_root: Option<MountNamespaceRoot>,
    /// Compiler hardening mitigations decoded from the executable's ELF
    /// headers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardening: Option<CompilerHardeningAudit>,
    /// Host UID mapped to container UID 0, when the provider can read
    /// `uid_map` and the first mapping starts at namespace UID 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_uid_host: Option<u32>,
    /// Whether the process namespace's `/` mount is explicitly read-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rootfs_read_only: Option<bool>,
    /// Snap confinement mode or an equivalent provider-reported sandbox mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox_confinement: Option<String>,
    /// Bounded Flatpak/shared-sandbox permission declarations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sandbox_permissions: Vec<String>,
}

impl ProcessIsolation {
    /// Return `true` only when the provider proves the conjunction that makes
    /// a container escape warning actionable: isolated namespaces, a critical
    /// effective capability set, and a writable root filesystem. Unknown
    /// facets stay unknown and therefore cannot manufacture a warning.
    #[must_use]
    pub fn has_privilege_escape_risk(&self) -> bool {
        self.namespaces
            .as_ref()
            .is_some_and(super::namespaces::LinuxNamespaceAudit::is_container_like)
            && self.capabilities.as_ref().is_some_and(|capabilities| {
                capabilities.risk_level() == super::capabilities::CapabilityRiskLevel::Critical
            })
            && self.rootfs_read_only == Some(false)
    }
}
