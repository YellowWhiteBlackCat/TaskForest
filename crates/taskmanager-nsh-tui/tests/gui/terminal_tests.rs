//! test-intent: behavior
//! Exercise the product's actual NSH Rust root, bindings and input adapter
//! on the official platform's in-memory terminal. No compositor or TTY.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use nsh_platform_tui::{AppOptions, AppView, CacheOptions, Input, RunEvent};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::Session;
use taskmanager_shell::page_help;

use crate::root::app;
use crate::transport::translate;

struct Screen {
    view: AppView,
    terminal: Terminal<TestBackend>,
    wake: Receiver<()>,
}

impl Screen {
    fn demo(width: u16, height: u16) -> Self {
        let (tx, wake) = sync_channel(1);
        let mut options = AppOptions::default();
        options.wake = Some(Arc::new(move || {
            let _ = tx.try_send(());
        }));
        options.cache = CacheOptions::off();
        let mut view = AppView::new(options);
        view.on_error(|error| panic!("NSH engine error: {error}"));
        view.load(app(None, true)).expect("load demo");
        let terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
        Self {
            view,
            terminal,
            wake,
        }
    }

    fn send(&mut self, event: Event) {
        let RunEvent::Input(input) = translate(event) else {
            panic!("not an input");
        };
        self.view.handle(input);
    }

    fn key(&mut self, code: KeyCode) {
        self.send(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
    }

    fn click(&mut self, column: u16, row: u16) {
        for kind in [
            MouseEventKind::Down(MouseButton::Left),
            MouseEventKind::Up(MouseButton::Left),
        ] {
            self.send(Event::Mouse(MouseEvent {
                kind,
                row,
                column,
                modifiers: KeyModifiers::NONE,
            }));
        }
    }

    // NSH commits asynchronously. Wait on engine wakes or paint deadlines,
    // not fixed sleeps or a guessed number of renders.
    fn until(&mut self, expected: &str, ready: impl Fn(&str, &AppView) -> bool) -> String {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            self.view.draw_terminal(&mut self.terminal).expect("paint");
            let grid = self.terminal.backend().buffer();
            let screen = grid
                .content
                .chunks(usize::from(grid.area.width))
                .map(|line| {
                    let line = line.iter().map(|cell| cell.symbol()).collect::<String>();
                    line.trim_end().to_owned()
                })
                .collect::<Vec<_>>()
                .join("\n");
            if ready(&screen, &self.view) {
                return screen;
            }
            assert!(
                Instant::now() < deadline,
                "expected {expected}, got:\n{screen}"
            );
            let due = self
                .view
                .next_frame_deadline()
                .map_or(deadline, |due| due.min(deadline));
            let _ = self
                .wake
                .recv_timeout(due.saturating_duration_since(Instant::now()));
        }
    }

    fn showing(&mut self, expected: &str) -> String {
        self.until(expected, |screen, _| screen.contains(expected))
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.view.stop();
    }
}

#[test]
fn interactive_entry_shows_demo_cells_and_visits_every_page_without_a_window() {
    let mut screen = Screen::demo(120, 24);
    let first = screen.showing("4201");
    assert!(first.contains(t("demo.no_host_actions")));
    assert!(first.contains("zed") && first.contains("gnome-shell"));
    for page in page_help() {
        let number = page.shortcut.chars().last().expect("route key");
        screen.send(Event::Key(KeyEvent::new(
            KeyCode::Char(number),
            KeyModifiers::ALT,
        )));
        let tab = format!("[{number} {}]", page.label);
        let frame = screen.showing(&tab);
        assert!(frame.contains(t("demo.no_host_actions")), "{frame}");
    }
    screen.key(KeyCode::Char('q'));
    screen.until("quit", |_, view| view.exit_requested());
    assert!(screen.view.exit_requested());
}

