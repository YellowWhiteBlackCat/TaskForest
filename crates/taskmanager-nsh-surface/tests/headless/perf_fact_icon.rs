// test-intent: behavior
//! The performance fact registry owns the semantic glyph AND the scan tone
//! of every reading. These tests prove the registry resolves both from the
//! fact's stable key, and that a row carries them as typed data instead of
//! letting a renderer re-derive either.

use taskmanager_shell::viewmodel::StatGroup;
use taskmanager_ui_contract::{FactTone, IconId};

use super::{fact_icon, fact_row, pair_row, spec_row};

#[test]
fn a_live_reading_carries_the_glyph_its_fact_key_declares() {
    let row = fact_row("common.temperature", "温度", Some("54 °C".to_owned()));
    assert_eq!(row.icon(), Some(IconId::Alert));
}

#[test]
fn a_reading_carries_the_scan_tone_of_its_device_family() {
    let memory = fact_row("common.memory", "内存", Some("39%".to_owned()));
    assert_eq!(memory.tone(), Some(FactTone::Memory));
    let disk = fact_row("disk.read", "读取", Some("84 MiB/s".to_owned()));
    assert_eq!(disk.tone(), Some(FactTone::Disk));
    let network = fact_row("net.rx_rate", "接收", Some("1 MiB/s".to_owned()));
    assert_eq!(network.tone(), Some(FactTone::Network));
}

#[test]
fn a_static_fact_carries_its_own_glyph() {
    let row = spec_row("common.driver", "驱动", Some("nvidia".to_owned()));
    assert_eq!(row.icon(), Some(IconId::Settings));
}

#[test]
fn a_pair_row_carries_its_glyph() {
    let row = pair_row("mem.used", "已用", Some("12.6 GiB".to_owned()));
    assert_eq!(row.icon(), Some(IconId::Memory));
}

#[test]
fn an_unknown_fact_carries_no_glyph_rather_than_a_borrowed_one() {
    let row = fact_row("audit.some_note", "审计", Some("ok".to_owned()));
    assert_eq!(row.icon(), None);
    assert_eq!(row.tone(), None);
}

#[test]
fn a_row_without_a_glyph_still_carries_its_label_and_value() {
    let row = fact_row("audit.some_note", "审计", Some("ok".to_owned()));
    assert_eq!(row.label(), "审计");
    assert_eq!(row.value(), Some("ok"));
}

#[test]
fn an_uncollected_fact_keeps_its_row_and_its_glyph() {
    let row = fact_row("common.temperature", "温度", None);
    assert_eq!(row.icon(), Some(IconId::Alert));
    assert_eq!(row.value(), None);
}

#[test]
fn the_registry_separates_the_device_families_by_shape() {
    assert_eq!(
        fact_icon("common.utilization"),
        Some((IconId::Performance, FactTone::Load))
    );
    assert_eq!(
        fact_icon("common.speed"),
        Some((IconId::Cpu, FactTone::Cpu))
    );
    assert_eq!(
        fact_icon("common.memory"),
        Some((IconId::Memory, FactTone::Memory))
    );
    assert_eq!(fact_icon("disk.read"), Some((IconId::Disk, FactTone::Disk)));
    assert_eq!(
        fact_icon("net.rx_rate"),
        Some((IconId::Network, FactTone::Network))
    );
    assert_eq!(fact_icon("common.gpu"), Some((IconId::Gpu, FactTone::Gpu)));
}

#[test]
fn the_registry_leaves_a_fact_it_does_not_know_plain() {
    assert_eq!(fact_icon("audit.some_note"), None);
}

#[test]
fn a_spec_fact_and_a_live_fact_keep_their_own_section() {
    let live = fact_row("common.utilization", "使用率", Some("37%".to_owned()));
    let spec = spec_row("disk.capacity", "容量", Some("2000 GiB".to_owned()));
    assert_eq!(live.group(), StatGroup::Live);
    assert_eq!(spec.group(), StatGroup::Spec);
}
