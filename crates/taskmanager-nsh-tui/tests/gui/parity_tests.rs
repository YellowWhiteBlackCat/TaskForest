//! test-intent: behavior
//! TUI-0903 terminal interaction parity on the in-memory TestBackend.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use nsh_platform_tui::{AppOptions, AppView, CacheOptions, ColorDepth, Input, RunEvent};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{Event, KeyCode, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::style::Color;
use taskmanager_application::i18n::t;
use taskmanager_assets::product::NAME;
use unicode_width::UnicodeWidthStr;

use crate::profile::AsciiBackend;
use crate::root::app;
use crate::transport::translate_with_mouse;

use super::Screen;

fn selected_line(frame: &str) -> String {
    frame
        .lines()
        .find(|line| line.starts_with('▸'))
        .unwrap_or_default()
        .to_owned()
}

fn wheel(screen: &mut Screen, kind: MouseEventKind, row: u16) {
    screen.send(Event::Mouse(MouseEvent {
        kind,
        row,
        column: 4,
        modifiers: KeyModifiers::NONE,
    }));
}

#[test]
fn layout_presets_show_the_detail_sidebar_compact_chrome_and_survive_resize() {
    let mut screen = Screen::demo(80, 24);
    screen.focus_demo_process();
    let balanced = screen.showing(&format!("{NAME} ·"));
    assert!(!balanced.contains(t("prop.environment")));

    screen.key(KeyCode::F(7));
    let detail = screen.until("detail sidebar labels", |frame, _| {
        frame.contains(t("prop.environment")) && frame.contains(t("proc_insights.memory_maps"))
    });
    assert!(detail.contains(t("proc_insights.threads")));
    assert!(detail.contains(t("proc.fds")));
    assert!(detail.contains(t("proc_insights.unavailable")));
    assert!(detail.contains("zed") && detail.contains("4201"));
    assert!(selected_line(&detail).contains("4201"));

    screen.terminal.backend_mut().resize(40, 12);
    let narrow = screen.until("narrow viewport drops the whole sidebar", |frame, _| {
        !frame.contains(t("prop.environment"))
    });
    assert!(narrow.contains("4201"));
    screen.terminal.backend_mut().resize(80, 24);
    let restored = screen.showing(t("prop.environment"));
    assert!(selected_line(&restored).contains("4201"));

    screen.key(KeyCode::F(7));
    let compact = screen.until("compact chrome omits the heading", |frame, _| {
        !frame.contains(&format!("{NAME} ·")) && !frame.contains(t("prop.environment"))
    });
    assert!(compact.contains("4201"));

    screen.key(KeyCode::F(7));
    let balanced_again = screen.showing(&format!("{NAME} ·"));
    assert!(!balanced_again.contains(t("prop.environment")));
    assert!(balanced_again.contains("4201"));
}

#[test]
fn detail_sidebar_fits_both_reference_widths_without_overflow() {
    for (width, height) in [(80, 24), (160, 48)] {
        let mut screen = Screen::demo(width, height);
        screen.focus_demo_process();
        screen.key(KeyCode::F(7));
        let frame = screen.showing(t("prop.environment"));
        assert!(frame.contains("zed") && frame.contains("4201"));
        for line in frame.lines() {
            assert!(
                line.width() <= usize::from(width),
                "line exceeds {width} cells: {line:?}"
            );
        }
    }
}

#[test]
fn pause_shows_a_badge_and_toggles_back_to_live() {
    let mut screen = Screen::demo(80, 24);
    screen.showing("4201");
    screen.key(KeyCode::Char('p'));
    let paused = screen.showing(t("common.paused_badge"));
    assert!(paused.contains("4201"));
    screen.key(KeyCode::Char('p'));
    let live = screen.until("pause badge removed", |frame, _| {
        !frame.contains(t("common.paused_badge"))
    });
    assert!(live.contains("4201"));
}

#[test]
fn follow_keeps_the_selected_process_across_a_sort_reset() {
    let mut screen = Screen::demo(160, 48);
    screen.switch_to_flat();
    screen.key(KeyCode::Home);
    screen.key(KeyCode::Down);
    let target = screen.until("gnome-shell focused", |frame, _| {
        selected_line(frame).contains("1810")
    });
    assert!(target.contains("gnome-shell"));

    screen.chord(KeyCode::Char('F'), KeyModifiers::SHIFT);
    screen.key(KeyCode::Char('s'));
    let after_sort = screen.until("sort changed while follow kept selection", |frame, _| {
        frame != target && selected_line(frame).contains("1810")
    });
    assert!(after_sort.contains("gnome-shell"));

    screen.chord(KeyCode::Char('F'), KeyModifiers::SHIFT);
    screen.key(KeyCode::Char('s'));
    let unfollowed = screen.until("sort reset without follow", |frame, _| {
        frame != after_sort && !selected_line(frame).contains("1810")
    });
    assert!(unfollowed.contains("4201"));
}

