//! Crossterm owns only the terminal's lifetime and input translation.
//! NSH's standalone runner owns the event loop, resize, deadlines and paint.

use std::cell::RefCell;
use std::io::{self, IsTerminal};
use std::rc::Rc;
#[cfg(unix)]
use std::sync::Arc;
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};

use nsh_platform_tui::{
    AppOptions, AppView, CacheOptions, Input, Modifiers, MouseButton, MouseInput, MouseKind,
    RunEvent, run_app,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
    MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

use taskmanager_nsh_surface::theme_binding;

#[cfg(unix)]
use signal_hook::{SigId, consts::SIGTERM, flag, low_level};

use crate::capture::CaptureReceipt;
use crate::clipboard::ClipboardQueue;
use crate::profile::{AsciiBackend, GlyphMode, MouseMode, TerminalProfile};
use crate::root::app;

/// Arm restoration *before* applying the optional modes: a partial setup
/// error, engine error or interrupted read takes the same cleanup path.
struct Screen;

impl Screen {
    fn enter(mouse: bool) -> io::Result<Self> {
        enable_raw_mode()?;
        let guard = Self;
        if mouse {
            execute!(
                io::stdout(),
                EnterAlternateScreen,
                EnableBracketedPaste,
                EnableMouseCapture,
                EnableFocusChange
            )?;
        } else {
            execute!(
                io::stdout(),
                EnterAlternateScreen,
                EnableBracketedPaste,
                EnableFocusChange
            )?;
        }
        Ok(guard)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            DisableFocusChange,
            DisableMouseCapture,
            DisableBracketedPaste,
            Show,
            LeaveAlternateScreen
        );
    }
}

/// One request bit for the process-owned terminal session. The handler
/// never paints, touches the terminal, or stops the engine itself.
struct Shutdown {
    #[cfg(unix)]
    requested: Arc<AtomicBool>,
    #[cfg(unix)]
    registration: SigId,
}

impl Shutdown {
    #[cfg(unix)]
    fn register() -> io::Result<Self> {
        let requested = Arc::new(AtomicBool::new(false));
        let registration = flag::register(SIGTERM, Arc::clone(&requested))?;
        Ok(Self {
            requested,
            registration,
        })
    }

    fn status(&self) -> Option<i32> {
        #[cfg(unix)]
        if self.requested.load(Ordering::Relaxed) {
            return Some(128 + SIGTERM);
        }
        None
    }
}

#[cfg(unix)]
impl Drop for Shutdown {
    fn drop(&mut self) {
        // The standalone binary exits immediately after the session ends.
        low_level::unregister(self.registration);
    }
}

pub(super) fn run(app_id: Option<String>, demo: bool) -> io::Result<i32> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "interactive mode requires a terminal; use --snapshot 80 24 for a text frame",
        ));
    }
    // Hook registration must succeed before touching raw mode. Leave
    // before opening the terminal if the request was already delivered.
    #[cfg(unix)]
    let shutdown = Shutdown::register()?;
    #[cfg(not(unix))]
    let shutdown = Shutdown {};
    if let Some(status) = shutdown.status() {
        return Ok(status);
    }
    let result = run_surface(app_id, demo, &shutdown);
    // run_surface has stopped the engine and released the Screen guard.
    shutdown.status().map_or_else(|| result.map(|()| 0), Ok)
}

fn run_surface(app_id: Option<String>, demo: bool, shutdown: &Shutdown) -> io::Result<()> {
    let profile = TerminalProfile::resolve();
    let mut options = AppOptions::default();
    options.cache = CacheOptions::off();
    options.capabilities.colors = profile.color.depth();
    // The capture harness asks for one appearance through `TM_SKIN`; the
    // shared surface owns the theme vocabulary, so the frame and the receipt
    // describe the same palette.
    if let Some(appearance) = theme_binding::forced_appearance() {
        options.appearance = appearance;
    }
    let clipboard = ClipboardQueue::bind(
        &options.host,
        !demo && std::env::var_os("TERM").is_none_or(|term| term != "dumb"),
    );
    let mut view = AppView::new(options);
    let failure = Rc::new(RefCell::new(None));
    let on_error = failure.clone();
    view.on_error(move |error| {
        on_error
            .borrow_mut()
            .replace(io::Error::other(error.to_owned()));
    });
    let mouse = profile.mouse == MouseMode::On;
    let _screen = Screen::enter(mouse)?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(AsciiBackend::new(
        backend,
        profile.glyphs == GlyphMode::Ascii,
    ))?;
    view.load(app(app_id, demo))?;
    let receipt = CaptureReceipt::new(demo, profile);
    run_app(&mut terminal, &mut view, |timeout| {
        if shutdown.status().is_some() {
            return Ok(RunEvent::Exit);
        }
        if let Some(error) = failure.borrow_mut().take() {
            return Err(error);
        }
        // `run_app` draws before it polls, so the first poll is the first
        // opportunity to receipt a fully flushed frame.
        receipt.borrow_mut().mark_painted()?;
        clipboard.write_next(io::stdout());
        // NSH supplies a bounded wait. A request during a write, poll,
        // or read (including an interrupted call) converges on Exit.
        let input = event::poll(timeout).and_then(|ready| {
            if ready {
                event::read().map(|event| {
                    if mouse {
                        translate(event)
                    } else {
                        translate_with_mouse(event, false)
                    }
                })
            } else {
                Ok(RunEvent::Idle)
            }
        });
        if shutdown.status().is_some() {
            Ok(RunEvent::Exit)
        } else {
            input
        }
    })
}

