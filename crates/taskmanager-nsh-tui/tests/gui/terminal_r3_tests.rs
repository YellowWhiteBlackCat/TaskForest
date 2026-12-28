//! test-intent: behavior
//! Mount the product root and drive NSH through the official cell backend.

use ratatui::crossterm::event::{KeyCode, KeyModifiers};
#[cfg(target_os = "linux")]
use taskforest_core::core::process::ProcessSignal;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::{AppAction, AppPage};
use taskmanager_nsh_surface::bridge::{
    ProcCopyField, ProcessAction, Session, SnapshotDiffAction, section_label_key,
};

use super::{Screen, inspector_routes::click_caption};

fn show_process_choice(screen: &mut Screen, action: ProcessAction) -> String {
    let mut session = Session::demo();
    session.navigate_process_tree("Home", 1);
    session.navigate_process_tree("ArrowDown", 1);
    let vm = session.view_model();
    let menu = vm.process_menu.as_ref().expect("explicit demo leaf menu");
    let index = menu
        .items
        .iter()
        .position(|item| item.action == action)
        .expect("action");
    screen.focus_demo_process();
    screen.key(KeyCode::F(9));
    screen.showing("← [1/");
    for _ in 0..index {
        screen.key(KeyCode::Right);
    }
    let entry = format!(
        "← [{}/{} {}",
        index + 1,
        menu.items.len(),
        t(action.i18n_key())
    );
    screen.showing(&entry)
}

#[test]
fn clipboard_writes_only_an_explicit_action_as_an_unconfirmed_request() {
    let mut screen = Screen::demo_with_clipboard(120, 20, true);
    let frame = show_process_choice(&mut screen, ProcessAction::Copy(ProcCopyField::Pid));
    assert!(frame.contains("Enter") && screen.osc52.is_empty());
    screen.key(KeyCode::Enter);
    let requested = t("proc.clipboard_requested").replace("{field}", t("proc.pid"));
    let finished = screen.showing(&requested);
    assert!(!finished.contains(t("hint.copied")));
    assert_eq!(screen.osc52, b"\x1b]52;c;NDIwMQ==\x1b\\");
    assert!(!screen.osc52.windows(4).any(|bytes| bytes == b"4201"));
}

#[test]
fn no_clipboard_host_writes_nothing_and_reports_failure_honestly() {
    let mut screen = Screen::demo(120, 20);
    let frame = show_process_choice(&mut screen, ProcessAction::Copy(ProcCopyField::Pid));
    assert!(frame.contains("Enter"));
    screen.key(KeyCode::Enter);
    let failure = t("proc.clipboard_failed").replace("{field}", t("proc.pid"));
    assert!(screen.showing(&failure).contains(&failure));
    assert!(screen.osc52.is_empty());
}

#[test]
fn terminal_settings_keep_native_tab_and_enter_when_narrow() {
    let mut screen = Screen::demo(52, 9);
    screen.showing("4201");
    screen.key(KeyCode::F(2));
    let zh = t("settings.lang_zh");
    let started = screen.showing(zh);
    assert!(started.contains(t("tab.settings")));
    assert!(!started.contains("4201"));
    for key in [KeyCode::Tab, KeyCode::Tab, KeyCode::Enter] {
        screen.key(key);
    }
    let option = format!("[{zh}]");
    let chosen = screen.showing(&option);
    assert!(chosen.contains(&option));
    screen.terminal.backend_mut().resize(40, 7);
    assert!(screen.showing(&option).contains(&option));
    screen.key(KeyCode::Esc);
    assert!(screen.showing("4201").contains("zed"));
}

#[test]
fn awaiting_affinity_shows_the_shared_editor_without_inventing_a_mask() {
    let mut screen = Screen::demo(90, 14);
    assert!(show_process_choice(&mut screen, ProcessAction::Affinity).contains("Enter"));
    screen.key(KeyCode::Enter);
    let waiting = screen.showing(t("dialog.cpu_affinity"));
    assert!(!waiting.contains(t("common.apply")));
    assert!(waiting.contains(t("common.close")));
    screen.key(KeyCode::Esc);
    assert!(screen.showing("4201").contains("zed"));
}

