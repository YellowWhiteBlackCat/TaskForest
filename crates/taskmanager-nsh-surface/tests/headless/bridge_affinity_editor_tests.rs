// test-intent: behavior
use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, MountItem};
use taskforest_contract::RequestId;
use taskmanager_application::{PlatformEffect, ProcessAffinityReady, ProcessAffinityState};
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

use super::{AffinityAction, Session};
use crate::ui::affinity::editor;

fn accept_mask(session: &mut Session, id: RequestId, cpus: Vec<u32>) {
    let target = session
        .shell
        .selected_process_identity()
        .expect("fixture target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessAffinity(Some(ProcessAffinityState::Ready(
            ProcessAffinityReady {
                request_id: id,
                target,
                cpus,
            },
        ))),
    );
}

#[test]
fn affinity_seeds_observed_cpu_chips_and_does_not_submit_an_untouched_mask() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.open_affinity();
    accept_mask(&mut session, RequestId::MIN, vec![2, 7]);
    let ready = session.view_model().affinity.expect("ready");
    assert_eq!(ready.draft, "2,7");
    assert!(
        ready
            .chips
            .iter()
            .any(|chip| chip.cpu == 7 && chip.selected)
    );
    assert!(!ready.apply);
    assert!(session.affinity_effect().is_none());
    let stamp = ready.ready.expect("frozen mask");
    session.affinity_action(AffinityAction::Toggle(stamp, 2));
    let Some(PlatformEffect::ProcessAffinityControl(effect)) = session.affinity_effect() else {
        panic!("explicit chip edit admits validated write");
    };
    assert_eq!(effect.cpus, [7]);
    session.affinity_action(AffinityAction::Toggle(stamp, 7));
    assert!(!session.view_model().affinity.expect("empty edit").apply);
    assert!(session.affinity_effect().is_none());
}

#[test]
fn a_stale_affinity_button_cannot_edit_a_new_read_even_for_the_same_process() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.open_affinity();
    accept_mask(&mut session, RequestId::MIN, vec![1, 2]);
    let old = session
        .view_model()
        .affinity
        .expect("ready")
        .ready
        .expect("request");
    session.affinity_action(AffinityAction::Edit(old, "2".to_owned()));
    accept_mask(
        &mut session,
        RequestId::new(2).expect("request"),
        vec![1, 2, 8],
    );
    session.affinity_action(AffinityAction::Edit(old, "1".to_owned()));
    session.affinity_action(AffinityAction::Toggle(old, 1));
    assert_eq!(session.view_model().affinity.expect("ready").draft, "1,2,8");
    assert!(session.affinity_effect().is_none());
}

#[component]
fn AffinityFixture() -> impl IntoElement {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.open_affinity();
    accept_mask(&mut session, RequestId::MIN, vec![0, 1, 7]);
    let model = session.view_model().affinity;
    editor(computed(move || model.clone()), None, |_| {}, |_| {})
}

#[test]
fn actual_shared_editor_mount_reaches_mask_chips_and_explicit_apply() {
    let mut core = Core::new(ApproxTextEngine, size(px(710.0), px(420.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::of::<AffinityFixture>());
    let identities: Vec<_> = core
        .commit()
        .expect("mount update")
        .items
        .into_iter()
        .filter_map(|node| match node {
            MountItem::ViewProps { props, .. } => props.test_id,
            _ => None,
        })
        .collect();
    assert!(
        identities
            .iter()
            .any(|id| id.as_ref() == "nsh-affinity-cpu-7")
    );
    assert!(
        identities
            .iter()
            .any(|id| id.as_ref() == "nsh-affinity-apply")
    );
    assert!(
        identities
            .iter()
            .any(|id| id.as_ref() == "nsh-affinity-close")
    );
}