fn modifiers(keys: KeyModifiers) -> Modifiers {
    Modifiers {
        ctrl: keys.contains(KeyModifiers::CONTROL),
        alt: keys.contains(KeyModifiers::ALT),
        shift: keys.contains(KeyModifiers::SHIFT),
        cmd: keys.intersects(KeyModifiers::SUPER | KeyModifiers::META),
        ..Modifiers::default()
    }
}

fn key(event: KeyEvent) -> Option<Input> {
    let mut modifiers = modifiers(event.modifiers);
    let key = match event.code {
        KeyCode::Backspace => "Backspace".to_owned(),
        KeyCode::Delete => "Delete".to_owned(),
        KeyCode::Enter => "Enter".to_owned(),
        KeyCode::Esc => "Escape".to_owned(),
        KeyCode::Up => "ArrowUp".to_owned(),
        KeyCode::Down => "ArrowDown".to_owned(),
        KeyCode::Left => "ArrowLeft".to_owned(),
        KeyCode::Right => "ArrowRight".to_owned(),
        KeyCode::Home => "Home".to_owned(),
        KeyCode::End => "End".to_owned(),
        KeyCode::PageUp => "PageUp".to_owned(),
        KeyCode::PageDown => "PageDown".to_owned(),
        KeyCode::Tab => "Tab".to_owned(),
        KeyCode::BackTab => {
            modifiers.shift = true;
            "Tab".to_owned()
        }
        KeyCode::F(n) => format!("F{n}"),
        KeyCode::Char(c) if !c.is_control() => c.to_string(),
        _ => return None,
    };
    Some(match event.kind {
        KeyEventKind::Repeat => Input::KeyRepeat { key, modifiers },
        kind => Input::Key {
            key,
            modifiers,
            release: kind == KeyEventKind::Release,
        },
    })
}

fn button(button: event::MouseButton) -> MouseButton {
    match button {
        event::MouseButton::Left => MouseButton::Left,
        event::MouseButton::Right => MouseButton::Right,
        event::MouseButton::Middle => MouseButton::Middle,
    }
}

fn mouse(event: MouseEvent) -> Input {
    let mut pointer = MouseInput::default();
    pointer.column = event.column;
    pointer.row = event.row;
    pointer.modifiers = modifiers(event.modifiers);
    pointer.kind = match event.kind {
        MouseEventKind::Down(which) => MouseKind::Down(button(which)),
        MouseEventKind::Up(which) => MouseKind::Up(button(which)),
        MouseEventKind::Drag(_) | MouseEventKind::Moved => MouseKind::Move,
        // Lists and detail documents follow the shared selection/offset,
        // not a second toolkit scroll offset on top of the bounded rows.
        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
            let up = event.kind == MouseEventKind::ScrollUp;
            return Input::Key {
                key: if up { "ArrowUp" } else { "ArrowDown" }.to_owned(),
                modifiers: pointer.modifiers,
                release: false,
            };
        }
        MouseEventKind::ScrollLeft => MouseKind::Wheel { x: -1, y: 0 },
        MouseEventKind::ScrollRight => MouseKind::Wheel { x: 1, y: 0 },
    };
    Input::Mouse(pointer)
}

pub(super) fn translate(event: Event) -> RunEvent {
    translate_with_mouse(event, true)
}

/// Translate terminal input, dropping pointer events when mouse capture was
/// disabled for this run so the terminal keeps its native selection.
pub(super) fn translate_with_mouse(event: Event, mouse_enabled: bool) -> RunEvent {
    let input = match event {
        Event::FocusGained => Input::Focus(true),
        Event::FocusLost => Input::Focus(false),
        Event::Resize(_, _) => return RunEvent::Redraw,
        Event::Mouse(_) if !mouse_enabled => return RunEvent::Idle,
        Event::Mouse(event) => mouse(event),
        Event::Paste(mut text) => {
            // Keep bracketed paste atomic. Never turn pasted newlines into
            // Enter presses or replay arbitrary escapes as commands.
            text.retain(|c| !c.is_control());
            Input::Paste(text)
        }
        Event::Key(event)
            if event.kind == KeyEventKind::Press
                && event.code == KeyCode::Char('c')
                && event.modifiers == KeyModifiers::CONTROL =>
        {
            return RunEvent::Exit;
        }
        Event::Key(event) => match key(event) {
            Some(input) => input,
            None => return RunEvent::Idle,
        },
    };
    RunEvent::Input(input)
}
