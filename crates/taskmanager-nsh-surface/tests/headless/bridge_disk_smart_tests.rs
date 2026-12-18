// test-intent: behavior
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent};
use taskforest_core::core::identity::DeviceGeneration;
use taskforest_core::core::metrics::{DiskMetrics, SmartAvailability, SystemSnapshot};
use taskforest_core::core::smart::SmartSelfTestSupport;
use taskmanager_application::i18n::{Language, t, with_language};
use taskmanager_application::{AppAction, AppPage};
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
use unicode_width::UnicodeWidthStr;

use super::{Session, SmartAction, SmartEvidence, SmartFactKind, SmartLease, SmartTone};
use crate::bridge::{EventCenterIntent, ViewModel};
use crate::snapshot::body_rows_at;
use crate::theme_binding::tokens;
use crate::ui::performance::smart::{SmartRow, smart_entry, smart_inspector, terminal_smart_row};

fn current_snapshot(session: &Session) -> SystemSnapshot {
    session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .expect("demo snapshot")
        .clone()
}

fn publish(session: &mut Session, snapshot: SystemSnapshot) {
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Snapshot(Box::new(Some(snapshot))),
    );
}

fn fixture(change: impl FnOnce(&mut DiskMetrics)) -> (Session, SmartLease) {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    let mut snapshot = current_snapshot(&session);
    let disk = &mut snapshot.disks[0];
    disk.device_generation = DeviceGeneration::INITIAL;
    change(disk);
    let key = format!("disk:{}", disk.device_id);
    publish(&mut session, snapshot);
    session.select_device(&key);
    let entry = session.view_model().smart_entry.expect("SMART entry");
    (session, entry)
}

fn report(disk: &mut DiskMetrics) {
    disk.smart_availability = SmartAvailability::Available;
    disk.smart_temperature_c = Some(41.0);
    disk.smart_temp_critical_c = Some(80.0);
    disk.smart_temperature_sensors_c = vec![f32::NAN, 37.0];
    disk.smart_percent_used = Some(112.0);
    disk.smart_available_spare_pct = Some(5.0);
    disk.smart_available_spare_threshold_pct = Some(10.0);
    disk.smart_power_on_hours = Some(9000);
    disk.smart_unsafe_shutdowns = Some(0);
    disk.smart_critical_warning = Some(true);
}

#[test]
fn smart_read_only_uses_owner_markers_and_keeps_the_device_after_close() {
    let (mut session, entry) = fixture(report);
    let selected = session.view_model().selected_device;
    session.smart_action(SmartAction::Open(entry));
    let model = session.view_model();
    assert!(model.has_panel());
    assert!(model.overlay.is_none());
    let details = model.smart_details.as_ref().expect("inspection facts");
    let SmartEvidence::Readout { facts, alert } = &details.evidence else {
        panic!("SMART target should still be present");
    };
    let fact = |kind| {
        facts
            .iter()
            .find(|fact| fact.kind == kind)
            .expect("fact from owner")
    };
    assert_eq!(fact(SmartFactKind::Temperature).value, "41 °C");
    assert_eq!(fact(SmartFactKind::CriticalTemperature).value, "80 °C");
    assert_eq!(fact(SmartFactKind::Sensor(1)).value, "37 °C");
    assert!(
        facts
            .iter()
            .all(|fact| fact.kind != SmartFactKind::Sensor(0))
    );
    let wear = fact(SmartFactKind::Endurance);
    assert!(wear.value.contains(t("disk.exceeded_rated_life")));
    assert_eq!(wear.tone, SmartTone::Warning);
    let spare = fact(SmartFactKind::Spare);
    assert!(spare.value.contains("10%"));
    assert_eq!(spare.tone, SmartTone::Warning);
    assert!(fact(SmartFactKind::PowerOn).value.starts_with("9000 h"));
    assert_eq!(fact(SmartFactKind::UnsafeShutdowns).value, "0");
    assert_eq!(*alert, Some(t("disk.warning_text")));
    let (prior, _) = body_rows_at(&model, 36, 6, 0);
    let (last, offset) = body_rows_at(&model, 36, 6, usize::MAX);
    assert!(offset > 0);
    assert!(prior.iter().chain(&last).all(|row| {
        row.smart.is_some() && row.chart.is_none() && row.target.is_none() && row.text.width() <= 36
    }));
    assert!(
        last.iter()
            .any(|row| row.text.contains("SMART") || row.text.contains("health"))
    );
    session.smart_action(SmartAction::Close);
    let closed = session.view_model();
    assert!(!closed.has_panel());
    assert!(closed.smart_details.is_none());
    assert_eq!(closed.selected_device, selected);
}

