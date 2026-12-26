// test-intent: behavior
//! One exact process-action lease, shared by both NSH hosts. A fixture never
//! installs platform I/O; the assertions observe identity, scope and receipts.

use super::{
    ProcessAction, ProcessActionAvailability, ProcessActionOutcome, ProcessCopyStatus, Session,
};
use crate::bridge::{ProcCopyField, ProcessPick};
use taskforest_contract::{CapabilityDescriptor, CapabilityId, CapabilitySnapshot};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::metrics::ScalarObservation;
use taskforest_core::core::process::ProcessBatchAction;
use taskmanager_application::i18n::t;
use taskmanager_application::{PendingConfirmation, ProcessDetailsSection};
use taskmanager_shell::fixture::edit_processes;

#[test]
fn io_priority_actions_share_the_process_confirmation_lease() {
    use taskforest_core::core::process::ProcessIoPriority;
    let mut session = Session::focused_flat_demo();
    session.select_row(0);
    let menu = session.view_model().process_menu.expect("verified focus");
    let action = ProcessAction::Batch(ProcessBatchAction::SetIoPriority(ProcessIoPriority::IDLE));
    assert_eq!(
        menu.item(action).expect("I/O priority action").availability,
        ProcessActionAvailability::Ready
    );
    assert!(matches!(
        session.run_process_action(&menu, action),
        ProcessActionOutcome::Changed
    ));
    assert!(
        session.shell.pending_confirmation().is_none(),
        "single-row I/O priority applies through the immediate batch path"
    );

    // Marking a second row makes the same verb reach past the focused target,
    // so the shared process review owns the frozen intent.
    let initial = session.view_model();
    assert!(session.pick_process_row(&initial.rows[1], ProcessPick::Toggle));
    let batch = session.view_model().process_menu.expect("marked selection");
    assert_eq!(
        batch.item(action).expect("batch I/O priority").availability,
        ProcessActionAvailability::Review
    );
    assert!(matches!(
        session.run_process_action(&batch, action),
        ProcessActionOutcome::Changed
    ));
    let Some(PendingConfirmation::ProcessBatch(intent)) = session.shell.pending_confirmation()
    else {
        panic!("multi-row I/O priority requires the shared process review");
    };
    assert_eq!(
        intent.action,
        ProcessBatchAction::SetIoPriority(ProcessIoPriority::IDLE)
    );
    session.dismiss_overlay();
}

#[test]
fn review_binds_the_rendered_batch_and_never_remaps_an_open_menu() {
    let mut session = Session::focused_flat_demo();
    session.select_row(0);
    let initial = session.view_model();
    let first = initial.process_menu.expect("verified focus");
    assert_eq!(first.selected_count, 1);
    let suspend = ProcessAction::Batch(ProcessBatchAction::Suspend);
    assert_eq!(
        first.item(suspend).expect("suspend").availability,
        ProcessActionAvailability::Ready
    );
    assert!(session.pick_process_row(&initial.rows[1], ProcessPick::Toggle));
    let batch = session.view_model().process_menu.expect("marked selection");
    assert_eq!(batch.selected_count, 2);
    assert_eq!(
        batch.item(suspend).expect("batch suspend").availability,
        ProcessActionAvailability::Review
    );
    assert_eq!(
        batch
            .item(ProcessAction::Affinity)
            .expect("affinity")
            .availability,
        ProcessActionAvailability::SingleOnly
    );
    assert_eq!(
        batch
            .item(ProcessAction::EndTree)
            .expect("tree")
            .availability,
        ProcessActionAvailability::SingleOnly
    );
    assert!(matches!(
        session.run_process_action(&first, suspend),
        ProcessActionOutcome::Unavailable
    ));
    assert!(session.view_model().overlay.is_none());
    assert!(matches!(
        session.run_process_action(&batch, ProcessAction::EndTree),
        ProcessActionOutcome::Unavailable
    ));

    // A fully refreshed but unchanged identity set is not a new target.
    edit_processes(&mut session.shell, |_| {});
    let current = session
        .view_model()
        .process_menu
        .expect("surviving selection");
    assert!(batch.same_selection(&current));
    assert!(matches!(
        session.run_process_action(&batch, suspend),
        ProcessActionOutcome::Changed
    ));
    let Some(PendingConfirmation::ProcessBatch(intent)) = session.shell.pending_confirmation()
    else {
        panic!("a marked batch requires the owner review");
    };
    assert_eq!(intent.action, ProcessBatchAction::Suspend);
    let mut pids: Vec<_> = intent.targets.iter().map(|item| item.pid).collect();
    pids.sort_unstable();
    let mut expected = [initial.rows[0].pid, initial.rows[1].pid];
    expected.sort_unstable();
    assert_eq!(pids, expected);
    session.dismiss_overlay();
    assert!(session.view_model().overlay.is_none());
    assert!(!session.live_enabled());
}

