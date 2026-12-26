//! ELF-parser and thread-telemetry boundary tests, mounted under
//! `core::process_telemetry`. Split from the generic process-telemetry
//! integration file to keep each test file within the line-budget guard.

use super::*;

/// The ELF parser bounds the sections it will describe: the dynamic section
/// and the string table are clamped to a fixed budget, so a hostile or
/// corrupt header can never make the parser report a multi-gigabyte range.
///
/// The clamps are part of the contract, so the boundary values are asserted
/// exactly: an oversized declaration is clamped, and an ordinary one is not.

#[test]
fn elf_section_sizes_are_clamped_to_the_parser_budget() {
    use crate::{parse_elf_dynamic_section, parse_elf_hardening_layout};

    let mut header = vec![0u8; 64];
    header[..4].copy_from_slice(b"\x7fELF");
    header[4] = 2; // ELFCLASS64
    header[5] = 1; // ELFDATA2LSB
    header[16..18].copy_from_slice(&3_u16.to_le_bytes()); // ET_DYN
    header[54..56].copy_from_slice(&56_u16.to_le_bytes());
    header[56..58].copy_from_slice(&2_u16.to_le_bytes());
    let mut phdrs = vec![0u8; 2 * 56];
    let set_phdr = |phdrs: &mut [u8],
                    index: usize,
                    p_type: u32,
                    flags: u32,
                    offset: u64,
                    vaddr: u64,
                    filesz: u64| {
        let base = index * 56;
        phdrs[base..base + 4].copy_from_slice(&p_type.to_le_bytes());
        phdrs[base + 4..base + 8].copy_from_slice(&flags.to_le_bytes());
        phdrs[base + 8..base + 16].copy_from_slice(&offset.to_le_bytes());
        phdrs[base + 16..base + 24].copy_from_slice(&vaddr.to_le_bytes());
        phdrs[base + 32..base + 40].copy_from_slice(&filesz.to_le_bytes());
        phdrs[base + 40..base + 48].copy_from_slice(&filesz.to_le_bytes());
    };
    set_phdr(&mut phdrs, 0, 1, 4, 0x100, 0x400000, 0x1_000_000); // PT_LOAD
    // An absurd PT_DYNAMIC size: the parser must clamp it, not believe it.
    set_phdr(&mut phdrs, 1, 2, 6, 0x100, 0x400100, u64::MAX); // PT_DYNAMIC

    let layout = parse_elf_hardening_layout(&header, &phdrs).expect("layout parses");
    // The dynamic section's declared size is clamped to the parser's budget.
    let dynamic = layout.dynamic.expect("a PT_DYNAMIC segment is reported");
    assert_eq!(
        dynamic.size,
        1024 * 1024,
        "an oversized dynamic section must be clamped to the budget"
    );

    // A string table larger than its load segment is clamped to what the
    // segment actually offers.
    let mut dynamic_bytes = vec![0u8; 64];
    for (index, (tag, value)) in [(5_i64, 0x400100_u64), (10, 32), (0, 0)]
        .into_iter()
        .enumerate()
    {
        let base = index * 16;
        dynamic_bytes[base..base + 8].copy_from_slice(&tag.to_le_bytes());
        dynamic_bytes[base + 8..base + 16].copy_from_slice(&value.to_le_bytes());
    }
    let section = parse_elf_dynamic_section(&dynamic_bytes, &layout.load_ranges);
    assert_eq!(
        section.strtab,
        Some(crate::ElfFileRange {
            offset: 0x200,
            size: 32
        }),
        "an ordinary string table is reported unchanged"
    );
}

