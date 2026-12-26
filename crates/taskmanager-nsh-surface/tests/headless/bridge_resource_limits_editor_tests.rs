//! Behavior and mounted-UI tests for the NSH cgroup-v2 resource-limits
//! editor: observed ceilings prefill, only changed dimensions are submitted,
//! invalid drafts never reach a platform effect, and the shared editor mounts
//! its inputs and Apply control.

use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, MountItem};
use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::process_telemetry::{LimitValue, ResourceGroupCpuLimit};
use taskmanager_application::PlatformEffect;
use taskmanager_shell::presentation::bytes;

use super::{ResourceLimitField, ResourceLimitsAction, ResourceLimitsView, Session};
use crate::ui::resource_limits::editor;

fn ready_view(session: &Session) -> ResourceLimitsView {
    session
        .view_model()
        .resource_limits
        .expect("resource limits editor is active")
}

fn opened_demo() -> Session {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.open_resource_limits();
    session
}

#[test]
fn resource_limits_editor_prefills_observed_ceilings_and_submits_only_edited_fields() {
    let mut session = opened_demo();
    let view = ready_view(&session);
    assert_eq!(view.drafts.memory_max, bytes(1024 * 1024 * 1024));
    assert_eq!(view.drafts.memory_high, bytes(768 * 1024 * 1024));
    assert_eq!(view.drafts.cpu_max, precise_percent_text(150.0));
    assert_eq!(view.drafts.pids_max, "64");
    assert!(
        !view.apply,
        "an untouched snapshot never synthesizes a write"
    );
    assert!(session.resource_limits_effect().is_none());

    let stamp = view.ready.expect("observed snapshot stamp");
    session.resource_limits_action(ResourceLimitsAction::Edit(
        stamp,
        ResourceLimitField::MemoryHigh,
        "900M".to_owned(),
    ));
    let view = ready_view(&session);
    assert!(view.apply);
    let Some(PlatformEffect::ResourceGroupControl(request)) = session.resource_limits_effect()
    else {
        panic!("validated edit builds one resource-group write");
    };
    assert_eq!(request.target.pid, 4201);
    assert_eq!(request.limits.memory, None);
    assert_eq!(
        request.limits.memory_high,
        Some(LimitValue::Value(900 * 1024 * 1024))
    );
    assert_eq!(request.limits.cpu, None);
    assert_eq!(request.limits.processes, None);
}

#[test]
fn resource_limits_editor_validates_each_dimension_and_stale_actions_are_ignored() {
    let mut session = opened_demo();
    let view = ready_view(&session);
    let stamp = view.ready.expect("observed snapshot stamp");
    session.resource_limits_action(ResourceLimitsAction::Edit(
        stamp,
        ResourceLimitField::CpuMax,
        "not-a-percent".to_owned(),
    ));
    let view = ready_view(&session);
    assert!(!view.apply);
    assert!(view.draft_notice.is_some());
    assert!(session.resource_limits_effect().is_none());

    session.resource_limits_action(ResourceLimitsAction::Edit(
        stamp,
        ResourceLimitField::CpuMax,
        "200%".to_owned(),
    ));
    session.resource_limits_action(ResourceLimitsAction::Edit(
        stamp,
        ResourceLimitField::MemoryMax,
        "max".to_owned(),
    ));
    session.resource_limits_action(ResourceLimitsAction::Edit(
        stamp,
        ResourceLimitField::PidsMax,
        "max".to_owned(),
    ));
    let Some(PlatformEffect::ResourceGroupControl(request)) = session.resource_limits_effect()
    else {
        panic!("validated edits build one combined write");
    };
    assert_eq!(request.limits.memory, Some(LimitValue::Unlimited));
    assert_eq!(
        request.limits.cpu,
        Some(ResourceGroupCpuLimit {
            quota: LimitValue::Value(200_000),
            period_micros: 100_000,
        })
    );
    assert_eq!(request.limits.processes, Some(LimitValue::Unlimited));

    session.close_resource_limits();
    session.resource_limits_action(ResourceLimitsAction::Edit(
        stamp,
        ResourceLimitField::MemoryHigh,
        "1G".to_owned(),
    ));
    assert!(session.view_model().resource_limits.is_none());
    assert!(session.resource_limits_effect().is_none());
}

#[component]
fn ResourceLimitsFixture() -> impl IntoElement {
    let session = opened_demo();
    let model = session.view_model().resource_limits;
    editor(computed(move || model.clone()), |_| {}, |_| {})
}

#[test]
fn actual_shared_resource_limits_editor_mounts_fields_and_explicit_apply() {
    let mut core = Core::new(ApproxTextEngine, size(px(710.0), px(560.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::of::<ResourceLimitsFixture>());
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
    for expected in [
        "nsh-resource-limits-memory-max",
        "nsh-resource-limits-memory-high",
        "nsh-resource-limits-cpu-max",
        "nsh-resource-limits-pids-max",
        "nsh-resource-limits-apply",
        "nsh-resource-limits-close",
    ] {
        assert!(
            identities.iter().any(|id| id.as_ref() == expected),
            "editor mounts {expected}: {identities:?}"
        );
    }
}