#[test]
fn generation_replacement_invalidates_the_panel_and_old_choices() {
    let (mut session, old) = fixture(report);
    session.smart_action(SmartAction::Open(old.clone()));
    let mut snap = current_snapshot(&session);
    let disk = &mut snap.disks[0];
    disk.device_generation = disk.device_generation.next();
    disk.smart_temperature_c = Some(99.0);
    publish(&mut session, snap);
    assert_eq!(
        session
            .view_model()
            .smart_details
            .expect("retained target context")
            .evidence,
        SmartEvidence::TargetUnavailable,
    );
    session.smart_action(SmartAction::Close);
    session.smart_action(SmartAction::Open(old));
    assert!(!session.view_model().has_panel());
    let fresh = session
        .view_model()
        .smart_entry
        .expect("new disk generation");
    session.smart_action(SmartAction::Open(fresh));
    let view = session.view_model();
    let (rows, _) = body_rows_at(&view, 64, 12, 0);
    assert!(rows.iter().any(|row| row.text.contains("99 °C")));
}

#[test]
fn smart_tool_denial_is_readable_without_a_fake_temperature_or_test_action() {
    let (mut session, lease) = fixture(|disk| {
        disk.smart_availability = SmartAvailability::PermissionDenied;
    });
    session.smart_action(SmartAction::Open(lease));
    let view = session.view_model();
    let details = view
        .smart_details
        .expect("actionable provider unavailability");
    let SmartEvidence::Readout { facts, alert } = details.evidence else {
        panic!("the disk is present, only SMART is permission gated");
    };
    assert_eq!(facts.len(), 2);
    assert!(
        facts.iter().any(|fact| fact.kind == SmartFactKind::Source
            && fact.value == t("device.permission_denied"))
    );
    assert_eq!(alert, None);
    assert!(view.overlay.is_none());
}

#[test]
fn covered_smart_command_can_only_arm_a_review_on_the_active_performance_page() {
    let (mut session, _) = fixture(|disk| {
        report(disk);
        disk.smart_self_test_capabilities.short = SmartSelfTestSupport::Supported;
    });
    session.open_settings();
    session.request_smart_test();
    assert!(session.shell.pending_smart_self_test().is_none());
    assert!(session.view_model().settings.is_some());

    session.dismiss_panel();
    session.act(AppAction::SelectPage(AppPage::System));
    session.request_smart_test();
    assert!(session.shell.pending_smart_self_test().is_none());

    session.act(AppAction::SelectPage(AppPage::Performance));
    session.request_smart_test();
    assert!(session.shell.pending_smart_self_test().is_some());
    session.dismiss_overlay();
    assert!(session.shell.pending_smart_self_test().is_none());
}

#[test]
fn smart_test_uses_selected_sidebar_identity_not_inventory_cursor() {
    let (mut session, _) = fixture(|disk| {
        report(disk);
    });
    let mut snapshot = current_snapshot(&session);
    let mut second = snapshot.disks[0].clone();
    second.device_id = format!("{}-secondary", second.device_id);
    second.name = "/dev/smart-secondary".to_owned();
    second.device_generation = DeviceGeneration::INITIAL;
    second.smart_self_test_capabilities.short = SmartSelfTestSupport::Supported;
    snapshot.disks.push(second.clone());
    publish(&mut session, snapshot);
    // fixture() leaves the list cursor at the first disk; selecting a
    // sidebar device must nevertheless arm the selected disk's identity.
    session.select_device(&format!("disk:{}", second.device_id));
    session.request_smart_test();
    let pending = session
        .shell
        .pending_smart_self_test()
        .expect("selected disk self-test review");
    assert_eq!(pending.device_id.as_str(), second.device_id);
}

