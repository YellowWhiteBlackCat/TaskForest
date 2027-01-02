//! Terminal-only interaction state: pause rendering, follow selection,
//! layout presets and the signal-menu shortcut. Every fact painted under
//! these controls still comes from the shared session projection.

use std::rc::Rc;

use taskmanager_application::AppAction;
use taskmanager_nsh_surface::bridge::{PageKind, Session, ViewModel};
use taskmanager_nsh_surface::ui::lifecycle::apply_session;
use taskmanager_shell::ProcessRowId;

use super::super::Controls;
use super::super::layout;
use super::super::menu::Menu;
use super::super::row_identity;

impl Controls {
    /// Publish one scheduled session projection unless rendering is paused.
    pub(in crate::root) fn publish_live(&self, fresh: ViewModel) {
        let mut pending = self.pending.get_untracked();
        let accepted = layout::gate_live(self.paused.get_untracked(), Rc::new(fresh), &mut pending);
        self.pending.set(pending);
        if let Some(fresh) = accepted {
            let fresh = self.restore_follow((*fresh).clone());
            self.publish(fresh);
        }
    }

    /// Apply one local action and keep the followed process selected when
    /// the action resets the shared table cursor (sort/filter/reorder).
    pub(in crate::root) fn apply_following(&self, change: impl FnOnce(&mut Session)) {
        let target = self.follow_target.get_untracked();
        let fresh = apply_session(&self.session, change);
        let fresh = if self.follow.get_untracked() {
            restore_row(self, fresh, target)
        } else {
            fresh
        };
        self.publish(fresh);
    }

    /// Record the focused process identity for follow mode, or clear it.
    pub(in crate::root) fn record_follow_target(&self, fresh: &ViewModel) {
        if !self.follow.get_untracked() {
            self.follow_target.set(None);
            return;
        }
        let target = (fresh.page == PageKind::Applications)
            .then(|| {
                fresh
                    .rows
                    .iter()
                    .find(|row| row.focused)
                    .and_then(row_identity)
            })
            .flatten();
        self.follow_target.set(target);
    }

    fn restore_follow(&self, fresh: ViewModel) -> ViewModel {
        if !self.follow.get_untracked() {
            return fresh;
        }
        let target = self.follow_target.get_untracked();
        restore_row(self, fresh, target)
    }

    /// Toggle host rendering pause and the shared telemetry refresh policy.
    pub(in crate::root) fn toggle_pause(&self) {
        let next = !self.paused.get_untracked();
        self.paused.set(next);
        if next {
            self.apply(|session| session.act(AppAction::TogglePause));
            return;
        }
        let mut pending = self.pending.get_untracked();
        let buffered = layout::resume_live(&mut pending);
        self.pending.set(pending);
        self.apply(|session| session.act(AppAction::TogglePause));
        if let Some(fresh) = buffered {
            let fresh = self.restore_follow((*fresh).clone());
            self.publish(fresh);
        }
    }

    /// Cycle the host presentation preset.
    pub(in crate::root) fn cycle_layout(&self) {
        self.layout.set(self.layout.get_untracked().next());
    }

    /// Toggle follow-selected-process for the Applications table.
    pub(in crate::root) fn toggle_follow(&self) {
        if self.follow.get_untracked() {
            self.follow.set(false);
            self.follow_target.set(None);
            return;
        }
        let target = self.model.with_untracked(|model| {
            (model.page == PageKind::Applications)
                .then(|| {
                    model
                        .rows
                        .iter()
                        .find(|row| row.focused)
                        .and_then(row_identity)
                })
                .flatten()
        });
        self.follow.set(true);
        self.follow_target.set(target);
    }

    /// Open the existing action review directly at the signal group.
    pub(in crate::root) fn open_signal_menu(&self) {
        let model = self.model.get_untracked();
        if model.page != PageKind::Applications || self.pick_blocked(&model) {
            return;
        }
        let grid = self.grid.get_untracked();
        self.menu.set(
            self.frame
                .with_untracked(|frame| Menu::open_signals(&model, frame, grid)),
        );
    }
}

fn restore_row(controls: &Controls, fresh: ViewModel, target: Option<ProcessRowId>) -> ViewModel {
    let Some(target) = target else {
        return fresh;
    };
    if fresh.page != PageKind::Applications
        || fresh
            .rows
            .iter()
            .any(|row| row.focused && row_identity(row) == Some(target))
    {
        return fresh;
    }
    let Some(row) = fresh
        .rows
        .iter()
        .find(|row| row_identity(row) == Some(target))
        .cloned()
    else {
        return fresh;
    };
    apply_session(&controls.session, |session| {
        let _ = session.select_process_row(&row);
    })
}
