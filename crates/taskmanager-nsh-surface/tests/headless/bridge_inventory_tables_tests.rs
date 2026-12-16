//! test-intent: behavior
//! Prove visible table facts, exact intent after filtering and sorting,
//! and independent boot evidence including no observation versus zero.

use crate::bridge::{InventoryAction, InventoryColumn, InventoryControlBlock, Session};
use crate::snapshot::body_rows_at;
use taskforest_contract::{
    CapabilityDescriptor, CapabilityId, CapabilitySnapshot, CapabilityStatus,
};
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::identity::ProviderId;
use taskforest_core::core::session::{SessionControlAction, SessionIncarnation};
use taskforest_core::core::source::{SourceOutcome, SourceStatus};
use taskforest_core::core::startup::{
    StartupBootEvidenceSnapshot, StartupControlPolicy, StartupCriticalChainNode,
    StartupEvidenceFailure,
};
use taskmanager_application::i18n::{Language, control_error_detail, t, with_language};
use taskmanager_application::{AppAction, AppPage, PendingConfirmation};
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

#[test]
fn tabular_facts_in_both_languages_preserve_own_order_sort_and_hit_indices() {
    for language in Language::ALL {
        with_language(language, || {
            let mut session = Session::demo();
            for (page, column) in [
                (AppPage::Startup, InventoryColumn::StartupName),
                (AppPage::Users, InventoryColumn::User),
            ] {
                session.act(AppAction::SelectPage(page));
                let model = session.view_model();
                let frame = body_rows_at(&model, 128, 12, 0).0;
                let columns = InventoryColumn::for_page(model.page);
                let header = frame
                    .iter()
                    .find(|row| {
                        columns
                            .iter()
                            .all(|col| row.text.contains(&col.heading(model.inventory_sort)))
                    })
                    .expect("each independent column is visible");
                let positions: Vec<_> = columns
                    .iter()
                    .map(|col| {
                        header
                            .text
                            .find(&col.heading(model.inventory_sort))
                            .expect("distinct heading")
                    })
                    .collect();
                assert!(
                    positions.windows(2).all(|pair| pair[0] < pair[1]),
                    "{header:?}"
                );
                assert!(frame.iter().any(|row| row.target == Some(0)));
                session.sort_inventory(column);
                if page == AppPage::Users {
                    session.select_list_row(0);
                }
                let sorted = session.view_model();
                assert!(column.heading(sorted.inventory_sort).ends_with('↑'));
                let narrow = body_rows_at(&sorted, 40, 8, 0).0;
                assert!(
                    narrow
                        .iter()
                        .any(|row| row.target == Some(sorted.list_cursor)
                            && row.text.starts_with('▸'))
                );
            }
        });
    }
}

#[test]
fn startup_control_gates_policy_permissions_and_its_painted_desired_state() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Startup));
    session.set_search("clipboard");
    session.finish_search();
    let filtered = session.view_model();
    let item = &filtered.startup[0];
    let anchor = filtered
        .inventory_controls
        .target
        .expect("filtered startup anchor");
    assert_eq!(item.title, "Clipboard Sync");
    assert_eq!(
        filtered
            .inventory_controls
            .actions
            .iter()
            .filter(|item| item.enabled)
            .map(|item| item.action)
            .collect::<Vec<_>>(),
        [InventoryAction::Startup(false)]
    );
    session.request_inventory_action_for(&anchor, InventoryAction::Startup(true));
    assert!(
        session.shell.pending_confirmation().is_none(),
        "never invert a no-op request"
    );
    session.request_inventory_action_for(&anchor, InventoryAction::Startup(false));
    let Some(PendingConfirmation::StartupControl(intent)) = session.shell.pending_confirmation()
    else {
        panic!("expected a separately confirmed change");
    };
    assert_eq!(intent.entry.name, item.title);
    let current = intent.entry.clone();
    assert!(!intent.enabled);
    let mut unsupported = current.clone();
    unsupported.control_policy = StartupControlPolicy::Unsupported;
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupEntries(Some(vec![unsupported])),
    );
    assert!(!session.inventory_confirmation_current());
    session.confirm_overlay();
    assert!(session.shell.pending_confirmation().is_none());
    let view = session.view_model();
    assert!(
        view.inventory_controls
            .actions
            .iter()
            .all(|item| !item.enabled)
    );
    assert_eq!(
        view.inventory_controls.blocked,
        Some(InventoryControlBlock::StartupPolicy(
            StartupControlPolicy::Unsupported
        ))
    );
    session.request_startup_toggle();
    assert!(session.shell.pending_confirmation().is_none());

    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupEntries(Some(vec![current])),
    );
    session.request_inventory_action_for(&anchor, InventoryAction::Startup(false));
    assert!(
        session.shell.pending_confirmation().is_none(),
        "old button generation is not authority"
    );
    let newest = session
        .view_model()
        .inventory_controls
        .target
        .expect("current anchor");
    session.request_inventory_action_for(&newest, InventoryAction::Startup(false));
    assert!(session.shell.pending_confirmation().is_some());
    let denied = CapabilityDescriptor {
        status: CapabilityStatus::PermissionRequired,
        ..CapabilityDescriptor::typed_absence(CapabilityId::STARTUP_CONTROL)
    };
    session
        .shell
        .apply_capability_snapshot(CapabilitySnapshot::from_descriptors([denied]));
    assert!(!session.inventory_confirmation_current());
    session.confirm_overlay();
    assert!(session.shell.pending_confirmation().is_none());
    assert_eq!(
        session.view_model().inventory_controls.notice(),
        Some(control_error_detail(FailureKind::PermissionDenied))
    );
}

