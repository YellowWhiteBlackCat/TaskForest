//! test-intent: behavior
//! Mount the production terminal root; no live collectors, commands or clipboard.

use ratatui::crossterm::event::{KeyCode, KeyModifiers};
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::{AppAction, AppPage};
use taskmanager_nsh_surface::bridge::{Session, section_label_key};
use unicode_width::UnicodeWidthStr;

use super::Screen;

pub(super) fn click_caption(screen: &mut Screen, caption: &str) {
    let frame = screen.showing(caption);
    let (row, column) = frame
        .lines()
        .enumerate()
        .find_map(|(row, line)| line.find(caption).map(|at| (row, line[..at].width())))
        .expect("visible control");
    screen.click(
        u16::try_from(column).expect("visible column"),
        u16::try_from(row).expect("visible row"),
    );
}

#[test]
fn help_keeps_the_query_and_native_scroll_and_keyboard_at_narrow_width() {
    let mut screen = Screen::demo(75, 17);
    screen.showing("4201");
    screen.key(KeyCode::Char('/'));
    screen.showing(t("search.processes"));
    for ch in ['z', 'e', 'd', '?'] {
        screen.key(KeyCode::Char(ch));
    }
    let search = screen.showing(t("proc.no_processes_match"));
    assert!(!search.contains(t("settings.keyboard")));
    screen.key(KeyCode::Backspace);
    screen.showing("4201");
    screen.key(KeyCode::F(1));
    let title = t("settings.keyboard");
    let help = screen.showing(t("settings.keys_pages"));
    assert!(help.starts_with(title) && !help.contains("4201"));
    screen.terminal.backend_mut().resize(40, 8);
    screen.showing(t("settings.keys_pages"));
    screen.key(KeyCode::PageDown);
    let scrolled = screen.until("next help page still under its shared title", |text, _| {
        text.starts_with(title) && !text.contains(t("settings.keys_pages"))
    });
    assert!(!scrolled.contains("4201"));
    screen.key(KeyCode::Esc);
    let restored = screen.showing("/ zed");
    assert!(restored.contains("4201") && !restored.contains("gnome-shell"));
    screen.key(KeyCode::Char('?'));
    screen.showing(t("settings.keys_pages"));
    screen.key(KeyCode::Tab);
    screen.key(KeyCode::Enter);
    assert!(screen.showing("/ zed").contains("4201"));
}

#[test]
fn about_uses_the_shared_copy_and_system_information_controls() {
    let mut screen = Screen::demo(88, 22);
    screen.showing("4201");
    screen.key(KeyCode::F(1));
    click_caption(&mut screen, t("about.title"));
    let about = screen.showing(t("about.license"));
    assert!(about.starts_with(t("about.title")));
    assert!(about.contains("Apache-2.0") && about.contains(env!("CARGO_PKG_VERSION")));
    assert!(screen.osc52.is_empty());
    click_caption(&mut screen, t("about.copy_details"));
    let refused = screen.showing(t("about.copy_failed"));
    assert!(!refused.contains(t("hint.copied")));
    assert!(screen.osc52.is_empty());
    click_caption(&mut screen, t("about.system_information"));
    // The section marker and the demo notice are owner copy, not literals:
    // a host locale must not decide whether this assertion holds.
    let hardware = format!("▸ {}", t(section_label_key(SystemPageSection::Hardware)));
    assert!(
        screen
            .showing(&hardware)
            .contains(t("demo.no_host_actions"))
    );
}

#[test]
fn process_insights_reaches_the_eighth_facet_and_pages_the_frozen_open_files() {
    let mut screen = Screen::demo(83, 17);
    screen.focus_demo_process();
    screen.key(KeyCode::Enter);
    screen.showing(&format!("· {}", t("prop.overview")));
    for key in ["prop.performance", "prop.command", "prop.insights"] {
        screen.key(KeyCode::Tab);
        screen.showing(&format!("· {}", t(key)));
    }
    screen.terminal.backend_mut().resize(44, 8);
    screen.key(KeyCode::Char('8'));
    let maps = screen.showing(&format!("8 {}", t("proc_insights.memory_maps")));
    assert!(maps.contains("zed ·"), "{maps}");
    screen.key(KeyCode::Char('6'));
    // The open-files facet renders the notifier and epoll summary sections
    // above the paginated rows, so the window needs room for both.
    screen.terminal.backend_mut().resize(44, 14);
    let first = screen.showing("1–200 / 205");
    screen.key(KeyCode::PageDown);
    screen.until("scroll within the first accepted page", |text, _| {
        text != first && text.contains("1–200 / 205")
    });
    screen.key(KeyCode::Char(']'));
    let page = screen.until("second page and actual open file", |text, _| {
        text.contains("201–205 / 205")
            && text.contains("fd 233 [file]")
            && text.contains("file-0201")
    });
    assert!(page.contains("zed ·") && !page.contains("1–200 / 205"));
    screen.key(KeyCode::Char(']'));
    screen.showing("201–205 / 205");
    click_caption(&mut screen, "[");
    screen.showing("1–200 / 205");
    screen.key(KeyCode::Esc);
    assert!(screen.showing("4201").contains("zed"));
}

