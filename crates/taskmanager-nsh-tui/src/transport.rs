//! Crossterm owns only the terminal's lifetime and input translation.
//! NSH's standalone runner owns the event loop, resize, deadlines and paint.

use std::cell::RefCell;
use std::io::{self, IsTerminal};
use std::rc::Rc;

use nsh_platform_tui::{
    AppOptions, AppView, CacheOptions, ColorDepth, Input, Modifiers, MouseButton, MouseInput,
    MouseKind, RunEvent, run_app,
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

use crate::clipboard::ClipboardQueue;
use crate::root::app;

/// Arm restoration *before* applying the optional modes: a partial setup
/// error, engine error or interrupted read takes the same cleanup path.
struct Screen;

impl Screen {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let guard = Self;
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            EnableBracketedPaste,
            EnableMouseCapture,
            EnableFocusChange
        )?;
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

pub(super) fn run(app_id: Option<String>, demo: bool) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "interactive mode requires a terminal; use --snapshot 80 24 for a text frame",
        ));
    }
    let mut options = AppOptions::default();
    options.cache = CacheOptions::off();
    if std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty()) {
        options.capabilities.colors = ColorDepth::Monochrome;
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
    let _screen = Screen::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    view.load(app(app_id, demo))?;
    run_app(&mut terminal, &mut view, |timeout| {
        if let Some(error) = failure.borrow_mut().take() {
            return Err(error);
        }
        clipboard.write_next(io::stdout());
        if event::poll(timeout)? {
            event::read().map(translate)
        } else {
            Ok(RunEvent::Idle)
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
    let input = match event {
        Event::FocusGained => Input::Focus(true),
        Event::FocusLost => Input::Focus(false),
        Event::Resize(_, _) => return RunEvent::Redraw,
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