#[cfg(target_os = "linux")]
#[test]
fn a_posix_signal_menu_item_must_open_a_frozen_review_and_allows_cancel() {
    let mut screen = Screen::demo(100, 14);
    let menu = show_process_choice(&mut screen, ProcessAction::Signal(ProcessSignal::Hangup));
    assert!(!menu.contains(t("confirm.process_title")));
    screen.key(KeyCode::Enter);
    let review = screen.showing(t("confirm.process_title"));
    assert!(review.contains("zed") && review.contains("4201"));
    assert!(review.contains(t("proc.send_sighup")));
    let accept = format!("y {}", t("common.confirm"));
    assert!(review.contains(&accept));
    screen.key(KeyCode::Esc);
    let restored = screen.showing("Alt+");
    assert!(!restored.contains(&accept));
    assert!(restored.contains("4201"));
}

#[test]
fn the_initial_tree_has_a_disclosure_but_no_implicit_pid_target() {
    let mut screen = Screen::demo(84, 18);
    let tree = t("proc.mode_category_tree");
    let shown = screen.showing(tree);
    assert!(shown.lines().any(|line| line.starts_with("▸ ▾")) && shown.contains("zed"));
    screen.terminal.backend_mut().resize(43, 8);
    screen.key(KeyCode::Home);
    let branch = screen.until("selected expanded category", |frame, _| {
        frame.lines().any(|line| line.starts_with("▸ ▾"))
    });
    assert!(!branch.contains(&format!("F9 {}", t("common.actions"))));
    // A fabricated process target would make Enter hit an action instead.
    for key in [
        KeyCode::Delete,
        KeyCode::F(9),
        KeyCode::Char('m'),
        KeyCode::Enter,
    ] {
        screen.key(key);
    }
    let folded = screen.until("collapsed category remains the focus", |frame, _| {
        frame.lines().any(|line| line.starts_with("▸ ▸")) && !frame.contains("4201")
    });
    assert!(!folded.contains(t("proc.confirm_end_title")));
    // The focused row is a category, so the footer must not offer the F9
    // action review. Match the whole hint: the demo notice in the heading
    // also carries the localized word for "actions".
    assert!(!folded.contains(&format!("F9 {}", t("common.actions"))));
    screen.key(KeyCode::Right);
    screen.until("keyboard reopens the same category", |frame, _| {
        frame.lines().any(|line| line.starts_with("▸ ▾")) && frame.contains("4201")
    });
    screen.focus_demo_process();
    let confirm = format!("y {}", t("common.confirm"));
    screen.key(KeyCode::Delete);
    let review = screen.showing(&confirm);
    assert!(review.contains("zed") && review.contains("4201"));
    screen.key(KeyCode::Esc);
    screen.switch_to_flat();
    let flat = screen.showing("4201");
    assert!(!flat.contains('▾') && !flat.contains(tree));
}

#[test]
fn system_hardware_copy_uses_the_write_only_clipboard_port() {
    let mut screen = Screen::demo_with_clipboard(120, 24, true);
    screen.showing("4201");
    screen.chord(KeyCode::Char('4'), KeyModifiers::ALT);
    screen.showing(&format!(
        "▸ {}",
        t(section_label_key(SystemPageSection::Dashboard))
    ));
    screen.key(KeyCode::Down);
    screen.showing(&format!(
        "▸ {}",
        t(section_label_key(SystemPageSection::Hardware))
    ));
    screen.key(KeyCode::Char('c'));
    // The OSC52 write is an asynchronous host request, so wait until the
    // terminal host really emitted it.
    screen.until_clipboard("the OSC52 hardware copy");
    assert!(screen.osc52.starts_with(b"\x1b]52;c;"));
    assert!(screen.osc52.ends_with(b"\x1b\\"));
}

#[test]
fn system_choices_use_keyboard_tab_and_enter() {
    let mut screen = Screen::demo(120, 20);
    screen.showing("4201");
    screen.chord(KeyCode::Char('4'), KeyModifiers::ALT);
    let dashboard = format!("▸ {}", t(section_label_key(SystemPageSection::Dashboard)));
    let hardware = format!("▸ {}", t(section_label_key(SystemPageSection::Hardware)));
    screen.showing(&dashboard);
    screen.key(KeyCode::Tab);
    screen.key(KeyCode::Tab);
    screen.key(KeyCode::Enter);
    assert!(screen.showing(&hardware).contains(&hardware));
}

