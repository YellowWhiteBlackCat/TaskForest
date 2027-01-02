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
use taskforest_core::core::history::HistoryWindow;
use taskmanager_application::i18n::{history_window_label, process_details_section_label, t};
use taskmanager_application::{AppAction, AppPage, ProcessDetailsSection};
use taskmanager_nsh_surface::bridge::chart_cards::{ChartId, ChartRow};
use taskmanager_nsh_surface::bridge::{ProcRow, ProcessView, Session};
use taskmanager_shell::page_help;

use unicode_width::UnicodeWidthStr;

use crate::clipboard::ClipboardQueue;
use crate::root::app;
use crate::transport::translate;

struct Screen {
    view: AppView,
    terminal: Terminal<TestBackend>,
    wake: Receiver<()>,
    clipboard: ClipboardQueue,
    osc52: Vec<u8>,
    clipboard_enabled: bool,
}

impl Screen {
    fn demo(width: u16, height: u16) -> Self {
        Self::demo_with_clipboard(width, height, false)
    }

    fn demo_with_clipboard(width: u16, height: u16, clipboard_enabled: bool) -> Self {
        let (tx, wake) = sync_channel(1);
        let mut options = AppOptions::default();
        options.wake = Some(Arc::new(move || {
            let _ = tx.try_send(());
        }));
        options.cache = CacheOptions::off();
        let clipboard = ClipboardQueue::bind(&options.host, clipboard_enabled);
        let mut view = AppView::new(options);
        view.on_error(|error| panic!("NSH engine error: {error}"));
        view.load(app(None, true)).expect("load demo");
        let terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
        Self {
            view,
            terminal,
            wake,
            clipboard,
            osc52: Vec::new(),
            clipboard_enabled,
        }
    }

    fn send(&mut self, event: Event) {
        let RunEvent::Input(input) = translate(event) else {
            panic!("not an input");
        };
        self.view.handle(input);
    }

    fn chord(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        self.send(Event::Key(KeyEvent::new(code, modifiers)));
    }

    fn key(&mut self, code: KeyCode) {
        self.chord(code, KeyModifiers::NONE);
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
            self.clipboard.write_next(&mut self.osc52);
            self.paint();
            let screen = self.frame_text();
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
            let now = Instant::now();
            let wake_at = if self.clipboard_enabled {
                due.min(now + Duration::from_millis(16))
            } else {
                due
            };
            let _ = self
                .wake
                .recv_timeout(wake_at.saturating_duration_since(now));
        }
    }

    /// Paint the product's current frame into a clean grid.
    ///
    /// The in-memory grid keeps whatever was written into a cell before,
    /// while a real terminal blanks the trailing half of a double-width
    /// grapheme. Resetting the render buffers makes the next paint write
    /// every cell, so the harness reads exactly the frame the product
    /// composed instead of the grid's leftovers.
    fn paint(&mut self) {
        let area = self.terminal.backend().buffer().area;
        self.terminal.resize(area).expect("resize");
        self.view.draw_terminal(&mut self.terminal).expect("paint");
    }

    fn frame_text(&self) -> String {
        let grid = self.terminal.backend().buffer();
        grid.content
            .chunks(usize::from(grid.area.width))
            .map(|line| {
                // The cell next to a wide CJK grapheme is storage,
                // not a space a real terminal would display.
                let mut text = String::new();
                let mut at = 0;
                while let Some(cell) = line.get(at) {
                    let symbol = cell.symbol();
                    text.push_str(symbol);
                    at += symbol.width().max(1);
                }
                text.trim_end().to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn row_has_ink(&self, row: u16) -> bool {
        let grid = self.terminal.backend().buffer();
        let width = usize::from(grid.area.width);
        let start = usize::from(row).saturating_mul(width);
        let end = start.saturating_add(width);
        grid.content
            .get(start..end)
            .is_some_and(|cells| cells.iter().any(|cell| !cell.symbol().trim().is_empty()))
    }

    fn showing(&mut self, expected: &str) -> String {
        self.until(expected, |screen, _| screen.contains(expected))
    }

    /// A clipboard write is an asynchronous host request. Wait until the
    /// terminal host really emitted it instead of racing the next frame.
    fn until_clipboard(&mut self, expected: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            self.clipboard.write_next(&mut self.osc52);
            self.paint();
            if !self.osc52.is_empty() {
                return;
            }
            assert!(Instant::now() < deadline, "expected {expected}");
            let due = self
                .view
                .next_frame_deadline()
                .map_or(deadline, |due| due.min(deadline));
            let now = Instant::now();
            let wake_at = due.min(now + Duration::from_millis(16));
            let _ = self
                .wake
                .recv_timeout(wake_at.saturating_duration_since(now));
        }
    }

    fn focus_demo_process(&mut self) -> String {
        self.showing(t("proc.mode_category_tree"));
        self.key(KeyCode::Home);
        self.key(KeyCode::Down);
        self.until("explicit focus on the zed leaf", |text, _| {
            text.lines()
                .any(|line| line.starts_with('▸') && line.contains("4201"))
        })
    }

    fn switch_to_flat(&mut self) {
        let tree = t("proc.mode_category_tree");
        self.showing(tree);
        self.key(KeyCode::Char('t'));
        self.until("flat process frame", |text, _| {
            text.contains("4201") && !text.contains(tree)
        });
        self.key(KeyCode::Home);
    }
}

fn flat_demo_rows() -> Vec<ProcRow> {
    let mut demo = Session::demo();
    demo.set_process_view(ProcessView::Flat);
    demo.select_row(0);
    demo.view_model().rows
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.view.stop();
    }
}

