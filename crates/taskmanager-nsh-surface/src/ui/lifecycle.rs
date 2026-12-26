//! Bind one session to a mounted NSH tree. A desktop window or terminal
//! component runs the same bounded source drain and owner token policy.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::{computed, effect, set_interval, set_tokens};

use crate::bridge::{Session, SharedSession, ViewModel, borrow_session};
use crate::theme_binding::{AppearanceBinding, FontBinding};

/// Start either the real composition or the canonical no-I/O fixture.
#[must_use]
pub fn mount_session(demo: bool) -> (SharedSession, ViewModel) {
    let session = if demo {
        Session::demo()
    } else {
        Session::live_or_failed()
    };
    let initial = session.view_model();
    (Rc::new(RefCell::new(session)), initial)
}

/// Release the session lease before any reactive callback runs. A host can
/// clear an obsolete menu or synchronize native focus without reentrant borrows.
#[must_use]
pub fn apply_session(session: &SharedSession, change: impl FnOnce(&mut Session)) -> ViewModel {
    let mut owner = borrow_session(session);
    change(&mut owner);
    owner.view_model()
}

/// Engine-scoped cadence: demo never starts a clock or a collector. Dropping
/// the NSH root disposes the clock. Paused state still drains owner results.
pub fn drive_session(session: &SharedSession, publish: impl Fn(ViewModel) + 'static) {
    if !borrow_session(session).live_enabled() {
        return;
    }
    let session = session.clone();
    set_interval(Duration::from_secs(1), move || {
        let vm = apply_session(&session, Session::drain);
        publish(vm);
    });
}

/// Apply owner tokens per mount, not through a process-wide last-skin cache.
/// Only a change of a theme axis invalidates component tokens; row updates
/// and other unrelated view changes do not enumerate fonts or rebind colors.
/// `set_font_scale` is intentionally left untouched so OS accessibility zoom
/// composes cleanly with `ChromeMetrics` instead of double-scaling `UiSize`.
pub fn bind_appearance(appearance: impl Fn() -> AppearanceBinding + 'static, fonts: FontBinding) {
    let current = computed(appearance);
    effect(move || set_tokens(current.get().tokens(fonts)));
}

#[cfg(test)]
#[path = "../../tests/headless/ui_lifecycle_tests.rs"]
mod tests;
