// test-intent: behavior
use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core};
use taskmanager_application::{AppAction, AppPage};
use taskmanager_theme::tokens::{FONT_RATIO_MICRO, UiSize};
use taskmanager_theme::{LightDark, ModePreference, Skin};

use super::{apply_session, bind_appearance, drive_session, mount_session};
use crate::bridge::{PageKind, SessionStatus};
use crate::theme_binding::FontBinding;
use crate::ui::ChromeMetrics;
use crate::ui::primitives::{chrome_metrics_context, read_metrics, scaled_extent};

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

#[test]
fn chrome_metrics_follow_theme_ui_size_ladder_monotonically() {
    let make = |sz: UiSize| {
        ChromeMetrics::from_size(sz, px(sz.control_height().0), px(12.0), px(220.0), true)
    };
    let small = make(UiSize::Small);
    let standard = make(UiSize::Standard);
    let large = make(UiSize::Large);

    assert_eq!(small.scale, 1.0);
    assert_eq!(standard.scale, UiSize::Standard.renderer_scale());
    assert_eq!(large.scale, UiSize::Large.renderer_scale());
    assert_eq!(standard, ChromeMetrics::standard());

    for (s, m, l) in [
        (small.scale, standard.scale, large.scale),
        (small.body_font.0, standard.body_font.0, large.body_font.0),
        (
            small.header_font.0,
            standard.header_font.0,
            large.header_font.0,
        ),
        (
            small.caption_font.0,
            standard.caption_font.0,
            large.caption_font.0,
        ),
        (
            small.micro_font.0,
            standard.micro_font.0,
            large.micro_font.0,
        ),
        (
            small.section_font.0,
            standard.section_font.0,
            large.section_font.0,
        ),
        (
            small.status_font.0,
            standard.status_font.0,
            large.status_font.0,
        ),
        (
            small.page_title_font.0,
            standard.page_title_font.0,
            large.page_title_font.0,
        ),
        (small.icon.0, standard.icon.0, large.icon.0),
    ] {
        assert!(
            s < m && m < l,
            "expected strictly increasing ladder: {s} < {m} < {l}"
        );
    }

    for (sz, metrics) in [
        (UiSize::Small, small),
        (UiSize::Standard, standard),
        (UiSize::Large, large),
    ] {
        assert_eq!(
            metrics.micro_font.0,
            sz.body_font_size().0 * FONT_RATIO_MICRO.0
        );
        assert_eq!(metrics.caption_font.0, sz.caption_font_size().0);
        assert_eq!(metrics.status_font.0, sz.header_font_size().0);
        assert_eq!(metrics.page_title_font.0, sz.page_title_font_size().0);
    }
}

#[component]
fn ScaledMetricProbe() -> impl IntoElement {
    let ctx = signal(ChromeMetrics::from_size(
        UiSize::Small,
        px(UiSize::Small.control_height().0),
        px(12.0),
        px(220.0),
        true,
    ));
    let memo = computed(move || ctx.get());
    provide_context(memo);
    let captured = chrome_metrics_context();
    assert_eq!(scaled_extent(captured, 44.0).0, 44.0);
    ctx.set(ChromeMetrics::standard());
    assert!(
        (scaled_extent(captured, 44.0).0 - 44.0 * UiSize::Standard.renderer_scale()).abs() < 0.01
    );
    assert_eq!(read_metrics(None), ChromeMetrics::standard());
    view()
}

#[test]
fn scaled_extent_tracks_provided_chrome_metrics_context() {
    let mut core = Core::new(ApproxTextEngine, size(px(200.0), px(100.0)));
    core.mount_root(&Root::of::<ScaledMetricProbe>());
    let _ = core.commit();
}