fn open_open_files(screen: &mut Screen) {
    screen.focus_demo_process();
    screen.key(KeyCode::Enter);
    for _ in 0..3 {
        screen.key(KeyCode::Tab);
    }
    screen.key(KeyCode::Char('6'));
    screen.showing("1–200 / 205");
}

#[test]
fn bottom_safety_row_stays_between_content_and_footer_at_reference_sizes() {
    for (width, height) in [(54, 16), (80, 24), (120, 36)] {
        let mut screen = Screen::demo(width, height);
        open_open_files(&mut screen);

        let safety_row = height - 2;
        let last_content_row = height - 3;
        assert!(
            screen.row_has_ink(last_content_row),
            "the content budget should reach the row above the safety band at {width}x{height}"
        );
        assert!(
            !screen.row_has_ink(safety_row),
            "the bottom safety row must stay clear at {width}x{height}"
        );
        assert!(
            screen.row_has_ink(height - 1),
            "the footer must remain below the safety row at {width}x{height}"
        );
    }
}

#[test]
fn interactive_entry_shows_demo_cells_and_visits_every_page_without_a_window() {
    let mut screen = Screen::demo(120, 24);
    let first = screen.showing("4201");
    assert!(first.contains(t("demo.no_host_actions")));
    assert!(first.contains(t("proc.mode_category_tree")) && first.contains('▾'));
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
        .find(|line| !line.starts_with('▸') && line.contains("4201") && line.contains("zed"))
        .expect("unselected row");
    let name = "zed";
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
fn batch_review_freezes_keyboard_selection_and_narrow_confirmation_cannot_take_y() {
    let mut screen = Screen::demo(96, 17);
    screen.switch_to_flat();
    screen.chord(KeyCode::Down, KeyModifiers::SHIFT);
    let marked = screen.showing(&format!("2 {}", t("proc.selected_mark")));
    assert!(
        marked
            .lines()
            .any(|line| line.starts_with("▸+") && line.contains("1810"))
    );
    screen.key(KeyCode::F(9));
    let menu = screen.until("owner menu end action", |text, _| {
        text.lines()
            .any(|line| line.contains("[1/") && line.contains(t("proc.end_task")))
    });
    assert!(menu.contains(&format!("2 {}", t("proc.selected_mark"))));
    screen.key(KeyCode::Enter);
    let confirm = format!("y {}", t("common.confirm"));
    let prompt = screen.showing(&confirm);
    let title = t("proc.batch_confirm_title").replace("{count}", "2");
    assert!(prompt.contains(&title));
    assert!(prompt.contains("4201") && prompt.contains("1810"));
    assert!(!prompt.contains("Alt+"));
    screen.terminal.backend_mut().resize(48, 3);
    let blocked = screen.showing(t("empty.terminal_too_small"));
    assert!(!blocked.contains(&confirm));
    screen.key(KeyCode::Char('y'));
    screen.terminal.backend_mut().resize(96, 17);
    let restored = screen.showing(&confirm);
    assert!(restored.contains(&title));
    screen.key(KeyCode::Esc);
    let cancelled = screen.showing("Alt+");
    assert!(!cancelled.contains(&title));
    assert!(
        cancelled
            .lines()
            .any(|line| line.starts_with("▸+") && line.contains("1810"))
    );
    assert!(cancelled.contains(&format!("2 {}", t("proc.selected_mark"))));
}

#[test]
fn compact_viewport_moves_to_the_last_process_and_restores_home() {
    let mut screen = Screen::demo(40, 8);
    screen.switch_to_flat();
    let rows = flat_demo_rows();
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
    // The shared inventory catalog carries the six lifecycle actions plus
    // Details; the terminal's compact footer selector offers the same
    // vocabulary in the same order.
    let menu = screen.showing("[1/7 ");
    assert!(menu.contains(t("svc.start")));
    screen.key(KeyCode::Right);
    screen.showing("[2/7 ");
    screen.key(KeyCode::Enter);
    let review = screen.showing(t("svc.confirm_stop_title"));
    assert!(review.contains("demo-failed.service"));
    assert!(review.contains(t("common.confirm")));
    screen.key(KeyCode::Esc);
    let cancelled = screen.showing("/ demo-failed");
    assert!(!cancelled.contains(t("svc.confirm_stop_title")));
    // The same read-only Details button that the desktop mounts also
    // appears in the cell-sized catalog for this exact active selection.
    screen.key(KeyCode::F(9));
    screen.showing("[1/7 ");
    screen.key(KeyCode::End);
    let details = screen.showing("[7/7 ");
    assert!(details.contains(t("common.details")));
    screen.key(KeyCode::Enter);
    let panel = screen.showing(t("dialog.service_details"));
    assert!(panel.contains("demo-failed.service"));
}

#[test]
fn process_page_motion_advances_one_body_viewport_instead_of_ten_rows() {
    let mut screen = Screen::demo(40, 8);
    screen.switch_to_flat();
    let rows = flat_demo_rows();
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
fn detail_sections_have_independent_scroll_and_escape_restores_navigation() {
    let mut screen = Screen::demo(56, 7);
    screen.focus_demo_process();
    screen.key(KeyCode::Enter);
    let close = format!("Esc {}", t("common.close"));
    let heading = |section| format!("zed · {}", process_details_section_label(section));
    let section_marker = |section| format!("· {}", process_details_section_label(section));
    let overview = heading(ProcessDetailsSection::Overview);
    let top = screen.showing(&overview);
    assert!(top.contains(&close));
    screen.key(KeyCode::PageDown);
    let scrolled = screen.until("a later overview page", |text, _| {
        text != top && text.contains(&overview)
    });
    assert!(!scrolled.contains("Alt+"));
    let [_, performance, command, insights] = ProcessDetailsSection::ALL;
    for section in [performance, command, insights] {
        screen.key(KeyCode::Tab);
        let marker = section_marker(section);
        let shown = screen.until(&heading(section), |text, _| {
            text.lines().any(|line| line.contains(&marker))
        });
        assert!(shown.contains(&close));
    }
    screen.key(KeyCode::Right);
    let overview_marker = section_marker(ProcessDetailsSection::Overview);
    let restored = screen.until(&overview, |text, _| {
        text.lines().any(|line| line.contains(&overview_marker))
            && text.contains(&format!("Esc {} · ←→/Tab", t("common.close")))
    });
    assert_eq!(
        restored
            .lines()
            .take(top.lines().count() - 1)
            .collect::<Vec<_>>()
            .join("\n"),
        top.lines()
            .take(top.lines().count() - 1)
            .collect::<Vec<_>>()
            .join("\n")
    );
    screen.key(KeyCode::Esc);
    screen.showing("4201");
    screen.key(KeyCode::Tab);
    let services = screen.until("selected services list", |text, _| {
        text.contains(&format!("[3 {}]", t("tab.services")))
            && text
                .lines()
                .any(|line| line.contains("NetworkManager.service"))
    });
    // The detail document is gone. The activity line still names the
    // selected process: that status is the shared shell's, not the
    // inspector's.
    assert!(!services.contains("PID: 4201"));
    screen.key(KeyCode::BackTab);
    // The activity line keeps naming the selected process, so the wait
    // keys on the active tab as well as the process row.
    let apps = screen.until("back on the applications list", |text, _| {
        text.contains(&format!("[2 {}]", t("tab.apps"))) && text.contains("4201")
    });
    assert!(apps.contains(t("tab.apps")));
}

#[test]
fn proposed_option_cannot_accept_enter_after_its_label_is_cut_off() {
    let mut screen = Screen::demo(80, 14);
    screen.focus_demo_process();
    screen.key(KeyCode::F(9));
    screen.until("full review option", |text, _| {
        text.lines()
            .any(|line| line.contains("[1/") && line.contains(t("proc.end_task")))
    });
    screen.terminal.backend_mut().resize(24, 10);
    let abbreviated = screen.until("only compact menu navigation", |text, _| {
        text.lines()
            .any(|line| line.starts_with("← 1/") && line.ends_with("Esc"))
    });
    assert!(!abbreviated.contains(&format!("y {}", t("common.confirm"))));
    screen.key(KeyCode::Enter);
    screen.terminal.backend_mut().resize(80, 14);
    let shown = screen.until("review still open", |text, _| {
        text.lines()
            .any(|line| line.contains("[1/") && line.contains(t("proc.end_task")))
    });
    assert!(shown.contains("4201"));
    assert!(!shown.contains(&format!("y {}", t("common.confirm"))));
    screen.key(KeyCode::Esc);
    let closed = screen.showing(&format!("F9 {}", t("common.actions")));
    assert!(!closed.contains("[1/"));
}

#[test]
fn startup_uses_the_same_action_review_and_cancel_keeps_the_selected_entry() {
    let mut screen = Screen::demo(80, 16);
    screen.showing("4201");
    screen.chord(KeyCode::Char('5'), KeyModifiers::ALT);
    let tab = format!("[5 {}]", t("tab.startup"));
    let startup = screen.until("selected startup", |text, _| {
        text.contains(&tab) && text.lines().any(|line| line.starts_with('▸'))
    });
    let selected = startup
        .lines()
        .find(|line| line.starts_with('▸'))
        .expect("selected startup row")
        .to_owned();
    screen.key(KeyCode::F(9));
    let preview = screen.showing("[1/1 ");
    assert!(preview.contains(&selected), "{preview}");
    assert!(!preview.contains(t("startup.confirm_toggle_title")));
    screen.key(KeyCode::Enter);
    screen.showing(t("startup.confirm_toggle_title"));
    screen.key(KeyCode::Esc);
    let restored = screen.showing(&format!("F9 {}", t("common.actions")));
    assert!(restored.contains(&selected));
}

#[test]
fn a_one_line_resize_does_not_lose_the_query_focus_or_submit_any_action() {
    let mut screen = Screen::demo(80, 14);
    screen.showing("4201");
    screen.key(KeyCode::Char('/'));
    screen.showing(t("search.processes"));
    screen.terminal.backend_mut().resize(42, 1);
    screen.showing(t("search.processes"));
    screen.send(Event::Paste("zed".into()));
    screen.showing("zed");
    screen.key(KeyCode::Esc);
    screen.terminal.backend_mut().resize(80, 14);
    let restored = screen.showing("gnome-shell");
    assert!(!restored.contains("/ zed"));
    screen.key(KeyCode::Char('q'));
    screen.until("normal quit works after closing editor", |_, view| {
        view.exit_requested()
    });
    assert!(screen.view.exit_requested());
}

#[test]
fn shared_chrome_routes_are_clickable_and_action_labels_survive_resize() {
    use taskmanager_application::AppPage;
    use unicode_width::UnicodeWidthStr;
    let mut screen = Screen::demo(120, 21);
    let services = page_help()
        .into_iter()
        .find(|entry| entry.page == AppPage::Services)
        .expect("Services route");
    let number = services.shortcut.strip_prefix("Alt+").expect("route key");
    let services_tab = format!("{number} {}", services.label);
    let first = screen.showing("Alt+");
    let strip = first.lines().next().expect("tab strip");
    let at = strip.find(&services_tab).expect("visible Services tab");
    screen.click(u16::try_from(strip[..at].width()).expect("column"), 0);
    screen.showing(&format!("[{services_tab}]"));
    screen.terminal.backend_mut().resize(32, 9);
    let compact = screen.until("compact shared tabs", |frame, _| {
        frame.lines().next().is_some_and(|line| {
            line.starts_with("Alt+") && line.width() <= 32 && !line.contains(t("tab.apps"))
        })
    });
    let strip = compact.lines().next().expect("compact tab strip");
    let at = strip.find(" 2").expect("compact Apps target");
    screen.click(u16::try_from(strip[..at].width() + 1).expect("column"), 0);
    screen.showing("4201");

    screen.terminal.backend_mut().resize(100, 18);
    screen.focus_demo_process();
    screen.key(KeyCode::Delete);
    let cancel = format!("[Esc {}]", t("common.cancel"));
    let ready = screen.showing(&format!("y {}", t("common.confirm")));
    assert!(!ready.contains("Alt+"));
    assert!(ready.contains(&cancel));
    screen.terminal.backend_mut().resize(48, 3);
    let blocked = screen.showing(t("empty.terminal_too_small"));
    assert!(!blocked.contains(t("common.confirm")));
    screen.key(KeyCode::Char('y'));
    screen.terminal.backend_mut().resize(100, 18);
    let restored = screen.showing(&cancel);
    let (y, line) = restored
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(&cancel))
        .expect("visible cancel button");
    let x = line.find(&cancel).expect("cancel button offset");
    screen.click(
        u16::try_from(line[..x].width() + 1).expect("column"),
        u16::try_from(y).expect("row"),
    );
    let apps = screen.showing("Alt+");
    assert!(apps.contains(t("demo.no_host_actions")));
    assert!(!apps.contains(&cancel));
}

#[test]
fn app_history_shows_shared_windows_and_cannot_refresh_disabled_replay() {
    let mut screen = Screen::demo(120, 24);
    screen.showing("4201");
    screen.chord(KeyCode::Char('7'), KeyModifiers::ALT);
    let disabled = t("history.application.disabled");
    let frame = screen.showing(disabled);
    assert!(frame.contains(t("history.application.title")));
    assert!(frame.contains(t("perf.replay.refresh")));
    for window in HistoryWindow::ALL {
        assert!(frame.contains(history_window_label(window)), "{frame}");
    }
    for key in [
        KeyCode::Char('1'),
        KeyCode::Char('2'),
        KeyCode::Char('3'),
        KeyCode::Char('w'),
        KeyCode::Char('f'),
        KeyCode::F(5),
        KeyCode::PageDown,
    ] {
        screen.key(key);
    }
    // A real route transition serializes all preceding key events. Return
    // to the same disabled history component; no fabricated rows or pending
    // refresh may survive it.
    screen.chord(KeyCode::Char('2'), KeyModifiers::ALT);
    screen.showing("4201");
    screen.chord(KeyCode::Char('7'), KeyModifiers::ALT);
    let still_disabled = screen.showing(disabled);
    assert_eq!(still_disabled, frame);
    assert!(!still_disabled.contains(t("history.application.refreshing")));
}

#[test]
fn narrow_performance_keeps_device_selection_and_switches_the_shared_gpu_chart() {
    let mut demo = Session::demo();
    demo.act(AppAction::SelectPage(AppPage::Performance));
    let initial = demo.view_model();
    let (gpu_index, gpu) = initial
        .sidebar_devices
        .iter()
        .enumerate()
        .find(|(_, device)| device.key.starts_with("gpu:"))
        .expect("demo GPU");
    let chart = ChartRow::main(ChartId::Headline);
    let initial_caption = chart.resolve(&initial, 40).heading;
    let mut screen = Screen::demo(40, 12);
    screen.showing("4201");
    screen.chord(KeyCode::Char('1'), KeyModifiers::ALT);
    let performance = screen.showing(&initial_caption);
    assert!(performance.contains(t("tab.performance")));
    screen.key(KeyCode::Home);
    for _ in 0..gpu_index {
        screen.key(KeyCode::Down);
    }
    demo.select_device(&gpu.key);
    let utilization = chart.resolve(&demo.view_model(), 40).heading;
    let selected = screen.showing(&utilization);
    let marker = selected
        .lines()
        .find(|line| line.starts_with('▸'))
        .expect("selected GPU");
    assert!(!marker.contains(t("common.cpu")));
    assert!(demo.cycle_gpu_chart_metric());
    let next = chart.resolve(&demo.view_model(), 40).heading;
    assert_ne!(next, utilization);
    screen.key(KeyCode::Char('g'));
    let updated = screen.showing(&next);
    assert!(updated.contains(marker), "{updated}");
    assert!(!updated.contains(&utilization));
}

#[test]
fn performance_resource_digits_select_the_shared_sidebar_rows() {
    let mut screen = Screen::demo(120, 24);
    screen.showing("4201");
    screen.chord(KeyCode::Char('1'), KeyModifiers::ALT);
    screen.showing(t("tab.performance"));
    screen.key(KeyCode::Char('2'));
    let memory = screen.until("second Performance resource", |frame, _| {
        frame
            .lines()
            .any(|line| line.starts_with('▸') && line.contains(t("common.memory")))
    });
    assert!(memory.contains(t("common.memory")));
    screen.key(KeyCode::Char('1'));
    assert!(
        screen
            .until("first Performance resource", |frame, _| {
                frame
                    .lines()
                    .any(|line| line.starts_with('▸') && line.contains(t("common.cpu")))
            })
            .contains(t("common.cpu"))
    );
}

#[test]
fn settings_f3_editor_uses_shared_device_identity_actions() {
    let mut screen = Screen::demo(100, 20);
    screen.showing("4201");
    screen.key(KeyCode::F(2));
    screen.showing(t("tab.settings"));
    screen.key(KeyCode::F(3));
    let cpu_row = format!("[x] {}", t("common.cpu"));
    let editor = screen.until("device editor rows", |frame, _| {
        frame.contains(&cpu_row) && frame.contains(&format!("[x] {}", t("common.memory")))
    });
    assert!(editor.contains(t("common.cpu")));
    assert!(editor.contains(t("common.memory")));
    screen.key(KeyCode::Down);
    screen.key(KeyCode::Char(' '));
    let hidden = screen.until("memory visibility toggled", |frame, _| {
        frame
            .lines()
            .any(|line| line.contains(&format!("[ ] {}", t("common.memory"))))
    });
    assert!(hidden.contains(t("sidebar.edit_devices")));
    screen.key(KeyCode::Char(' '));
    let shown = screen.until("memory visibility restored", |frame, _| {
        frame
            .lines()
            .any(|line| line.contains(&format!("[x] {}", t("common.memory"))))
    });
    assert!(shown.contains(t("common.memory")));
    screen.key(KeyCode::Left);
    let reordered = screen.until("memory moved above CPU", |frame, _| {
        frame
            .lines()
            .position(|line| line.contains(&format!("[x] {}", t("common.memory"))))
            .zip(
                frame
                    .lines()
                    .position(|line| line.contains(&format!("[x] {}", t("common.cpu")))),
            )
            .is_some_and(|(memory_row, cpu_row)| memory_row < cpu_row)
    });
    let cpu = reordered.find(t("common.cpu")).expect("CPU row");
    let memory = reordered.find(t("common.memory")).expect("memory row");
    assert!(memory < cpu, "left moves the focused row upward");
    screen.key(KeyCode::Enter);
    let performance = screen.showing(t("tab.performance"));
    assert!(performance.contains(t("common.memory")));
    screen.key(KeyCode::F(2));
    screen.showing(t("tab.settings"));
    screen.key(KeyCode::F(3));
    screen.showing(t("sidebar.edit_devices"));
    screen.key(KeyCode::Esc);
    assert!(
        screen
            .showing(t("tab.settings"))
            .contains(t("sidebar.edit_devices"))
    );
}

#[path = "terminal_r3_tests.rs"]
mod shared_routes;

#[path = "inspector_routes_tests.rs"]
mod inspector_routes;

#[path = "columns_routes_tests.rs"]
mod columns_routes;

#[path = "saved_views_routes_tests.rs"]
mod saved_views_routes;

#[path = "parity_tests.rs"]
mod parity;

#[path = "parity_workbench_tests.rs"]
mod parity_workbench;