#[test]
fn query_owns_keyboard_and_paste_and_enter_keeps_the_filtered_projection() {
    let mut screen = Screen::demo(90, 18);
    screen.showing("4201");
    screen.key(KeyCode::Char('/'));
    screen.showing(t("search.processes"));
    screen.key(KeyCode::Char('q'));
    screen.showing(t("proc.no_processes_match"));
    assert!(!screen.view.exit_requested());
    screen.key(KeyCode::Backspace);
    screen.showing("gnome-shell");
    screen.send(Event::Paste("ze\nd".into()));
    let filtered = screen.until("only zed", |text, _| {
        text.contains("4201") && !text.contains("gnome-shell")
    });
    assert!(filtered.contains("zed"));
    screen.key(KeyCode::Enter);
    let submitted = screen.showing("/ zed");
    assert!(!submitted.contains("gnome-shell"));
    screen.key(KeyCode::Esc);
    let restored = screen.showing("gnome-shell");
    assert!(!restored.contains("/ zed"));
}

#[test]
fn click_the_painted_process_then_inspect_and_dismiss_its_details() {
    let mut screen = Screen::demo(80, 16);
    let initial = screen.showing("gnome-shell");
    let target = initial
        .lines()
        .find(|line| {
            !line.starts_with('▸') && (line.contains("gnome-shell") || line.contains("zed"))
        })
        .expect("unselected row");
    let name = if target.contains("gnome-shell") {
        "gnome-shell"
    } else {
        "zed"
    };
    let y = initial
        .lines()
        .position(|line| line == target)
        .expect("row");
    screen.click(3, u16::try_from(y).expect("row in viewport"));
    let picked = screen.until("focused target", |text, _| {
        text.lines()
            .any(|line| line.starts_with('▸') && line.contains(name))
    });
    assert!(picked.lines().any(|line| line.contains(name)));
    screen.key(KeyCode::Enter);
    let properties = screen.showing(&format!("Esc {}", t("common.close")));
    assert!(properties.contains(name));
    screen.key(KeyCode::Esc);
    let restored = screen.showing("Alt+");
    assert!(
        restored
            .lines()
            .any(|line| line.starts_with('▸') && line.contains(name))
    );
}

#[test]
fn only_complete_confirmation_can_own_y_after_a_resize() {
    let mut screen = Screen::demo(80, 15);
    screen.showing("4201");
    screen.key(KeyCode::Home);
    screen.until("focused process", |text, _| {
        text.lines().any(|line| line.starts_with('▸'))
    });
    screen.key(KeyCode::F(9));
    let confirm = format!("y {}", t("common.confirm"));
    let prompt = screen.showing(&confirm);
    assert!(prompt.contains(t("common.cancel")));
    assert!(!prompt.contains("Alt+"));
    screen.terminal.backend_mut().resize(48, 3);
    let blocked = screen.showing(t("empty.terminal_too_small"));
    assert!(!blocked.contains(&confirm));
    screen.key(KeyCode::Char('y'));
    screen.terminal.backend_mut().resize(80, 15);
    let restored = screen.showing(&confirm);
    assert!(restored.contains(t("common.cancel")));
    screen.key(KeyCode::Esc);
    let cancelled = screen.showing("Alt+");
    assert!(!cancelled.contains(&confirm));
}

#[test]
fn compact_viewport_moves_to_the_last_process_and_restores_home() {
    let mut screen = Screen::demo(40, 8);
    let rows = Session::demo().view_model().rows;
    let first = rows.first().expect("first").pid.to_string();
    let last = rows.last().expect("last").pid.to_string();
    let top = screen.showing(&first);
    assert!(!top.contains(&last));
    screen.key(KeyCode::End);
    let bottom = screen.showing(&last);
    assert!(
        bottom
            .lines()
            .any(|line| line.starts_with('▸') && line.contains(&last))
    );
    screen.key(KeyCode::Home);
    let home = screen.showing(&first);
    assert!(!home.contains(&last));
}

