use crate::core::process_telemetry::{
    MAX_MEMORY_PROBE_STRINGS, MemorySignatureKind, detect_memory_signatures,
    extract_printable_strings,
};

#[test]
fn extracts_printable_strings_with_absolute_addresses() {
    let bytes = b"\x00\x01taskforest\x00ok\x00config.toml\xff";
    let strings = extract_printable_strings(0x1000, bytes, 12);
    assert_eq!(strings.len(), 2);
    assert_eq!(strings[0].address, 0x1002);
    assert_eq!(strings[0].value, "taskforest");
    assert_eq!(strings[1].address, 0x1010);
    assert_eq!(strings[1].value, "config.toml");
}

#[test]
fn short_runs_are_ignored_and_strings_are_bounded() {
    let bytes = b"abc\x00abcd\x00abcdef\x00abcdefgh";
    let strings = extract_printable_strings(0, bytes, 2);
    assert_eq!(strings.len(), 2);
    assert_eq!(strings[0].value, "abcd");
    assert_eq!(strings[1].value, "abcdef");
    assert_eq!(
        extract_printable_strings(0, b"abc\x00xy\x00", MAX_MEMORY_PROBE_STRINGS),
        Vec::new()
    );
}

#[test]
fn detects_elf_pe_macho_and_shebang_signatures() {
    let elf = [0x7f, b'E', b'L', b'F', 0, 0];
    assert_eq!(
        detect_memory_signatures(0x2000, &elf, 4)
            .into_iter()
            .next()
            .map(|m| (m.address, m.kind)),
        Some((0x2000, MemorySignatureKind::Elf))
    );
    let mut pe = vec![0u8; 0x80];
    pe[..2].copy_from_slice(b"MZ");
    pe[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
    pe[0x40..0x44].copy_from_slice(b"PE\0\0");
    assert_eq!(
        detect_memory_signatures(0, &pe, 4)
            .into_iter()
            .next()
            .map(|m| m.kind),
        Some(MemorySignatureKind::Pe)
    );
    let macho = [0xcf, 0xfa, 0xed, 0xfe];
    assert_eq!(
        detect_memory_signatures(0, &macho, 4)
            .into_iter()
            .next()
            .map(|m| m.kind),
        Some(MemorySignatureKind::MachO)
    );
    let script = b"#!/bin/sh\n";
    assert_eq!(
        detect_memory_signatures(0x40, script, 4)
            .into_iter()
            .next()
            .map(|m| (m.address, m.kind)),
        Some((0x40, MemorySignatureKind::Script))
    );
}

#[test]
fn signature_detection_is_bounded_and_ignores_non_pe_mz_text() {
    let text = b"MZ is not a PE header inside text\n";
    assert!(detect_memory_signatures(0, text, 4).is_empty());
    let repeated = [
        0x7f, b'E', b'L', b'F', 0x7f, b'E', b'L', b'F', 0x7f, b'E', b'L', b'F',
    ];
    assert_eq!(detect_memory_signatures(0, &repeated, 2).len(), 2);
}
