//! Cell host for the shared Saved Views workspace. No persistence or
//! clipboard reader lives here.

use nsh_core::element::on_key_with;
use nsh_core::keymap::OverFocused;
use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::{
    PageKind, SavedViewsAction, SavedViewsCopyOutcome, SavedViewsHostIntent, Session, ViewModel,
};
use taskmanager_nsh_surface::ui::saved_views::{SavedViewsLayout, review_fits, saved_views};

use super::Controls;
use super::controls::shortcut;

pub(super) fn inspector(controls: Controls, height: Points) -> impl IntoElement {
    let model = controls.model;
    let grid = controls.grid;
    saved_views(
        computed(move || model.with(|vm| vm.saved_views.clone())),
        SavedViewsLayout::Cells {
            columns: computed(move || grid.get().width),
            rows: computed(move || grid.get().body_height),
            height,
        },
        move |action| controls.saved_views_choice(action),
    )
}

pub(super) fn accepts_text(model: &ViewModel) -> bool {
    model
        .saved_views
        .as_deref()
        .is_some_and(|document| document.awaiting_import())
}

impl Controls {
    pub(super) fn saved_views_bindings(&self) -> impl IntoElement + use<> {
        let controls = self.clone();
        let model = self.model;
        when(
            move || {
                model.with(|vm| {
                    vm.saved_views.is_some() && !accepts_text(vm) && vm.overlay.is_none()
                })
            },
            move || {
                for key in ["up", "down", "home", "end", "enter"] {
                    let controls = controls.clone();
                    let mut options = shortcut();
                    options.repeat = matches!(key, "up" | "down");
                    if key == "enter" {
                        // Do not take Enter from a native button reached by Tab.
                        options.over_focused = OverFocused::Never;
                    }
                    on_key_with(key, options, move |stroke| {
                        controls.saved_views_key(stroke);
                    });
                }
            },
        )
    }

    pub(super) fn route_saved_views(&self, model: &ViewModel, key: &str) -> bool {
        if self.saved_views_key(key) {
            return true;
        }
        if key != "f4" {
            return false;
        }
        if model.settings.is_some() || (model.page == PageKind::Applications && !model.has_panel())
        {
            self.offset.set(0);
            self.apply(Session::open_saved_views);
        }
        true
    }

    pub(super) fn saved_views_key(&self, key: &str) -> bool {
        let document = self.model.with_untracked(|vm| vm.saved_views.clone());
        let Some(document) = document else {
            return false;
        };
        if let Some(action) = document.action_for_shortcut(key) {
            self.saved_views_choice(action);
        }
        true
    }

    fn saved_views_choice(&self, action: SavedViewsAction) {
        if matches!(
            action,
            SavedViewsAction::Apply(_) | SavedViewsAction::Select(_) | SavedViewsAction::Remove(_)
        ) {
            let grid = self.grid.get_untracked();
            if !self.model.with_untracked(|vm| {
                vm.saved_views
                    .as_deref()
                    .is_some_and(|document| review_fits(document, grid.width, grid.body_height))
            }) {
                return;
            }
        }
        let mut request = None;
        self.apply(|session| request = session.saved_views_action(action));
        // The shared import field accepts text the user supplies. Unlike
        // the desktop, the terminal never reads a system clipboard.
        if let Some(SavedViewsHostIntent::Export(lease, text)) = request {
            let controls = self.clone();
            self.task(async move {
                let outcome = if crate::clipboard::request(text).await {
                    SavedViewsCopyOutcome::Requested
                } else {
                    SavedViewsCopyOutcome::Failed
                };
                controls.apply(|session| session.finish_saved_views_export(lease, outcome));
            });
        }
    }
}