#[cfg(target_os = "linux")]
#[test]
fn signal_shortcut_opens_the_typed_confirmation_and_cancel_keeps_the_target() {
    let mut screen = Screen::demo(120, 24);
    screen.focus_demo_process();
    screen.key(KeyCode::Char('k'));
    let menu = screen.showing(t("proc.send_sighup"));
    assert!(!menu.contains(t("confirm.process_title")));
    screen.key(KeyCode::Enter);
    let review = screen.showing(t("confirm.process_title"));
    assert!(review.contains("zed") && review.contains("4201"));
    let confirm = format!("y {}", t("common.confirm"));
    assert!(review.contains(&confirm));

    screen.terminal.backend_mut().resize(30, 8);
    let blocked = screen.showing(t("empty.terminal_too_small"));
    assert!(!blocked.contains(&confirm));
    screen.key(KeyCode::Char('y'));
    screen.terminal.backend_mut().resize(120, 24);
    let still_review = screen.showing(t("confirm.process_title"));
    assert!(still_review.contains(&confirm));
    screen.key(KeyCode::Esc);
    let cancelled = screen.until("signal review cancelled", |frame, _| {
        !frame.contains(t("confirm.process_title"))
    });
    assert!(cancelled.contains("4201"));

    screen.key(KeyCode::Char('k'));
    screen.showing(t("proc.send_sighup"));
    screen.key(KeyCode::Enter);
    screen.showing(t("confirm.process_title"));
    screen.key(KeyCode::Char('y'));
    let confirmed = screen.until("signal review consumed", |frame, _| {
        !frame.contains(t("confirm.process_title"))
    });
    assert!(confirmed.contains("4201"));
    assert!(!screen.view.exit_requested());
}

#[test]
fn mouse_click_wheel_and_resize_keep_selection_and_detail_scroll() {
    let mut screen = Screen::demo(80, 24);
    let initial = screen.showing("gnome-shell");
    let target = initial
        .lines()
        .find(|line| !line.starts_with('▸') && line.contains("1810"))
        .expect("unselected gnome-shell row")
        .to_owned();
    let y = initial
        .lines()
        .position(|line| line == target)
        .expect("row in viewport");
    screen.click(3, u16::try_from(y).expect("row"));
    let picked = screen.until("clicked row focused", |frame, _| {
        selected_line(frame).contains("1810")
    });
    assert!(picked.contains("gnome-shell"));

    screen.key(KeyCode::Enter);
    screen.showing(t("prop.overview"));
    screen.terminal.backend_mut().resize(80, 12);
    let narrow_top = screen.showing(t("prop.overview"));
    screen.key(KeyCode::Down);
    wheel(&mut screen, MouseEventKind::ScrollDown, 8);
    let scrolled = screen.until("wheel moved the document", |frame, _| frame != narrow_top);
    assert!(scrolled.contains(t("prop.overview")));

    screen.terminal.backend_mut().resize(40, 8);
    screen.showing(t("common.close"));
    screen.terminal.backend_mut().resize(80, 24);
    screen.showing(t("common.close"));
    screen.key(KeyCode::Esc);
    let restored = screen.until("panel closed and selection restored", |frame, _| {
        frame
            .lines()
            .any(|line| line.starts_with('▸') && line.contains("1810"))
    });
    assert!(selected_line(&restored).contains("1810"));
}

#[test]
fn mouse_capture_is_optional_at_the_transport_boundary() {
    let mouse = Event::Mouse(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        row: 4,
        column: 4,
        modifiers: KeyModifiers::NONE,
    });
    assert!(matches!(translate_with_mouse(mouse, false), RunEvent::Idle));
    let mouse = Event::Mouse(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        row: 4,
        column: 4,
        modifiers: KeyModifiers::NONE,
    });
    assert!(matches!(
        translate_with_mouse(mouse, true),
        RunEvent::Input(Input::Key { key, .. }) if key == "ArrowDown"
    ));
}

#[test]
fn terminal_help_lists_the_new_local_shortcuts() {
    let mut screen = Screen::demo(160, 48);
    screen.showing("4201");
    screen.key(KeyCode::F(1));
    let help = screen.showing(t("settings.keys_pages"));
    assert!(help.contains(&format!("p  {}", t("settings.keys_pause"))));
    assert!(help.contains(&format!("F  {}", t("common.follow"))));
    assert!(help.contains(&format!("k  {}", t("proc.signals"))));
}

struct ProfileScreen {
    view: AppView,
    terminal: Terminal<AsciiBackend<TestBackend>>,
    wake: Receiver<()>,
}

impl ProfileScreen {
    fn demo() -> Self {
        let (tx, wake) = sync_channel(1);
        let mut options = AppOptions::default();
        options.wake = Some(Arc::new(move || {
            let _ = tx.try_send(());
        }));
        options.cache = CacheOptions::off();
        options.capabilities.colors = ColorDepth::Monochrome;
        let mut view = AppView::new(options);
        view.on_error(|error| panic!("NSH engine error: {error}"));
        view.load(app(None, true)).expect("load demo");
        Self {
            view,
            terminal: Terminal::new(AsciiBackend::new(TestBackend::new(80, 24), true))
                .expect("terminal"),
            wake,
        }
    }
}

impl Drop for ProfileScreen {
    fn drop(&mut self) {
        self.view.stop();
    }
}

#[test]
fn monochrome_ascii_profile_strips_colors_and_non_ascii_cells() {
    let mut screen = ProfileScreen::demo();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut plain;
    loop {
        screen
            .view
            .draw_terminal(&mut screen.terminal)
            .expect("paint");
        let buffer = screen.terminal.backend().inner().buffer();
        plain = buffer
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        if plain.contains("4201") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "demo frame never painted under the profile: {plain}"
        );
        let due = screen
            .view
            .next_frame_deadline()
            .map_or(deadline, |due| due.min(deadline));
        let now = Instant::now();
        let _ = screen.wake.recv_timeout(due.saturating_duration_since(now));
    }
    let buffer = screen.terminal.backend().inner().buffer();
    for cell in &buffer.content {
        assert_eq!(cell.fg, Color::Reset, "monochrome cell kept fg color");
        assert_eq!(cell.bg, Color::Reset, "monochrome cell kept bg color");
        assert!(
            cell.symbol().is_ascii(),
            "ascii profile painted {:?}",
            cell.symbol()
        );
    }
    assert!(plain.contains("4201"));
}
