//! test-intent: behavior
//! Pure terminal interaction gates and preset/detail geometry budgets.

use crate::root::details::{clip, pad_to, sidebar_width};
use crate::root::layout::{LayoutPreset, detail_columns, gate_live, resume_live};
use taskmanager_application::CommandId;
use taskmanager_nsh_surface::ui::global::{GlobalHost, binding_declaration};
use taskmanager_ui_contract::Binding;

#[test]
fn layout_presets_cycle_in_a_fixed_order_and_keep_a_bounded_sidebar() {
    assert_eq!(LayoutPreset::default(), LayoutPreset::Balanced);
    assert_eq!(LayoutPreset::Balanced.next(), LayoutPreset::Detail);
    assert_eq!(LayoutPreset::Detail.next(), LayoutPreset::Compact);
    assert_eq!(LayoutPreset::Compact.next(), LayoutPreset::Balanced);
    assert!(!LayoutPreset::Balanced.shows_detail_sidebar());
    assert!(LayoutPreset::Detail.shows_detail_sidebar());
    assert!(LayoutPreset::Compact.compact_chrome());
    assert_eq!(sidebar_width(80), 24);
    assert_eq!(sidebar_width(160), 36);
    assert_eq!(detail_columns(80, 24), 24);
    assert_eq!(detail_columns(79, 24), 0);
    assert_eq!(detail_columns(160, 4), 0);
}

#[test]
fn paused_live_gate_keeps_only_the_newest_pending_frame() {
    let mut pending = None;
    assert_eq!(gate_live(true, 1, &mut pending), None);
    assert_eq!(pending, Some(1));
    assert_eq!(gate_live(true, 2, &mut pending), None);
    assert_eq!(pending, Some(2));
    assert_eq!(resume_live(&mut pending), Some(2));
    assert_eq!(pending, None);
    assert_eq!(gate_live(false, 3, &mut pending), Some(3));
    assert_eq!(pending, None);
}

#[test]
fn sidebar_cell_folding_never_overflows_the_reserved_width() {
    assert_eq!(clip("abcdef", 3), "abc");
    assert_eq!(clip("a\nb", 8), "a");
    assert_eq!(clip("中文", 3), "中");
    assert_eq!(pad_to("ab", 5), "ab   ");
    assert_eq!(pad_to("abcdef", 3), "abcdef");
}

#[test]
fn terminal_pause_command_is_declared_with_the_same_key_the_root_binds() {
    let declaration = binding_declaration(GlobalHost::Terminal);
    let entry = declaration
        .entries
        .iter()
        .find(|entry| entry.command == CommandId::TogglePause)
        .expect("TogglePause declaration");
    assert_eq!(entry.binding, Binding::Key("p"));
}