/// The ELF header is validated on FOUR independent facts — the magic, the
/// class, the endianness, and the header length. Each one alone must reject
/// the image: accepting a 32-bit or big-endian header would misread every
/// offset in the file.
#[test]
fn elf_header_validation_rejects_each_wrong_fact_independently() {
    use crate::parse_elf_hardening_layout;

    let mut header = vec![0u8; 64];
    header[..4].copy_from_slice(b"\x7fELF");
    header[4] = 2; // ELFCLASS64
    header[5] = 1; // ELFDATA2LSB
    header[16..18].copy_from_slice(&3_u16.to_le_bytes()); // ET_DYN
    header[54..56].copy_from_slice(&56_u16.to_le_bytes());
    header[56..58].copy_from_slice(&1_u16.to_le_bytes());
    let phdrs = vec![0u8; 56];

    // The baseline parses, so every rejection below is caused by exactly the
    // one fact that was changed.
    assert!(
        parse_elf_hardening_layout(&header, &phdrs).is_some(),
        "the baseline ELF header must parse"
    );

    // A wrong magic.
    let mut wrong_magic = header.clone();
    wrong_magic[0] = b'X';
    assert_eq!(parse_elf_hardening_layout(&wrong_magic, &phdrs), None);

    // A 32-bit class.
    let mut wrong_class = header.clone();
    wrong_class[4] = 1; // ELFCLASS32
    assert_eq!(parse_elf_hardening_layout(&wrong_class, &phdrs), None);

    // A big-endian encoding.
    let mut wrong_endian = header.clone();
    wrong_endian[5] = 2; // ELFDATA2MSB
    assert_eq!(parse_elf_hardening_layout(&wrong_endian, &phdrs), None);

    // A header that is too short to carry the ELF64 fixed fields.
    assert_eq!(
        parse_elf_hardening_layout(&header[..63], &phdrs),
        None,
        "a truncated header must be rejected"
    );
}

/// The program-header table is bounded on three independent facts: the entry
/// size must be a real ELF64 size, the entry count must be non-zero and
/// within the cap, and the supplied bytes must actually cover the table.
///
/// Each bound rejects the image on its own.
#[test]
fn elf_program_header_table_bounds_are_enforced_independently() {
    use crate::parse_elf_hardening_layout;

    let mut header = vec![0u8; 64];
    header[..4].copy_from_slice(b"\x7fELF");
    header[4] = 2; // ELFCLASS64
    header[5] = 1; // ELFDATA2LSB
    header[16..18].copy_from_slice(&3_u16.to_le_bytes()); // ET_DYN
    header[54..56].copy_from_slice(&56_u16.to_le_bytes());
    header[56..58].copy_from_slice(&1_u16.to_le_bytes());
    let phdrs = vec![0u8; 56];

    // A zero program-header count is not a table.
    let mut no_entries = header.clone();
    no_entries[56..58].copy_from_slice(&0_u16.to_le_bytes());
    assert_eq!(parse_elf_hardening_layout(&no_entries, &phdrs), None);

    // An entry size that is not a plausible ELF64 program-header size.
    let mut bad_entry_size = header.clone();
    bad_entry_size[54..56].copy_from_slice(&8_u16.to_le_bytes());
    assert_eq!(parse_elf_hardening_layout(&bad_entry_size, &phdrs), None);

    // An entry count beyond the parser's cap (4096 entries).
    let mut too_many = header.clone();
    too_many[56..58].copy_from_slice(&5_000_u16.to_le_bytes());
    assert_eq!(parse_elf_hardening_layout(&too_many, &phdrs), None);

    // The declared table is larger than the bytes actually supplied.
    let mut two_entries = header.clone();
    two_entries[56..58].copy_from_slice(&2_u16.to_le_bytes());
    assert_eq!(
        parse_elf_hardening_layout(&two_entries, &phdrs),
        None,
        "a truncated program-header table must be rejected"
    );
}

/// The ELF dynamic-section decoder reads every tag alternative in isolation.
///
/// Each `DT_*` tag and each `DF_*` flag bit is driven alone so that a mutation
/// of the tag match, the bit test, or the bound arithmetic is observable. The
/// string-table lookup is driven on both sides of every boundary the range
/// check uses, and the size guard is exercised at zero.

