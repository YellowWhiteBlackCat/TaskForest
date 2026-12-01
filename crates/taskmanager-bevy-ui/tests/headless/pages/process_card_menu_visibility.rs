//! test-intent: behavior
//!
//! The compact focus card's verb menu is a real measured popover. This file
//! owns the viewport-containment proof so the main card-lane suite stays
//! inside the per-file line budget.

use bevy::ecs::query::With;
use bevy::ecs::system::RunSystemOnce;
use bevy::ui::UiGlobalTransform;
use bevy::ui::prelude::ComputedNode;
use taskforest_core::core::process::{ProcessItem, ProcessLiveKey};
use taskmanager_ui_contract::presentation::card_flow::CardFlowAdmission;

use crate::app::FrontendTrack;
use crate::pages::processes::card_lane::{CardFlowBudget, ProcessAtomicCard};

use super::card_lane_tests::{measured_process_app, process};

#[test]
fn a_compact_focus_card_menu_is_fully_visible_in_the_window() {
    let items: Vec<ProcessItem> = (100..124)
        .map(|pid| process(pid, "compact-process", "Running"))
        .collect();
    let mut app = measured_process_app(720, 480, items);
    for _ in 0..4 {
        app.update();
    }
    assert!(matches!(
        app.world().resource::<CardFlowBudget>().admission,
        CardFlowAdmission::FocusCard { .. }
    ));
    app.world_mut()
        .run_system_once(
            |mut modal: bevy::ecs::system::ResMut<
                crate::pages::processes::menu::ProcessMenuModal,
            >,
             track: bevy::ecs::system::NonSend<FrontendTrack>,
             cards: bevy::ecs::system::Query<
                (bevy::ecs::entity::Entity, &ProcessAtomicCard),
                bevy::ecs::query::With<ProcessAtomicCard>,
            >,
             mut commands: bevy::ecs::system::Commands| {
                let (anchor, card_index) = cards.iter().next().expect("the focus card is mounted");
                modal.set_trigger(anchor);
                let index = track
                    .shell
                    .visible_processes()
                    .iter()
                    .position(|process| ProcessLiveKey::from_process(process).is_some())
                    .expect("the fixture has a live process row");
                assert_eq!(
                    card_index.0, index,
                    "the focus card paints the same live row the menu anchors to"
                );
                assert!(crate::pages::processes::menu::open_for_visible_index(
                    &mut modal,
                    &track.shell,
                    index
                ));
                commands.trigger(crate::menu_modal::MenuModalChanged::<
                    crate::pages::processes::menu::ProcessMenuCtx,
                >(true, std::marker::PhantomData));
            },
        )
        .expect("open the compact menu");
    for _ in 0..4 {
        app.update();
    }

    let world = app.world_mut();
    let (root, root_transform) = world
        .query_filtered::<(&ComputedNode, &UiGlobalTransform), With<crate::window::AppShellRoot>>()
        .iter(world)
        .next()
        .expect("the window shell is mounted");
    let viewport = root.size() * root.inverse_scale_factor();
    let root_center = root_transform.translation * root.inverse_scale_factor();
    let (node, transform) = world
        .query_filtered::<
            (&ComputedNode, &UiGlobalTransform),
            With<crate::menu_modal::MenuModalPopover>,
        >()
        .iter(world)
        .next()
        .expect("the compact menu is mounted");
    let size = node.size() * node.inverse_scale_factor();
    let center = transform.translation * node.inverse_scale_factor();
    let origin = bevy::math::Vec2::new(
        center.x - root_center.x + viewport.x * 0.5 - size.x * 0.5,
        viewport.y * 0.5 - (center.y - root_center.y) - size.y * 0.5,
    );
    assert!(
        origin.x >= -0.5
            && origin.y >= -0.5
            && origin.x + size.x <= viewport.x + 0.5
            && origin.y + size.y <= viewport.y + 0.5,
        "the 13-verb menu must stay inside 720x480: origin={origin:?} size={size:?} viewport={viewport:?}"
    );
}
