//! test-intent: behavior
//! Exercise the shared Saved Views workflow from the production cell root.

use ratatui::crossterm::event::{Event, KeyCode};
use taskmanager_application::i18n::t;
use taskmanager_shell::saved_views::{SavedViewPreset, export_saved_views_json};
use taskmanager_shell::{ProcessStatusFilter, SortCol};

use super::{Screen, inspector_routes::click_caption};

fn heading(screen: &mut Screen, key: &'static str) -> String {
    let title = t(key);
    screen.until(title, |frame, _| {
        frame
            .lines()
            .next()
            .is_some_and(|line| line.starts_with(title))
    })
}

fn open(screen: &mut Screen) -> String {
    screen.key(KeyCode::F(4));
    heading(screen, "saved_views.title")
}

fn preset_label(index: usize) -> String {
    t("saved_views.custom_name").replace("{index}", &index.to_string())
}

fn showing_selected(screen: &mut Screen, name: &str) -> String {
    let selected = format!("› {name}");
    screen.until(&selected, |frame, _| {
        frame.lines().any(|line| line == selected)
    })
}

fn showing_preset(screen: &mut Screen, name: &str) -> String {
    screen.until(name, |frame, _| {
        frame.lines().any(|line| line.contains(name))
    })
}

fn showing_armed_paste(screen: &mut Screen) -> String {
    let armed = t("saved_views.paste_json");
    screen.until(armed, |frame, _| {
        frame.lines().any(|line| line.trim() == armed)
    })
}

#[test]
fn saved_views_from_settings_use_the_same_save_controls_and_keep_builtins() {
    let mut screen = Screen::demo(116, 22);
    screen.showing("4201");
    screen.key(KeyCode::F(2));
    heading(&mut screen, "tab.settings");
    open(&mut screen);
    let built_in = t("saved_views.cpu_hotspots");
    screen.key(KeyCode::Delete);
    screen.key(KeyCode::F(2));
    let first = preset_label(1);
    screen.terminal.backend_mut().resize(140, 22);
    let first_review = showing_preset(&mut screen, &first);
    assert!(first_review.contains(built_in));
    click_caption(&mut screen, t("saved_views.save_current"));
    let second = preset_label(2);
    showing_selected(&mut screen, &second);

    screen.terminal.backend_mut().resize(49, 4);
    screen.until("there is no room to review a preset", |frame, _| {
        frame.starts_with(t("saved_views.title")) && !frame.contains(&second)
    });
    screen.key(KeyCode::Delete);
    screen.terminal.backend_mut().resize(49, 9);
    showing_selected(&mut screen, &second);
    screen.key(KeyCode::Delete);
    assert!(!showing_selected(&mut screen, &first).contains(&second));
    screen.key(KeyCode::Down);
    showing_selected(&mut screen, built_in);
    screen.key(KeyCode::Esc);
    assert!(screen.showing("4201").contains(t("demo.no_host_actions")));
}

#[test]
fn saved_views_import_requires_an_armed_local_paste_and_preserves_the_query() {
    let mut screen = Screen::demo(116, 23);
    screen.showing("4201");
    screen.key(KeyCode::Char('/'));
    screen.showing(t("search.processes"));
    screen.send(Event::Paste("zed".to_owned()));
    screen.until("zed query committed", |frame, _| {
        frame.lines().any(|line| line.trim() == "zed")
    });
    screen.key(KeyCode::Enter);
    screen.until("zed query closed", |frame, _| {
        frame.contains("/ zed") && !frame.contains(t("search.processes"))
    });

    let name = "TTY import probe";
    let json = export_saved_views_json(&[SavedViewPreset::restored(
        name.to_owned(),
        ProcessStatusFilter::Sleeping,
        SortCol::Memory,
        true,
        [SortCol::Cpu].into(),
    )])
    .expect("owner fixture");
    let report = t("saved_views.import_success")
        .replace("{count}", "1")
        .replace("{renamed}", "0");
    open(&mut screen);
    // Paste has no import authority until the user arms it with F6.
    screen.send(Event::Paste(json.clone()));
    screen.key(KeyCode::F(6));
    showing_armed_paste(&mut screen);
    screen.key(KeyCode::Esc);
    screen.until("/ zed after closing the import field", |frame, _| {
        frame.lines().any(|line| line.trim() == "/ zed")
    });
    let reopened = open(&mut screen);
    assert!(!reopened.contains(name));
    assert!(screen.osc52.is_empty());

    screen.key(KeyCode::F(6));
    showing_armed_paste(&mut screen);
    screen.send(Event::Paste(json));
    assert!(screen.showing(&report).contains(name));
    assert!(!screen.view.exit_requested());

    screen.key(KeyCode::Home);
    showing_selected(&mut screen, name);
    screen.key(KeyCode::Enter);
    let restored = screen.showing(t("proc.no_processes_match"));
    assert!(restored.contains("/ zed"));
    assert!(!restored.contains("4201"));
    assert!(screen.osc52.is_empty());
}

#[test]
fn saved_views_export_reports_an_explicit_osc52_request_only() {
    let mut screen = Screen::demo_with_clipboard(116, 22, true);
    screen.showing("4201");
    open(&mut screen);
    screen.key(KeyCode::F(2));
    screen.showing(&preset_label(1));
    assert!(screen.osc52.is_empty());
    screen.key(KeyCode::F(5));
    let receipt = screen.showing(t("about.copy_requested"));
    assert!(!receipt.contains(t("hint.copied")));
    assert!(screen.osc52.starts_with(b"\x1b]52;c;"));
    assert!(screen.osc52.ends_with(b"\x1b\\"));
    assert!(
        !screen
            .osc52
            .windows(b"Saved view".len())
            .any(|bytes| bytes == b"Saved view")
    );
}