#[test]
fn anonymous_or_recycled_login_never_inherits_inventory_controls() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Users));
    let anonymous = session.view_model();
    assert_eq!(
        anonymous.inventory_controls.blocked,
        Some(InventoryControlBlock::NoIdentity)
    );
    assert!(
        anonymous
            .inventory_controls
            .actions
            .iter()
            .all(|item| !item.enabled)
    );
    let mut row = session
        .shell
        .sorted_session_at(0)
        .expect("fixture login")
        .clone();
    row.incarnation = Some(SessionIncarnation::LinuxLogind {
        boot_id: "uno".to_owned(),
        created_monotonic_usec: 819,
    });
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Sessions(Some(vec![row.clone()])),
    );
    session.select_list_row(0);
    let current = session.view_model();
    let anchor = current.inventory_controls.target.expect("identified login");
    assert_eq!(
        current
            .inventory_controls
            .actions
            .iter()
            .filter(|item| item.enabled)
            .map(|item| item.action)
            .collect::<Vec<_>>(),
        [
            InventoryAction::Session(SessionControlAction::Disconnect),
            InventoryAction::Session(SessionControlAction::Lock),
        ]
    );
    let action = InventoryAction::Session(SessionControlAction::Lock);
    session.request_inventory_action_for(&anchor, action);
    assert!(session.shell.pending_confirmation().is_some());
    row.incarnation = Some(SessionIncarnation::LinuxLogind {
        boot_id: "uno".to_owned(),
        created_monotonic_usec: 820,
    });
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::Sessions(Some(vec![row])),
    );
    assert!(!session.inventory_confirmation_current());
    session.confirm_overlay();
    assert!(session.shell.pending_confirmation().is_none());
    session.request_inventory_action_for(&anchor, action);
    assert!(session.shell.pending_confirmation().is_none());
    assert!(
        session
            .view_model()
            .inventory_controls
            .actions
            .iter()
            .all(|item| !item.enabled)
    );
}