#[test]
fn elf_dynamic_section_reads_every_tag_and_flag_alternative() {
    use crate::{ElfFileRange, ElfLoadRange, parse_elf_dynamic_section};

    let entry = |tag: i64, value: u64| {
        let mut bytes = Vec::with_capacity(16);
        bytes.extend_from_slice(&tag.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
        bytes
    };
    fn concat(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        for entry in entries {
            out.extend_from_slice(entry);
        }
        out
    }
    let load = ElfLoadRange {
        offset: 0x1_000,
        vaddr: 0x400_000,
        size: 0x2_000,
    };

    // DT_FLAGS with DF_BIND_NOW alone sets bind_now.
    let section = parse_elf_dynamic_section(&concat(&[entry(30, 0x8), entry(0, 0)]), &[load]);
    assert!(
        section.bind_now,
        "DT_FLAGS|DF_BIND_NOW must request immediate binding"
    );

    // DT_FLAGS without the bit does NOT set bind_now.
    let section = parse_elf_dynamic_section(&concat(&[entry(30, 0x1), entry(0, 0)]), &[load]);
    assert!(
        !section.bind_now,
        "DT_FLAGS without DF_BIND_NOW must not bind now"
    );

    // DT_FLAGS_1 with DF_1_NOW alone sets bind_now.
    let section =
        parse_elf_dynamic_section(&concat(&[entry(0x6fff_fffb, 0x1), entry(0, 0)]), &[load]);
    assert!(
        section.bind_now,
        "DT_FLAGS_1|DF_1_NOW must request immediate binding"
    );

    // DT_FLAGS_1 without the bit does NOT set bind_now.
    let section =
        parse_elf_dynamic_section(&concat(&[entry(0x6fff_fffb, 0x2), entry(0, 0)]), &[load]);
    assert!(
        !section.bind_now,
        "DT_FLAGS_1 without DF_1_NOW must not bind now"
    );

    // DT_BIND_NOW alone sets bind_now.
    let section = parse_elf_dynamic_section(&concat(&[entry(24, 0), entry(0, 0)]), &[load]);
    assert!(
        section.bind_now,
        "DT_BIND_NOW alone must request immediate binding"
    );

    // The string-table guard: size zero yields no range, regardless of vaddr.
    let section = parse_elf_dynamic_section(
        &concat(&[entry(5, load.vaddr), entry(10, 0), entry(0, 0)]),
        &[load],
    );
    assert_eq!(
        section.strtab, None,
        "a zero-size string table is not a range"
    );

    // vaddr inside the load range, within its available bytes.
    let section = parse_elf_dynamic_section(
        &concat(&[entry(5, load.vaddr + 0x100), entry(10, 0x200), entry(0, 0)]),
        &[load],
    );
    assert_eq!(
        section.strtab,
        Some(ElfFileRange {
            offset: load.offset + 0x100,
            size: 0x200
        })
    );

    // vaddr below the range yields no range.
    let section = parse_elf_dynamic_section(
        &concat(&[entry(5, load.vaddr - 1), entry(10, 0x10), entry(0, 0)]),
        &[load],
    );
    assert_eq!(
        section.strtab, None,
        "a vaddr below the range is not a range"
    );

    // vaddr at the range end yields no range (the `>=` boundary is inclusive
    // of the end, so an exact end match is excluded).
    let section = parse_elf_dynamic_section(
        &concat(&[
            entry(5, load.vaddr + load.size),
            entry(10, 0x10),
            entry(0, 0),
        ]),
        &[load],
    );
    assert_eq!(
        section.strtab, None,
        "a vaddr at the range end is not inside"
    );

    // vaddr one below the range end IS inside: available = size - delta > 0.
    let section = parse_elf_dynamic_section(
        &concat(&[
            entry(5, load.vaddr + load.size - 1),
            entry(10, 1),
            entry(0, 0),
        ]),
        &[load],
    );
    assert_eq!(
        section.strtab,
        Some(ElfFileRange {
            offset: load.offset + load.size - 1,
            size: 1
        }),
        "a vaddr one below the range end is inside with one available byte"
    );

    // A string table larger than the segment remainder is clamped to what the
    // segment actually offers (available = size - delta, not size).
    let section = parse_elf_dynamic_section(
        &concat(&[
            entry(5, load.vaddr + 0x100),
            entry(10, load.size - 0x100 + 1),
            entry(0, 0),
        ]),
        &[load],
    );
    assert_eq!(
        section.strtab,
        Some(ElfFileRange {
            offset: load.offset + 0x100,
            size: load.size - 0x100
        }),
        "an oversized string table is clamped to the segment remainder"
    );

    // A DT_NULL terminator stops the scan, so tags after it are ignored.
    let section = parse_elf_dynamic_section(
        &concat(&[entry(24, 0), entry(0, 0), entry(5, 0), entry(10, 0)]),
        &[load],
    );
    assert!(
        section.bind_now,
        "DT_BIND_NOW before the terminator is read"
    );
    assert_eq!(section.strtab, None, "tags after DT_NULL are not read");
}

/// The context-switch trigger census counts EACH trigger kind independently:
/// a census whose `meaningful` chain is `a || b || ...` must stay meaningful
/// when exactly ONE kind is observed, and must not be reported when none is.
#[test]
fn context_switch_trigger_census_is_meaningful_for_each_kind_alone() {
    use crate::{ThreadWaitKind, context_switch_trigger_census};
    let thread = |tid: u32,
                  wait_kind: Option<ThreadWaitKind>,
                  voluntary: Option<u64>,
                  involuntary: Option<u64>| ProcessThreadInfo {
        tid,
        comm: format!("t{tid}"),
        state: ThreadState::Sleep,
        cpu_time_secs: None,
        cpu_percent: None,
        wchan: None,
        run_queue_wait_ns: None,
        wait_kind,
        voluntary_context_switches: voluntary,
        involuntary_context_switches: involuntary,
        nice: None,
        cpu_affinity: None,
        futex_wait: None,
    };

    // Only a voluntary counter observed.
    let only_voluntary = context_switch_trigger_census(&[thread(1, None, Some(10), None)]);
    assert!(
        only_voluntary.is_some(),
        "a voluntary counter alone is meaningful"
    );
    assert_eq!(only_voluntary.unwrap().voluntary_total, 10);

    // Only an involuntary counter observed.
    let only_involuntary = context_switch_trigger_census(&[thread(1, None, None, Some(3))]);
    assert!(
        only_involuntary.is_some(),
        "an involuntary counter alone is meaningful"
    );
    assert_eq!(only_involuntary.unwrap().preempted, 1);

    // Only a lock wait observed.
    let only_lock =
        context_switch_trigger_census(&[thread(1, Some(ThreadWaitKind::KernelLock), None, None)]);
    assert!(only_lock.is_some(), "a lock wait alone is meaningful");
    assert_eq!(only_lock.unwrap().lock_waits, 1);

    // Only an I/O sleep observed.
    let only_io = context_switch_trigger_census(&[thread(
        1,
        Some(ThreadWaitKind::UninterruptibleIo),
        None,
        None,
    )]);
    assert!(only_io.is_some(), "an I/O sleep alone is meaningful");
    assert_eq!(only_io.unwrap().io_sleeps, 1);

    // A thread with involuntary == 0 is not preempted (the `> 0` boundary).
    let not_preempted = context_switch_trigger_census(&[thread(1, None, Some(5), Some(0))]);
    assert!(not_preempted.is_some());
    assert_eq!(not_preempted.unwrap().preempted, 0);

    // An involuntary counter of exactly 1 IS preempted (the `> 0` boundary).
    let one_involuntary = context_switch_trigger_census(&[thread(1, None, None, Some(1))]);
    assert_eq!(one_involuntary.unwrap().preempted, 1);

    // A thread with no observed trigger of any kind contributes nothing.
    assert_eq!(
        context_switch_trigger_census(&[thread(1, None, None, None)]),
        None
    );
}

/// `thread_cpu_slices` drops non-finite and negative rates: a finite-negative
/// sample must not enter the total, and a non-finite sample must not be
/// treated as a zero share.
#[test]
fn thread_cpu_slices_discard_non_finite_and_negative_rates() {
    use crate::thread_cpu_slices;
    let thread = |tid: u32, cpu_percent: Option<f32>| ProcessThreadInfo {
        tid,
        comm: format!("t{tid}"),
        state: ThreadState::Sleep,
        cpu_time_secs: None,
        cpu_percent,
        wchan: None,
        run_queue_wait_ns: None,
        wait_kind: None,
        voluntary_context_switches: None,
        involuntary_context_switches: None,
        nice: None,
        cpu_affinity: None,
        futex_wait: None,
    };

    // A finite-negative rate is excluded from the total; the surviving thread
    // gets the full share.
    let slices = thread_cpu_slices(&[thread(1, Some(10.0)), thread(2, Some(-5.0))]);
    assert_eq!(slices.len(), 1);
    assert_eq!(slices[0].tid, 1);
    assert_eq!(slices[0].share_percent, 100.0);

    // A NaN rate is excluded; it must not be treated as a zero share.
    let slices = thread_cpu_slices(&[thread(1, Some(20.0)), thread(2, Some(f32::NAN))]);
    assert_eq!(slices.len(), 1);
    assert_eq!(slices[0].tid, 1);

    // An infinite rate is excluded.
    let slices = thread_cpu_slices(&[thread(1, Some(30.0)), thread(2, Some(f32::INFINITY))]);
    assert_eq!(slices.len(), 1);
    assert_eq!(slices[0].tid, 1);

    // Only discarded rates: no slices at all, never a fabricated zero.
    assert!(thread_cpu_slices(&[thread(1, Some(-1.0)), thread(2, Some(f32::NAN))]).is_empty());
}

/// `process_wakeup_frequency` drops non-finite and negative rates and reports
/// a real observed zero only when something was actually sampled.
#[test]
fn process_wakeup_frequency_discards_non_finite_and_negative_rates() {
    use crate::process_wakeup_frequency;
    let freq = process_wakeup_frequency(&[1.0, -5.0], None);
    assert_eq!(freq.unwrap().wakeups_per_second, Some(1.0));
    assert_eq!(freq.unwrap().sampled_threads, 1);

    let only_negative = process_wakeup_frequency(&[-1.0, -2.0], None);
    assert_eq!(
        only_negative, None,
        "only discarded rates with no timer yields no fact"
    );

    let nan = process_wakeup_frequency(&[f32::NAN], None);
    assert_eq!(nan, None, "a non-finite rate alone yields no fact");

    // Nothing observed at all yields no fact, never a fabricated zero.
    assert_eq!(process_wakeup_frequency(&[], None), None);

    // A real observed zero with a sample count is reported.
    let zero = process_wakeup_frequency(&[0.0], None);
    assert_eq!(zero.unwrap().wakeups_per_second, Some(0.0));
    assert_eq!(zero.unwrap().sampled_threads, 1);

    // An active timer count alone is observed even without a rate.
    let timer = process_wakeup_frequency(&[], Some(3));
    assert_eq!(timer.unwrap().wakeups_per_second, None);
    assert_eq!(timer.unwrap().active_timers, Some(3));
}

/// `CpuAffinityList::parse` accepts a single-core range (`end == start`) and a
/// span of exactly the maximum, and rejects a span beyond it — each boundary
/// of the `end < start || span > MAX` guard is exercised alone.
#[test]
fn cpu_affinity_parse_boundaries_are_enforced_independently() {
    use crate::CpuAffinityList;

    // `end == start` is a valid single-core range, not a reversed one.
    let single = CpuAffinityList::parse("5-5").expect("a single-core range parses");
    assert_eq!(single.cores, vec![5]);
    assert_eq!(single.range_text(), "5");

    // A span of exactly 4095 is the maximum accepted span.
    let max_span = CpuAffinityList::parse("0-4095").expect("the maximum span parses");
    assert_eq!(max_span.cores.len(), 4096);

    // A span beyond the maximum is rejected, not expanded unbounded.
    assert_eq!(CpuAffinityList::parse("0-4096"), None);
    assert_eq!(CpuAffinityList::parse("1-5000"), None);
}

/// `FutexWaitParameters` predicates test their flag bits against a zero
/// operation, where `&` and `^`/`|` differ — an op with no flag bits must
/// report none of them set.
#[test]
fn futex_wait_parameters_predicates_are_false_without_their_flag_bits() {
    use crate::FutexWaitParameters;
    let plain = FutexWaitParameters {
        uaddr: 0x1000,
        op: 0,
        value: 0,
    };
    assert!(
        !plain.is_private(),
        "an op with no private bit is not private"
    );
    assert!(
        !plain.is_clock_realtime(),
        "an op with no clock bit is not clock-realtime"
    );
    // op 0 masks to 0, which equals FUTEX_WAIT_OP: it IS a wait.
    assert!(plain.is_wait(), "op 0 masks to FUTEX_WAIT_OP");

    let only_private = FutexWaitParameters {
        uaddr: 0x1000,
        op: 0x80,
        value: 0,
    };
    assert!(only_private.is_private());
    assert!(!only_private.is_clock_realtime());

    let only_clock = FutexWaitParameters {
        uaddr: 0x1000,
        op: 0x100,
        value: 0,
    };
    assert!(!only_clock.is_private());
    assert!(only_clock.is_clock_realtime());

    // FUTEX_WAIT_BITSET (9) with no flags still masks to a wait operation.
    let bitset = FutexWaitParameters {
        uaddr: 0x1000,
        op: 9,
        value: 0,
    };
    assert!(bitset.is_wait());
}

#[test]
fn elf_pt_tls_parser_reads_static_block_sizing() {
    use crate::parse_elf_pt_tls;
    // Minimal ELF64 little-endian header + one 56-byte program header at
    // offset 64 with p_type = PT_TLS (7).
    let mut header = vec![0u8; 64];
    header[..4].copy_from_slice(b"\x7fELF");
    header[4] = 2; // ELFCLASS64
    header[5] = 1; // ELFDATA2LSB
    header[32..40].copy_from_slice(&64_u64.to_le_bytes()); // e_phoff
    header[54..56].copy_from_slice(&56_u16.to_le_bytes()); // e_phentsize
    header[56..58].copy_from_slice(&1_u16.to_le_bytes()); // e_phnum
    let mut phdr = vec![0u8; 56];
    phdr[0..4].copy_from_slice(&7_u32.to_le_bytes()); // PT_TLS
    phdr[32..40].copy_from_slice(&8_u64.to_le_bytes()); // p_filesz
    phdr[40..48].copy_from_slice(&25_u64.to_le_bytes()); // p_memsz
    phdr[48..56].copy_from_slice(&8_u64.to_le_bytes()); // p_align
    let sizing = parse_elf_pt_tls(&header, &phdr).expect("PT_TLS parses");
    assert_eq!(sizing.static_block_bytes, Some(25));
    assert_eq!(sizing.initialized_bytes, Some(8));
    assert_eq!(sizing.align_bytes, Some(8));

    // A program-header table without PT_TLS yields no sizing.
    let mut plain = vec![0u8; 56];
    plain[0..4].copy_from_slice(&1_u32.to_le_bytes()); // PT_LOAD
    assert_eq!(parse_elf_pt_tls(&header, &plain), None);
    // Non-ELF / big-endian / truncated inputs stay absent.
    assert_eq!(parse_elf_pt_tls(b"not-an-elf", &phdr), None);
    let mut be = header.clone();
    be[5] = 2; // ELFDATA2MSB
    assert_eq!(parse_elf_pt_tls(&be, &phdr), None);
    assert_eq!(parse_elf_pt_tls(&header, &phdr[..10]), None);
}

#[test]
fn elf_hardening_parser_decodes_mitigations_and_absent_facts() {
    use crate::{
        CompilerHardeningAudit, RelroProtection, parse_elf_dynamic_section,
        parse_elf_hardening_layout, resolve_compiler_hardening,
    };
    let mut header = vec![0u8; 64];
    header[..4].copy_from_slice(b"\x7fELF");
    header[4] = 2; // ELFCLASS64
    header[5] = 1; // ELFDATA2LSB
    header[16..18].copy_from_slice(&3_u16.to_le_bytes()); // ET_DYN
    header[54..56].copy_from_slice(&56_u16.to_le_bytes());
    header[56..58].copy_from_slice(&4_u16.to_le_bytes());
    let mut phdrs = vec![0u8; 4 * 56];
    let set_phdr = |phdrs: &mut [u8],
                    index: usize,
                    p_type: u32,
                    flags: u32,
                    offset: u64,
                    vaddr: u64,
                    filesz: u64| {
        let base = index * 56;
        phdrs[base..base + 4].copy_from_slice(&p_type.to_le_bytes());
        phdrs[base + 4..base + 8].copy_from_slice(&flags.to_le_bytes());
        phdrs[base + 8..base + 16].copy_from_slice(&offset.to_le_bytes());
        phdrs[base + 16..base + 24].copy_from_slice(&vaddr.to_le_bytes());
        phdrs[base + 32..base + 40].copy_from_slice(&filesz.to_le_bytes());
        phdrs[base + 40..base + 48].copy_from_slice(&filesz.to_le_bytes());
    };
    set_phdr(&mut phdrs, 0, 1, 4, 0x100, 0x400000, 0x120); // PT_LOAD
    set_phdr(&mut phdrs, 1, 2, 6, 0x100, 0x400100, 64); // PT_DYNAMIC
    set_phdr(&mut phdrs, 2, 0x6474_e551, 6, 0, 0, 0); // GNU_STACK RW
    set_phdr(&mut phdrs, 3, 0x6474_e552, 4, 0x100, 0x400100, 0x40); // GNU_RELRO
    let layout = parse_elf_hardening_layout(&header, &phdrs).expect("layout parses");
    assert!(layout.pie);
    assert_eq!(layout.nx_stack, Some(true));
    assert!(layout.relro_present);
    let mut dynamic = vec![0u8; 64];
    for (index, (tag, value)) in [(5_i64, 0x400100_u64), (10, 32), (24, 0), (0, 0)]
        .into_iter()
        .enumerate()
    {
        let base = index * 16;
        dynamic[base..base + 8].copy_from_slice(&tag.to_le_bytes());
        dynamic[base + 8..base + 16].copy_from_slice(&value.to_le_bytes());
    }
    let section = parse_elf_dynamic_section(&dynamic, &layout.load_ranges);
    assert!(section.bind_now, "DT_BIND_NOW requests full RELRO");
    assert_eq!(
        section.strtab,
        Some(crate::ElfFileRange {
            offset: 0x200,
            size: 32
        })
    );
    let audit = resolve_compiler_hardening(&layout, Some(&dynamic), Some(b"\0__stack_chk_fail\0"));
    assert_eq!(
        audit,
        CompilerHardeningAudit {
            pie: Some(true),
            nx_stack: Some(true),
            relro: Some(RelroProtection::Full),
            stack_canary: Some(true),
        }
    );

    // A dynamic section without BIND_NOW is partial RELRO, and an absent
    // canary symbol stays unproven rather than claiming no canary.
    let mut lazy = dynamic.clone();
    lazy[32..48].fill(0); // replace DT_BIND_NOW with DT_NULL terminator
    let partial = resolve_compiler_hardening(&layout, Some(&lazy), Some(b"\0__libc_start\0"));
    assert_eq!(partial.relro, Some(RelroProtection::Partial));
    assert_eq!(partial.stack_canary, None);

    // Unreadable dynamic data leaves RELRO and canary unknown.
    let unknown = resolve_compiler_hardening(&layout, None, None);
    assert_eq!(unknown.relro, None);
    assert_eq!(unknown.stack_canary, None);

    // Executable stack, non-PIE, and absent RELRO are confirmed negatives.
    set_phdr(&mut phdrs, 2, 0x6474_e551, 7, 0, 0, 0); // GNU_STACK RWX
    set_phdr(&mut phdrs, 3, 0, 0, 0, 0, 0); // no GNU_RELRO
    let mut nonpie = header.clone();
    nonpie[16..18].copy_from_slice(&2_u16.to_le_bytes()); // ET_EXEC
    let plain = parse_elf_hardening_layout(&nonpie, &phdrs).expect("layout parses");
    assert!(!plain.pie);
    assert_eq!(plain.nx_stack, Some(false));
    assert!(!plain.relro_present);
    let absent = resolve_compiler_hardening(&plain, Some(&dynamic), None);
    assert_eq!(absent.relro, Some(RelroProtection::Absent));

    // Malformed headers or truncated tables yield no layout.
    assert_eq!(parse_elf_hardening_layout(b"not-an-elf", &phdrs), None);
    assert_eq!(parse_elf_hardening_layout(&header, &phdrs[..56]), None);
    let mut big_endian = header.clone();
    big_endian[5] = 2;
    assert_eq!(parse_elf_hardening_layout(&big_endian, &phdrs), None);
}