#[test]
fn missing_recordings_and_boot_evidence_do_not_replace_real_demo_lists() {
    let mut screen = Screen::demo(89, 18);
    screen.showing("4201");
    screen.chord(KeyCode::Char('1'), KeyModifiers::ALT);
    let before = screen.showing(&format!("[1 {}]", t("tab.performance")));
    let device = selected_line(&before);
    screen.key(KeyCode::Char('r'));
    screen.key(KeyCode::Down);
    let performance = screen.until(
        "different live device after unavailable replay",
        |text, _| {
            text.lines()
                .any(|line| line.starts_with('▸') && line != device)
        },
    );
    assert!(!performance.contains(t("perf.replay.title")));
    screen.chord(KeyCode::Char('5'), KeyModifiers::ALT);
    let startup = screen.showing(&format!("[5 {}]", t("tab.startup")));
    let item = selected_line(&startup);
    screen.key(KeyCode::Char('b'));
    screen.key(KeyCode::Down);
    let still_startup = screen.until(
        "different inventory row without boot evidence",
        |text, _| {
            text.lines()
                .any(|line| line.starts_with('▸') && line != item)
        },
    );
    assert!(!still_startup.contains(t("startup.timeline")));
}

fn selected_line(frame: &str) -> &str {
    frame
        .lines()
        .find(|line| line.starts_with('▸'))
        .expect("selected projected row")
}

#[test]
fn the_service_inspector_keeps_read_only_logs_scoped_in_a_narrow_terminal() {
    let mut screen = Screen::demo(84, 18);
    screen.showing("4201");
    screen.chord(KeyCode::Char('3'), KeyModifiers::ALT);
    let services = screen.showing(&format!("[3 {}]", t("tab.services")));
    let service = selected_line(&services).to_owned();
    screen.key(KeyCode::Enter);
    let details = screen.showing(t("svc.logs_read_only"));
    assert!(details.contains(t("dialog.service_details")));
    screen.terminal.backend_mut().resize(44, 8);
    screen.showing(t("svc.logs_read_only"));
    for key in [KeyCode::F(5), KeyCode::Char('c'), KeyCode::Char('e')] {
        screen.key(key);
    }
    screen.key(KeyCode::PageDown);
    let scrolled = screen.until(
        "scrolled service facts, still inside the inspector",
        |text, _| {
            !text.contains(t("svc.logs_read_only"))
                && !text.contains("[3 Services]")
                && text.contains(t("common.close"))
        },
    );
    assert!(!scrolled.contains(t("hint.copied")));
    assert!(screen.osc52.is_empty());
    screen.terminal.backend_mut().resize(84, 18);
    screen.showing(t("common.close"));
    screen.key(KeyCode::Esc);
    let restored = screen.showing(&format!("[3 {}]", t("tab.services")));
    assert!(restored.contains(&service));
}

#[test]
fn smart_without_an_observed_device_lease_leaves_the_live_disk_focused() {
    let mut demo = Session::demo();
    demo.act(AppAction::SelectPage(AppPage::Performance));
    let first = demo.view_model();
    let (index, disk) = first
        .sidebar_devices
        .iter()
        .enumerate()
        .find(|(_, device)| device.key.starts_with("disk:"))
        .expect("demo disk");
    demo.select_device(&disk.key);
    assert!(demo.view_model().smart_entry.is_none());
    let mut screen = Screen::demo(120, 20);
    screen.showing("4201");
    screen.chord(KeyCode::Char('1'), KeyModifiers::ALT);
    screen.showing(&format!("[1 {}]", t("tab.performance")));
    screen.key(KeyCode::Home);
    for _ in 0..index {
        screen.key(KeyCode::Down);
    }
    let disk_caption = format!("▸ {}", disk.title);
    screen.showing(&disk_caption);
    screen.key(KeyCode::Char('i'));
    screen.key(KeyCode::Tab);
    let apps = screen.showing(&format!("[2 {}]", t("tab.apps")));
    assert!(!apps.contains(t("dialog.smart_health")));
    screen.chord(KeyCode::Char('1'), KeyModifiers::ALT);
    screen.showing(&disk_caption);
}