#[test]
fn smart_background_test_cannot_cross_an_event_clear_review() {
    let (mut session, _) = fixture(|disk| {
        report(disk);
        disk.smart_self_test_capabilities.short = SmartSelfTestSupport::Supported;
    });
    session.open_alert_events();
    let batch = session
        .view_model()
        .event_center
        .and_then(|events| events.batch)
        .expect("synthetic event corpus");
    session.event_center_action(EventCenterIntent::AskClear(batch));
    assert!(session.confirmation_active());
    session.request_smart_test();
    assert!(session.shell.pending_smart_self_test().is_none());
    assert!(
        session
            .view_model()
            .event_center
            .and_then(|events| events.review)
            .is_some()
    );
}

fn send(owner: &Rc<RefCell<Session>>, model: Signal<ViewModel>, action: SmartAction) {
    let mut session = owner.borrow_mut();
    session.smart_action(action);
    model.set(session.view_model());
}

#[component]
fn SmartPointsFixture() -> impl IntoElement {
    let (session, _) = fixture(report);
    let model = signal(session.view_model());
    let owner = Rc::new(RefCell::new(session));
    when(
        move || model.with(|vm| vm.smart_details.is_some()),
        move || smart_inspector(computed(move || model.with(|vm| vm.smart_details.clone()))),
    )
    .otherwise(move || {
        let owner = owner.clone();
        smart_entry(
            computed(move || model.with(|vm| vm.smart_entry.clone())),
            move |action| send(&owner, model, action),
        )
    })
}

#[component]
fn SmartCellsFixture() -> impl IntoElement {
    let (session, _) = fixture(report);
    let model = signal(session.view_model());
    let owner = Rc::new(RefCell::new(session));
    view().child(each(
        move || {
            model.with(|vm| {
                body_rows_at(vm, 40, 18, 0)
                    .0
                    .into_iter()
                    .filter_map(|row| row.smart)
                    .collect::<Vec<_>>()
            })
        },
        SmartRow::key,
        move |row: ReadSignal<SmartRow>, _: ReadSignal<usize>| {
            let owner = owner.clone();
            terminal_smart_row(computed(move || row.get()), px(16.0), move |action| {
                send(&owner, model, action)
            })
        },
    ))
}

fn mount_nodes(core: &mut Core<ApproxTextEngine>) -> (HashMap<String, NodeId>, Vec<String>) {
    let (mut ids, mut copy) = (HashMap::new(), Vec::new());
    for _ in 0..8 {
        let Some(batch) = core.commit() else {
            break;
        };
        for item in batch.items {
            match item {
                MountItem::ViewProps { props, id } => {
                    if let Some(name) = &props.test_id {
                        ids.insert(name.to_string(), id);
                    }
                }
                MountItem::Text { text, .. } => copy.push(text.text.to_string()),
                _ => {}
            }
        }
    }
    (ids, copy)
}

fn press(core: &mut Core<ApproxTextEngine>, id: NodeId) {
    assert!(core.component_event(
        id,
        EventKind::Press,
        &EventPayload::Press(PressEvent::default()),
    ));
}

#[test]
fn smart_inspector_mounts_real_entry_status_and_warning_in_points_and_cells() {
    // The host locale owns the copy; the mounted warning is compared
    // verbatim, so the test pins the English catalog instead of following
    // the machine. A cell viewport breaks that sentence at a cell
    // boundary, which only rejoins into the same sentence where the
    // catalog breaks it at a space.
    with_language(Language::En, || {
        for (root, width, is_terminal) in [
            (Root::of::<SmartPointsFixture>(), 300.0, false),
            (Root::of::<SmartCellsFixture>(), 360.0, true),
        ] {
            let mut core = Core::new(ApproxTextEngine, size(px(width), px(380.0)));
            core.set_components(nsh_base::registry());
            core.mount_root(&root.tokens(tokens()));
            let (initial, _) = mount_nodes(&mut core);
            press(&mut core, initial["nsh-smart-open"]);
            let (ids, copy) = mount_nodes(&mut core);
            assert!(
                ids.keys().any(|key| key.starts_with("nsh-smart-warning")),
                "{ids:?}"
            );
            let copy = copy.join(" ");
            assert!(copy.contains("41 °C") && copy.contains("80 °C"), "{copy}");
            assert!(copy.contains("112%") && copy.contains("10%"), "{copy}");
            assert!(copy.contains(t("disk.warning_text")), "{copy}");
            if is_terminal {
                press(&mut core, ids["nsh-smart-close"]);
                assert!(mount_nodes(&mut core).0.contains_key("nsh-smart-open"));
            }
        }
    })
}