#[test]
fn boot_evidence_is_independent_of_writable_startup_inventory_and_keeps_measured_nodes() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Startup));
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupSource(Some(vec![SourceStatus {
            provider: ProviderId::borrowed("linux.startup.systemd-blame"),
            outcome: SourceOutcome::Unavailable(FailureKind::TimedOut),
            item_count: 0,
        }])),
    );
    assert!(
        session
            .view_model()
            .inventory_controls
            .actions
            .iter()
            .any(|item| item.enabled)
    );
    let observed = StartupBootEvidenceSnapshot {
        failed_units_failure: Some(StartupEvidenceFailure::PermissionDenied),
        critical_chain: vec![
            StartupCriticalChainNode {
                unit: "network-ready.service".to_owned(),
                activated_at_ms: Some(50),
                duration_ms: Some(100),
            },
            StartupCriticalChainNode {
                unit: "not-timed.service".to_owned(),
                activated_at_ms: None,
                duration_ms: None,
            },
        ],
        ..StartupBootEvidenceSnapshot::default()
    };
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupBootEvidence(Some(observed)),
    );
    let model = session.view_model();
    let text = model.startup_boot_text().expect("real boot evidence");
    assert!(text.contains("network-ready.service · 100 ms"));
    assert!(text.contains("not-timed.service"));
    assert!(text.contains(t("startup.evidence_unavailable")));
    let frame = body_rows_at(&model, 88, 12, 0).0;
    assert!(
        frame
            .iter()
            .any(|row| row.text.contains("network-ready.service"))
    );
    assert!(frame.iter().any(|row| row.target.is_some()));

    let untimed = StartupBootEvidenceSnapshot {
        critical_chain: vec![StartupCriticalChainNode {
            unit: "only-untimed.service".to_owned(),
            activated_at_ms: None,
            duration_ms: None,
        }],
        ..StartupBootEvidenceSnapshot::default()
    };
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupBootEvidence(Some(untimed)),
    );
    let model = session.view_model();
    assert_eq!(model.startup_boot_total_ms, None);
    let text = model.startup_boot_text().expect("untimed still renders");
    assert!(text.contains("only-untimed.service"));
    assert!(!text.contains("0 ms"));
    assert!(!text.contains(&format!("{}: 0", t("startup.failed_units"))));
    session.open_startup_boot();
    let report = session.view_model();
    assert!(report.startup_boot_open() && report.has_panel());
    let inspector = body_rows_at(&report, 80, 12, 0).0;
    assert!(inspector.iter().all(|row| row.target.is_none()));
    assert!(
        inspector
            .iter()
            .any(|row| row.text.contains("only-untimed.service"))
    );
    session.dismiss_panel();
    assert!(!session.view_model().startup_boot_open());
}

#[test]
fn startup_boot_preserves_missing_duration_true_zero_and_scrolled_identity() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Startup));
    let node = |unit: &str, start, duration| StartupCriticalChainNode {
        unit: unit.to_owned(),
        activated_at_ms: start,
        duration_ms: duration,
    };
    let observed = StartupBootEvidenceSnapshot {
        critical_chain: vec![
            node("zero.service", Some(0), Some(0)),
            node("unknown-duration.service", Some(125), None),
            node("late.service", Some(700), Some(100)),
            node("untimed.service", None, None),
        ],
        ..StartupBootEvidenceSnapshot::default()
    };
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::StartupBootEvidence(Some(observed)),
    );
    session.open_startup_boot();
    let report = session.view_model();
    assert!(report.startup_boot_open());
    let segments = &report.startup_boot_segments;
    assert_eq!(
        segments.len(),
        3,
        "nodes with no activation have no placement"
    );
    assert_eq!(segments[0].duration_ms, Some(0));
    assert_eq!(
        (
            segments[1].start_ms,
            segments[1].end_ms,
            segments[1].duration_ms
        ),
        (125, 125, None)
    );
    assert_eq!(
        (
            segments[2].start_ms,
            segments[2].end_ms,
            segments[2].duration_ms
        ),
        (700, 800, Some(100))
    );
    assert_eq!(report.startup_boot_total_ms, Some(800));
    let full = report.startup_boot_text().expect("boot document");
    assert!(full.contains("zero.service · 0 ms · @0 ms"));
    assert!(full.contains(&format!(
        "unknown-duration.service · {} · @125 ms",
        t("startup.impact_unmeasured")
    )));
    assert!(full.contains(t("startup.timeline_no_baseline")));
    for width in [12, 36, 80] {
        let (initial, initial_offset) = body_rows_at(&report, width, 3, 0);
        assert_eq!(initial_offset, 0);
        let (tail, offset) = body_rows_at(&report, width, 3, usize::MAX);
        assert!(offset > 0);
        assert_ne!(initial, tail);
        assert!(
            tail.iter()
                .any(|row| row.text.contains("untimed") || row.text.contains(".service"))
        );
        let (prior, prior_offset) = body_rows_at(&report, width, 3, offset - 1);
        assert_eq!(prior_offset + 1, offset);
        assert_ne!(tail, prior);
        assert!(
            initial
                .iter()
                .chain(&tail)
                .chain(&prior)
                .all(|row| { row.target.is_none() && row.document && row.boot.is_some() })
        );
    }
    session.dismiss_panel();
    assert!(!session.view_model().startup_boot_open());
}