#[test]
fn transport_preserves_repeat_release_and_atomic_paste_and_has_an_escape_hatch() {
    let key = |kind| {
        Event::Key(KeyEvent::new_with_kind(
            KeyCode::F(9),
            KeyModifiers::NONE,
            kind,
        ))
    };
    assert!(
        matches!(translate(key(KeyEventKind::Repeat)), RunEvent::Input(Input::KeyRepeat { key, .. }) if key == "F9")
    );
    assert!(matches!(
        translate(key(KeyEventKind::Release)),
        RunEvent::Input(Input::Key { release: true, .. })
    ));
    assert!(
        matches!(translate(Event::Paste("ab\n\u{1b}c\r".into())), RunEvent::Input(Input::Paste(value)) if value == "abc")
    );
    assert!(matches!(translate(Event::Resize(40, 12)), RunEvent::Redraw));
    assert!(matches!(
        translate(Event::Key(KeyEvent::new(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL
        ))),
        RunEvent::Exit
    ));
}

#[test]
fn services_menu_reviews_only_the_filtered_target_and_requires_explicit_confirmation() {
    let mut screen = Screen::demo(100, 20);
    screen.showing("4201");
    screen.send(Event::Key(KeyEvent::new(
        KeyCode::Char('3'),
        KeyModifiers::ALT,
    )));
    screen.showing("demo-failed.service");
    screen.key(KeyCode::Char('/'));
    screen.showing(t("search.services"));
    screen.send(Event::Paste("demo-failed".into()));
    screen.until("one matching service", |text, _| {
        text.lines()
            .any(|line| line.starts_with('▸') && line.contains("demo-failed.service"))
    });
    screen.key(KeyCode::Enter);
    screen.showing("/ demo-failed");
    screen.key(KeyCode::F(9));
    let menu = screen.showing("[1/5 ");
    assert!(menu.contains(t("svc.start")));
    screen.key(KeyCode::Right);
    screen.showing("[2/5 ");
    screen.key(KeyCode::Enter);
    let review = screen.showing(t("svc.confirm_stop_title"));
    assert!(review.contains("demo-failed.service"));
    assert!(review.contains(t("common.confirm")));
    screen.key(KeyCode::Esc);
    let cancelled = screen.showing("/ demo-failed");
    assert!(!cancelled.contains(t("svc.confirm_stop_title")));
    screen.key(KeyCode::Enter);
    let panel = screen.showing(t("svc.logs_controls"));
    assert!(panel.contains("demo-failed.service"));
}

#[test]
fn process_page_motion_advances_one_body_viewport_instead_of_ten_rows() {
    let mut screen = Screen::demo(40, 8);
    let rows = Session::demo().view_model().rows;
    let first = rows.first().expect("first").pid.to_string();
    let top = screen.showing(&first);
    let shown = rows
        .iter()
        .filter(|row| {
            top.lines()
                .any(|line| line.contains(&row.name) && line.contains(&row.pid.to_string()))
        })
        .count();
    assert_eq!(shown, 3);
    let next = rows[shown].pid.to_string();
    screen.key(KeyCode::PageDown);
    let down = screen.showing(&next);
    assert!(
        down.lines()
            .any(|line| line.starts_with('▸') && line.contains(&next))
    );
    screen.key(KeyCode::PageUp);
    let back = screen.showing(&first);
    assert!(
        back.lines()
            .any(|line| line.starts_with('▸') && line.contains(&first))
    );
}

#[test]
fn detail_scroll_advances_the_document_and_escape_restores_navigation() {
    let mut screen = Screen::demo(40, 10);
    screen.showing("4201");
    screen.key(KeyCode::Enter);
    let close = format!("Esc {}", t("common.close"));
    let top = screen.showing(&close);
    assert!(top.contains("zed"));
    screen.key(KeyCode::PageDown);
    let scrolled = screen.until("a later details page", |text, _| {
        text != top && text.contains(&close)
    });
    assert!(!scrolled.contains("Alt+"));
    screen.key(KeyCode::Home);
    let home = screen.showing("zed");
    assert_eq!(home, top);
    screen.key(KeyCode::Esc);
    screen.showing("Alt+");
    screen.key(KeyCode::Tab);
    let services = screen.showing(t("tab.services"));
    assert!(!services.contains("4201"));
    screen.key(KeyCode::BackTab);
    assert!(screen.showing("4201").contains(t("tab.apps")));
}