#[test]
fn system_shares_section_controls_and_the_dashboard_window() {
    let mut screen = Screen::demo(120, 18);
    screen.showing("4201");
    screen.chord(KeyCode::Char('4'), KeyModifiers::ALT);
    let dashboard = format!("▸ {}", t(section_label_key(SystemPageSection::Dashboard)));
    let initial = screen.showing(&dashboard);
    assert!(initial.contains("▸ 15m"));
    assert!(initial.contains("1–4"));
    screen.key(KeyCode::Char('2'));
    let five_minutes = screen.until("selected five-minute dashboard window", |frame, _| {
        frame.contains("▸ 5m")
    });
    assert!(five_minutes.contains("▸ 5m"));
    screen.key(KeyCode::Char('4'));
    assert!(
        screen
            .until("selected sixty-minute dashboard window", |frame, _| {
                frame.contains("▸ 60m")
            })
            .contains("▸ 60m")
    );
    screen.key(KeyCode::Char('3'));
    screen.showing("▸ 15m");
    screen.key(KeyCode::Char('w'));
    screen.showing("▸ 60m");
    screen.key(KeyCode::Char('w'));
    let updated = screen.showing("▸ 1m");
    assert!(updated.contains(&dashboard));
    screen.key(KeyCode::Down);
    let hardware = format!("▸ {}", t(section_label_key(SystemPageSection::Hardware)));
    assert!(screen.showing(&hardware).contains(&hardware));
    screen.terminal.backend_mut().resize(40, 12);
    screen.key(KeyCode::Down);
    let health = format!("▸ {}", t(section_label_key(SystemPageSection::Health)));
    let small = screen.showing(&health);
    assert!(small.contains(&health));
}

#[test]
fn the_system_event_center_shares_filtering_and_fails_closed_at_unsafe_review_size() {
    let mut screen = Screen::demo(120, 20);
    screen.showing("4201");
    screen.chord(KeyCode::Char('4'), KeyModifiers::ALT);
    let summary = t("dashboard.active_alerts");
    click_caption(&mut screen, summary);
    let title = t("events.title");
    let dashboard = format!("▸ {}", t(section_label_key(SystemPageSection::Dashboard)));
    let all = screen.showing("93.0%");
    assert!(all.starts_with(title) && all.contains("65.0%"));
    assert!(!all.contains(&dashboard));

    click_caption(&mut screen, &format!("[{}]", t("events.cleared")));
    screen.until("cleared transition only", |frame, _| {
        frame.contains("65.0%") && !frame.contains("93.0%")
    });
    click_caption(&mut screen, t("events.mark_all_read"));
    screen.showing(&t("events.unread").replace("{count}", "0"));
    let clear = format!("[{}]", t("common.clear"));
    click_caption(&mut screen, &clear);
    let prompt = t("events.clear_title");
    screen.showing(prompt);
    screen.terminal.backend_mut().resize(36, 2);
    let blocked = screen.showing(t("empty.terminal_too_small"));
    let confirm = format!("y {}", t("common.confirm"));
    assert!(!blocked.contains(&confirm));
    screen.key(KeyCode::Char('y'));
    screen.terminal.backend_mut().resize(120, 20);
    screen.showing(prompt);
    screen.key(KeyCode::Esc);
    let retained = screen.showing("65.0%");
    assert!(retained.starts_with(title) && !retained.contains(prompt));
    click_caption(&mut screen, &clear);
    screen.showing(&confirm);
    screen.key(KeyCode::Char('y'));
    assert!(screen.showing(t("events.empty")).starts_with(title));
    screen.key(KeyCode::Esc);
    assert!(screen.showing(summary).contains(&dashboard));
}

#[test]
fn history_trace_export_action_surfaces_typed_unavailable_without_a_worker() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    session.seed_demo_snapshot_diff();
    assert!(!session.snapshot_diff_action(SnapshotDiffAction::ExportTrace));
    assert_eq!(
        session
            .view_model()
            .snapshot_diff
            .trace_export_notice
            .as_deref(),
        Some(t("snapshot_diff.trace_export_unavailable"))
    );
    assert!(!session.view_model().snapshot_diff.can_export_trace);
}

#[test]
fn history_diff_export_action_surfaces_typed_unavailable_without_a_worker() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    session.seed_demo_snapshot_diff();
    assert!(!session.snapshot_diff_action(SnapshotDiffAction::ExportDiff));
    assert_eq!(
        session
            .view_model()
            .snapshot_diff
            .diff_export_notice
            .as_deref(),
        Some(t("snapshot_diff.diff_export_unavailable"))
    );
    assert!(!session.view_model().snapshot_diff.can_export_diff);
}