#[test]
fn a_pid_replacement_or_capability_change_invalidates_an_open_menu() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    let menu = session.view_model().process_menu.expect("row");
    let declared = [
        CapabilityDescriptor::typed_absence(CapabilityId::PROCESS_CONTROL),
        CapabilityDescriptor::typed_absence(CapabilityId::RESOURCE_REVEAL),
    ];
    assert!(
        session
            .shell
            .apply_capability_snapshot(CapabilitySnapshot::from_descriptors(declared))
    );
    let limited = session
        .view_model()
        .process_menu
        .expect("the details remain readable");
    assert!(menu.same_selection(&limited));
    for action in [ProcessAction::End, ProcessAction::Reveal] {
        assert_eq!(
            limited
                .item(action)
                .expect("still discoverable")
                .availability,
            ProcessActionAvailability::Capability(FailureKind::Unsupported),
        );
        assert!(matches!(
            session.run_process_action(&menu, action),
            ProcessActionOutcome::Unavailable
        ));
    }
    session.request_end_task();
    assert!(session.view_model().overlay.is_none());
    assert!(
        limited
            .item(ProcessAction::Properties)
            .expect("properties")
            .availability
            .allows_request()
    );

    edit_processes(&mut session.shell, |rows| {
        let row = rows
            .as_mut()
            .expect("demo")
            .iter_mut()
            .find(|p| p.pid == menu.pid)
            .expect("original process");
        let mut facts = *row.scalar_observations();
        facts.start_token = ScalarObservation::available(u64::MAX, 2);
        row.apply_scalar_observations(facts);
    });
    assert!(session.view_model().process_menu.is_none());
    assert!(matches!(
        session.run_process_action(&limited, ProcessAction::Properties),
        ProcessActionOutcome::Unavailable,
    ));
    assert!(session.view_model().properties.is_none());
}

#[test]
fn clipboard_receipts_follow_the_host_and_do_not_disclose_the_payload() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    let menu = session.view_model().process_menu.expect("row");
    let ProcessActionOutcome::Copy(copy) =
        session.run_process_action(&menu, ProcessAction::Copy(ProcCopyField::Pid))
    else {
        panic!("copy prepares payload");
    };
    assert_eq!(copy.text(), menu.pid.to_string());
    assert!(session.view_model().proc_action_feedback.is_none());
    session.finish_process_copy(&copy, ProcessCopyStatus::Requested);
    assert_eq!(
        session.view_model().proc_action_feedback,
        Some(t("proc.clipboard_requested").replace("{field}", t("proc.pid")))
    );
    session.finish_process_copy(&copy, ProcessCopyStatus::Failed);
    assert_eq!(
        session.view_model().proc_action_feedback,
        Some(t("proc.clipboard_failed").replace("{field}", t("proc.pid")))
    );
    session.focus_demo_leaf(1810);
    session.finish_process_copy(&copy, ProcessCopyStatus::Written);
    assert!(
        session.view_model().proc_action_feedback.is_none(),
        "stale asynchronous receipt"
    );
    assert_eq!(
        menu.item(ProcessAction::ExportHistory)
            .expect("history")
            .availability,
        ProcessActionAvailability::MissingData
    );
}

#[test]
fn properties_selection_is_the_same_shared_state_for_each_opening() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    let first = session.view_model().process_menu.expect("row");
    assert!(matches!(
        session.run_process_action(&first, ProcessAction::Properties),
        ProcessActionOutcome::Changed
    ));
    let show = |session: &Session| session.view_model().properties.expect("properties");
    assert_eq!(
        show(&session).section_selected,
        ProcessDetailsSection::Overview
    );
    for section in ProcessDetailsSection::ALL {
        let lease = show(&session).lease;
        assert!(
            session
                .apply_process_properties(lease, crate::bridge::PropertiesAction::Section(section))
        );
        assert!(session.apply_process_properties(lease, crate::bridge::PropertiesAction::Refresh));
        let doc = show(&session);
        assert_eq!(doc.section_selected, section);
        assert!(!doc.section(section).is_empty());
        assert_eq!(doc.title, first.title);
    }
    session.close_properties();
    session.focus_demo_leaf(1810);
    session.open_properties();
    assert_eq!(
        show(&session).section_selected,
        ProcessDetailsSection::Overview
    );
}

#[test]
fn affinity_applies_only_to_the_ready_editor_identity() {
    use taskforest_contract::RequestId;
    use taskmanager_application::{PlatformEffect, ProcessAffinityReady, ProcessAffinityState};
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    let target = session
        .shell
        .selected_process_identity()
        .expect("fixture identity");
    session.open_affinity();
    session.set_affinity_draft("1, 0, 1");
    assert!(session.affinity_effect().is_none(), "not read yet");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessAffinity(Some(ProcessAffinityState::Ready(
            ProcessAffinityReady {
                request_id: RequestId::MIN,
                target: target.clone(),
                cpus: vec![0],
            },
        ))),
    );
    session.set_affinity_draft("1, 0, 1");
    let Some(PlatformEffect::ProcessAffinityControl(request)) = session.affinity_effect() else {
        panic!("validated edit");
    };
    assert_eq!(request.target, target);
    assert_eq!(request.cpus, [0, 1]);
    session.set_affinity_draft("1, nope");
    assert!(
        session.affinity_effect().is_none(),
        "never partially apply malformed input"
    );
    session.set_affinity_draft("1");
    assert!(session.shell.select_row(1));
    assert!(
        session.affinity_effect().is_none(),
        "focus moved before Apply"
    );
    assert!(session.shell.select_row(0));
    edit_processes(&mut session.shell, |rows| {
        let row = rows
            .as_mut()
            .expect("demo")
            .iter_mut()
            .find(|item| item.pid == target.pid)
            .expect("target");
        let mut facts = *row.scalar_observations();
        facts.start_token = ScalarObservation::available(u64::MAX, 2);
        row.apply_scalar_observations(facts);
    });
    assert!(
        session.affinity_effect().is_none(),
        "old editor cannot target reused PID"
    );
}
