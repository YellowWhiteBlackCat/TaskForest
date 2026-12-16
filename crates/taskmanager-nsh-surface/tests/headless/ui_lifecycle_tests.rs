// test-intent: behavior
use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core};
use taskmanager_application::{AppAction, AppPage};
use taskmanager_theme::{LightDark, ModePreference, Skin};

use super::{apply_session, bind_appearance, drive_session, mount_session};
use crate::bridge::{PageKind, SessionStatus};
use crate::theme_binding::FontBinding;

#[test]
fn fixture_transition_releases_owner_and_uses_real_page_projection() {
    let (session, original) = mount_session(true);
    assert_eq!(original.status, SessionStatus::Demo);
    assert_eq!(original.page, PageKind::Applications);
    let after = apply_session(&session, |state| {
        state.act(AppAction::SelectPage(AppPage::Services))
    });
    assert_eq!(after.page, PageKind::Services);
    assert!(!after.services.is_empty());
    assert!(session.try_borrow_mut().is_ok());
}

#[component]
fn FixtureRoot() -> impl IntoElement {
    let (session, initial) = mount_session(true);
    let vm = apply_session(&session, |state| {
        for _ in 0..Skin::ALL.len() {
            if state.view_model().appearance.skin == Skin::Kde {
                break;
            }
            state.cycle_skin();
        }
        for _ in 0..4 {
            if state.view_model().appearance.mode == ModePreference::Explicit(LightDark::Dark) {
                break;
            }
            state.cycle_mode();
        }
    });
    assert_ne!(vm.appearance, initial.appearance);
    bind_appearance(move || vm.appearance.clone(), FontBinding::HostCells);
    drive_session(&session, |_| panic!("demo must not schedule a live drain"));
    view()
}

#[test]
fn two_mounts_on_one_engine_thread_each_receive_the_owner_palette() {
    let mut old_tokens = None;
    for _ in 0..2 {
        let mut core = Core::new(ApproxTextEngine, size(px(200.0), px(100.0)));
        core.mount_root(&Root::of::<FixtureRoot>());
        let _ = core.commit();
        let palette = core.tokens();
        let background = palette
            .color("background")
            .expect("shared mount installed owner colors");
        assert_eq!(
            background.light, background.dark,
            "explicit dark is not OS-dependent"
        );
        if let Some(previous) = old_tokens {
            assert_eq!(background, previous);
        }
        old_tokens = Some(background);
    }
}
