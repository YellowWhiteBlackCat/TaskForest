//! test-intent: behavior
//! Mount the product root and drive NSH through the official cell backend.

use ratatui::crossterm::event::{KeyCode, KeyModifiers};
#[cfg(target_os = "linux")]
use taskforest_core::core::process::ProcessSignal;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_nsh_surface::bridge::{
    ProcCopyField, ProcessAction, ProcessView, Session, section_label_key,
};

use taskmanager_nsh_surface::ui::process_tree::view_toggle_label;

use super::Screen;

fn show_process_choice(screen: &mut Screen, action: ProcessAction) -> String {
    let vm = Session::demo().view_model();
    let menu = vm.process_menu.as_ref().expect("demo menu");
    let index = menu
        .items
        .iter()
        .position(|item| item.action == action)
        .expect("action");
    screen.showing("4201");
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
fn app_tree_branches_are_navigable_but_never_targets_for_delete() {
    let mut screen = Screen::demo(84, 18);
    screen.showing("4201");
    screen.key(KeyCode::Char('t'));
    let tree = view_toggle_label(ProcessView::Tree);
    screen.showing(tree);
    screen.key(KeyCode::Home);
    let focused = screen.until("focused branch", |frame, _| {
        frame.lines().any(|line| {
            line.starts_with('▸')
                && (line.contains('▾') || line.contains('▸') && !line.contains("4201"))
        })
    });
    let branch = focused
        .lines()
        .find(|line| line.starts_with('▸'))
        .expect("branch")
        .to_owned();
    screen.key(KeyCode::Delete);
    screen.key(KeyCode::Enter);
    let changed = screen.until("opened or closed category", |frame, _| {
        frame
            .lines()
            .any(|line| line.starts_with('▸') && line != branch)
    });
    assert!(!changed.contains(t("proc.confirm_end_title")));
    assert!(changed.contains(tree));
    screen.key(KeyCode::Char('t'));
    assert!(screen.showing("4201").contains("zed"));
}

#[test]
fn system_shares_section_controls_and_the_dashboard_window() {
    let mut screen = Screen::demo(80, 18);
    screen.showing("4201");
    screen.chord(KeyCode::Char('4'), KeyModifiers::ALT);
    let dashboard = format!("▸ {}", t(section_label_key(SystemPageSection::Dashboard)));
    let initial = screen.showing(&dashboard);
    assert!(initial.contains("▸ 15m"));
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
fn system_event_summary_opens_only_the_shared_read_only_event_report() {
    let mut screen = Screen::demo(120, 20);
    screen.showing("4201");
    screen.chord(KeyCode::Char('4'), KeyModifiers::ALT);
    let label = t("dashboard.active_alerts");
    let dashboard = screen.showing(label);
    let (row, column) = dashboard
        .lines()
        .enumerate()
        .find_map(|(row, line)| line.find(label).map(|column| (row, column)))
        .expect("event summary");
    screen.click(
        u16::try_from(column + 1).expect("visible element column"),
        u16::try_from(row).expect("visible element row"),
    );
    let notice = screen.showing(t("events.title"));
    assert!(notice.contains(t("events.empty")));
    assert!(!notice.contains("▸ Dashboard"));
    screen.key(KeyCode::Esc);
    assert!(screen.showing(label).contains("▸ Dashboard"));
}
