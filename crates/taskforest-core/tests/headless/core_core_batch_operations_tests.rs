//! test-intent: behavior
//!
//! Behavior tests for OPS-0914 compound queries, exact process selection/batch
//! plans and core topology affinity plans.

use super::*;
use crate::core::process::{
    FrozenProcessIdentity, PriorityTier, ProcessItem, ProcessLiveKey, ProcessScalarObservations,
    ProcessSignal, ProcessStatusKind,
};
use crate::core::{FailureKind, ScalarObservation};

fn key(pid: u32, token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, token).expect("valid live key")
}

fn process_row(pid: u32, token: u64, name: &str) -> ProcessRowSnapshot {
    let mut item = ProcessItem::new(pid, name);
    item.cmdline = format!("{name} --flag");
    item.status = "S".to_owned();
    item.apply_scalar_observations(ProcessScalarObservations {
        start_token: ScalarObservation::available(token, 10),
        start_time_secs: ScalarObservation::available(1_700_000_000, 10),
        cpu_percentage: ScalarObservation::available(12.5_f32, 10),
        memory_bytes: ScalarObservation::available(1_024, 10),
        threads: ScalarObservation::available(4, 10),
        fds: ScalarObservation::available(7, 10),
        nice: ScalarObservation::available(5, 10),
        ..ProcessScalarObservations::default()
    });
    let mut row = ProcessRowSnapshot::from_process(&item);
    row.path = Some(format!("/usr/bin/{name}"));
    row.user = Some("alice".to_owned());
    row.container = Some("web".to_owned());
    row.labels = vec!["focus".to_owned()];
    row.ports = Some(vec![443]);
    row
}

fn parse(query: &str) -> ProcessQuery {
    ProcessQuery::parse(query).expect("query parses")
}

fn run_query(text: &str, rows: &[ProcessRowSnapshot], limit: usize) -> ProcessQueryResult {
    execute_process_query(&parse(text), rows, limit).expect("valid query")
}

fn pids(rows: &[ProcessRowSnapshot]) -> Vec<u32> {
    rows.iter().map(|row| row.pid).collect()
}

fn audit() -> BatchAudit {
    let mut audit = BatchAudit::new("req-1", "operator", 1_000);
    audit.reason = Some("maintenance".to_owned());
    audit
}

fn approval(action: &BatchAction, selection: &ProcessSelection) -> BatchApproval {
    BatchApproval {
        confirmation: BatchActionConfirmation::confirmed(action, selection),
        audit: audit(),
    }
}

fn batch_plan(
    platform: BatchPlatform,
    selection: &ProcessSelection,
    rows: &[ProcessRowSnapshot],
    action: &BatchAction,
    topology: Option<&ObservedCpuTopology>,
    approval: &BatchApproval,
) -> Result<BatchActionPlan, BatchPlanError> {
    BatchActionPlan::build(
        platform,
        selection,
        rows,
        action.clone(),
        topology,
        approval,
    )
}

fn core(core_id: usize, physical_core_id: Option<usize>) -> ObservedCpuCore {
    ObservedCpuCore {
        core_id,
        physical_core_id,
    }
}

fn topology() -> ObservedCpuTopology {
    ObservedCpuTopology::new(
        BatchPlatform::Linux,
        (0..=4).map(|id| core(id, Some(id / 2))).collect(),
        vec![0, 1, 2],
    )
    .expect("valid topology")
}

fn core_plan(
    platform: BatchPlatform,
    selection: &ProcessSelection,
    rows: &[ProcessRowSnapshot],
    topology: &ObservedCpuTopology,
    mode: CoreSelectionMode,
    confirmation: &CoreAffinityConfirmation,
    audit: &BatchAudit,
) -> Result<CoreAffinityPlan, CoreSelectionError> {
    CoreAffinityPlan::plan(
        platform,
        selection,
        rows,
        topology,
        mode,
        confirmation,
        audit,
    )
}

fn frozen_tokens(targets: &[FrozenProcessIdentity]) -> Vec<(u32, u64)> {
    targets
        .iter()
        .map(|target| {
            (
                target.pid,
                target.authoritative_start_token().expect("token"),
            )
        })
        .collect()
}

#[test]
fn query_precedence_parentheses_and_not() {
    let rows = vec![
        process_row(10, 100, "alpha"),
        process_row(2, 20, "beta"),
        process_row(3, 30, "beta"),
    ];
    let result = run_query("name = \"alpha\" or name = \"beta\" and pid = 2", &rows, 10);
    assert_eq!(result.total_matches, 2);
    assert_eq!(pids(&result.rows), vec![2, 10]);
    let result = run_query(
        "(name = \"alpha\" or name = \"beta\") and pid = 2",
        &rows,
        10,
    );
    assert_eq!(pids(&result.rows), vec![2]);
    let result = run_query("not name = \"alpha\"", &rows, 10);
    assert_eq!(pids(&result.rows), vec![2, 3]);
    let result = run_query("not name = \"beta\" and pid >= 2", &rows, 10);
    assert_eq!(pids(&result.rows), vec![10]);
}

#[test]
fn query_missing_observations_are_unknown_not_zero() {
    let mut missing = process_row(1, 11, "missing");
    missing.cpu_percent = None;
    missing.memory_bytes = None;
    missing.threads = None;
    missing.fds = None;
    let mut zero = process_row(2, 22, "zero");
    zero.memory_bytes = Some(0);
    zero.cpu_percent = Some(0.0);
    let rows = vec![missing, zero];
    assert_eq!(parse("cpu = 0").evaluate(&rows[0]), QueryMatch::Unknown);
    assert_eq!(parse("cpu != 5").evaluate(&rows[0]), QueryMatch::Unknown);
    assert_eq!(
        parse("not (cpu = 0)").evaluate(&rows[0]),
        QueryMatch::Unknown
    );
    assert_eq!(
        parse("cpu between 0 and 10").evaluate(&rows[0]),
        QueryMatch::Unknown
    );
    assert_eq!(parse("memory = 0").evaluate(&rows[0]), QueryMatch::Unknown);
    assert_eq!(parse("memory = 0").evaluate(&rows[1]), QueryMatch::Matched);
    assert_eq!(
        parse("not memory > 0").evaluate(&rows[1]),
        QueryMatch::Matched
    );
    let result = run_query("cpu != 5", &rows, 10);
    assert_eq!(pids(&result.rows), vec![2]);
    let result = run_query("memory = 0", &rows, 10);
    assert_eq!(pids(&result.rows), vec![2]);
}

#[test]
fn query_numeric_range_set_text_identity_and_roundtrip() {
    let mut row = process_row(1, 11, "a\"b\\c,d");
    row.status = Some(ProcessStatusKind::Sleeping);
    let text = "cpu >= 10 and memory between 500 and 2000 and threads in (4, 8) \
        and fds between 1 and 10 and status in (sleeping, running) and label = \"focus\" \
        and port = 443 and port not in (80, 8080) and path ~ \"/usr/bin/\" \
        and cmdline ~ \"--flag\" and user = \"alice\" and container = \"web\" \
        and identity = 1:11 and name = \"a\\\"b\\\\c,d\"";
    let query = parse(text);
    assert_eq!(query.evaluate(&row), QueryMatch::Matched);
    assert_eq!(parse(&query.to_text()), query);
    let encoded = serde_json::to_string(&query).expect("query serializes");
    let decoded: ProcessQuery = serde_json::from_str(&encoded).expect("query decodes");
    assert_eq!(decoded, query);
    assert_eq!(
        parse("port in (80, 8443)").evaluate(&row),
        QueryMatch::NotMatched
    );
    assert_eq!(
        parse("label in (focus, other)").evaluate(&row),
        QueryMatch::Matched
    );
    assert_eq!(
        parse("status = running").evaluate(&row),
        QueryMatch::NotMatched
    );
    assert_eq!(
        parse("identity = 1:12").evaluate(&row),
        QueryMatch::NotMatched
    );
    row.ports = None;
    assert_eq!(parse("port != 80").evaluate(&row), QueryMatch::Unknown);
    assert_eq!(
        parse("port in (80, 443)").evaluate(&row),
        QueryMatch::Unknown
    );
}

#[test]
fn query_bounds_errors_and_boolean_arity() {
    assert!(matches!(
        ProcessQuery::parse("   "),
        Err(ProcessQueryError::Syntax { .. })
    ));
    assert_eq!(
        ProcessQuery::parse("bogus = 1"),
        Err(ProcessQueryError::UnknownField {
            field: "bogus".to_owned()
        })
    );
    assert!(matches!(
        ProcessQuery::parse(r#"name = "a\q""#),
        Err(ProcessQueryError::Syntax { .. })
    ));
    assert!(matches!(
        ProcessQuery::parse("pid = -3"),
        Err(ProcessQueryError::InvalidValue { .. })
    ));
    assert_eq!(
        ProcessQuery::parse("memory between 100 and 50"),
        Err(ProcessQueryError::InvalidRange {
            field: "memory".to_owned()
        })
    );
    assert_eq!(
        ProcessQuery::parse("status in ()"),
        Err(ProcessQueryError::EmptySet)
    );
    assert_eq!(
        ProcessQuery::parse("status = bogus"),
        Err(ProcessQueryError::InvalidStatus {
            value: "bogus".to_owned()
        })
    );
    assert!(matches!(
        ProcessQuery::parse("cpu ~ 1"),
        Err(ProcessQueryError::InvalidOperator { .. })
    ));
    let terms = (0..=MAX_QUERY_TERMS)
        .map(|index| format!("pid = {index}"))
        .collect::<Vec<_>>()
        .join(" or ");
    assert!(matches!(
        ProcessQuery::parse(&terms),
        Err(ProcessQueryError::TooManyTerms { .. })
    ));
    let values = format!(
        "pid in ({})",
        (0..=MAX_QUERY_SET_VALUES)
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert!(matches!(
        ProcessQuery::parse(&values),
        Err(ProcessQueryError::TooManySetValues { .. })
    ));
    let nested = format!("{}pid = 1", "not ".repeat(MAX_QUERY_NESTING + 1));
    assert!(matches!(
        ProcessQuery::parse(&nested),
        Err(ProcessQueryError::NestingTooDeep { .. })
    ));
    assert_eq!(
        ProcessQuery::And { terms: Vec::new() }.validate(),
        Err(ProcessQueryError::InvalidArity { terms: 0 })
    );
    assert_eq!(parse("pid = 1").validate().expect("valid stats"), (1, 1));
}

#[test]
fn query_execution_is_deterministic_and_bounded() {
    let rows = vec![
        process_row(3, 30, "c"),
        process_row(2, 99, "b"),
        process_row(2, 22, "b2"),
        process_row(1, 11, "a"),
    ];
    let result = run_query("pid >= 1", &rows, 2);
    assert_eq!(result.total_matches, 4);
    assert!(result.truncated);
    assert_eq!(
        result
            .rows
            .iter()
            .map(|row| (row.pid, row.name.as_str()))
            .collect::<Vec<_>>(),
        vec![(1, "a"), (2, "b2")]
    );
    let zero = run_query("pid >= 1", &rows, 0);
    assert_eq!(zero.total_matches, 4);
    assert!(zero.truncated && zero.rows.is_empty());
    let all = run_query("pid >= 1", &rows, 100);
    assert!(!all.truncated);
    assert_eq!(pids(&all.rows), vec![1, 2, 2, 3]);
}

#[test]
fn selection_dedups_sorts_and_bounds_identities() {
    let selection = ProcessSelection::from_identities(vec![key(2, 20), key(1, 10), key(2, 20)])
        .expect("valid selection");
    assert_eq!(selection.identities(), &[key(1, 10), key(2, 20)]);
    assert_eq!(
        ProcessSelection::from_identities(Vec::new()),
        Err(ProcessSelectionError::EmptySelection)
    );
    let too_many: Vec<ProcessLiveKey> = (1..=MAX_BATCH_SELECTION as u32 + 1)
        .map(|pid| key(pid, u64::from(pid)))
        .collect();
    assert_eq!(
        ProcessSelection::from_identities(too_many),
        Err(ProcessSelectionError::TooManyTargets {
            count: MAX_BATCH_SELECTION + 1,
            maximum: MAX_BATCH_SELECTION,
        })
    );
}

#[test]
fn selection_refuses_group_root_and_missing_identity_rows() {
    let process = process_row(1, 11, "a");
    let mut app_group =
        ProcessRowSnapshot::group_row(ProcessRowKind::ApplicationGroup, 100, "apps");
    app_group.identity = Some(key(1, 11));
    let mut root_group = ProcessRowSnapshot::group_row(ProcessRowKind::RootGroup, 0, "root");
    root_group.identity = Some(key(1, 11));
    let missing = ProcessRowSnapshot::group_row(ProcessRowKind::Process, 5, "no-token");
    let rows = vec![process, app_group, root_group, missing];
    assert_eq!(
        ProcessSelection::from_rows(&rows, &[1]),
        Err(ProcessSelectionError::GroupOrRootRowNotActionable {
            pid: 100,
            row_kind: ProcessRowKind::ApplicationGroup,
        })
    );
    assert!(matches!(
        ProcessSelection::from_rows(&rows, &[2]),
        Err(ProcessSelectionError::GroupOrRootRowNotActionable {
            pid: 0,
            row_kind: ProcessRowKind::RootGroup,
        })
    ));
    assert_eq!(
        ProcessSelection::from_rows(&rows, &[3]),
        Err(ProcessSelectionError::MissingIdentity { pid: 5 })
    );
    assert_eq!(
        ProcessSelection::from_rows(&rows, &[9]),
        Err(ProcessSelectionError::RowIndexOutOfBounds {
            index: 9,
            row_count: 4
        })
    );
    assert_eq!(
        ProcessSelection::from_rows(&rows, &[]),
        Err(ProcessSelectionError::EmptySelection)
    );
    let dedup = ProcessSelection::from_rows(&rows, &[0, 0]).expect("dedup");
    assert_eq!(
        (dedup.identities(), dedup.duplicates_removed()),
        (&[key(1, 11)][..], 1)
    );
}

#[test]
fn selection_reconcile_reports_stale_missing_and_resolved_exact_rows() {
    let rows = vec![
        process_row(1, 11, "a"),
        process_row(2, 22, "b"),
        process_row(3, 33, "c"),
    ];
    let valid = ProcessSelection::from_identities(vec![key(3, 33), key(1, 11)]).expect("selection");
    assert_eq!(
        frozen_tokens(&valid.reconcile(&rows).expect("resolved")),
        vec![(1, 11), (3, 33)]
    );
    let stale = ProcessSelection::from_identities(vec![key(1, 11), key(2, 99), key(4, 44)])
        .expect("selection");
    assert_eq!(
        stale.reconcile(&rows),
        Err(vec![
            SelectionTargetIssue::StaleIdentity {
                selected: key(2, 99),
                observed: vec![key(2, 22)]
            },
            SelectionTargetIssue::MissingProcess {
                selected: key(4, 44)
            },
        ])
    );
    let mut group = ProcessRowSnapshot::group_row(ProcessRowKind::RootGroup, 3, "root");
    group.identity = Some(key(3, 33));
    let group_only = ProcessSelection::from_identities(vec![key(3, 33)]).expect("selection");
    assert_eq!(
        group_only.reconcile(&[group]),
        Err(vec![SelectionTargetIssue::MissingProcess {
            selected: key(3, 33)
        }])
    );
}

#[test]
fn batch_plan_requires_confirmation_audit_and_exact_fresh_identities() {
    let rows = vec![process_row(1, 11, "a"), process_row(2, 22, "b")];
    let selection = ProcessSelection::from_rows(&rows, &[1, 0]).expect("selection");
    let action = BatchAction::Signal(ProcessSignal::Terminate);
    let approved = approval(&action, &selection);
    let plan = batch_plan(
        BatchPlatform::Linux,
        &selection,
        &rows,
        &action,
        None,
        &approved,
    )
    .expect("valid plan");
    assert_eq!(frozen_tokens(&plan.frozen_targets), vec![(1, 11), (2, 22)]);
    assert_eq!(plan.confirmation, approved.confirmation);
    assert_eq!(plan.audit, approved.audit);
    assert!(plan.entries.iter().all(|entry| matches!(
        entry.state,
        BatchTargetState::Actionable {
            rollback: BatchRollback::Unavailable
        }
    )));
    let mut modified = approval(&action, &selection);
    modified.confirmation.confirmed = false;
    assert_eq!(
        batch_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &action,
            None,
            &modified
        ),
        Err(BatchPlanError::ConfirmationRequired)
    );
    modified = approval(&action, &selection);
    modified.audit.request_id = "  ".to_owned();
    assert_eq!(
        batch_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &action,
            None,
            &modified
        ),
        Err(BatchPlanError::InvalidAuditField {
            field: BatchAuditField::RequestId
        })
    );
    modified = approval(&action, &selection);
    modified.audit.requested_by = String::new();
    assert_eq!(
        batch_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &action,
            None,
            &modified
        ),
        Err(BatchPlanError::InvalidAuditField {
            field: BatchAuditField::RequestedBy
        })
    );
    let stale = ProcessSelection::from_identities(vec![key(1, 11), key(2, 99)]).expect("stale");
    assert_eq!(
        batch_plan(
            BatchPlatform::Linux,
            &stale,
            &rows,
            &action,
            None,
            &approval(&action, &stale)
        ),
        Err(BatchPlanError::SelectionInvalid {
            issues: vec![SelectionTargetIssue::StaleIdentity {
                selected: key(2, 99),
                observed: vec![key(2, 22)],
            }],
        })
    );
}

#[test]
fn batch_priority_plan_skips_partial_failure_rollback_and_audit() {
    let mut rows = vec![
        process_row(1, 11, "a"),
        process_row(2, 22, "b"),
        process_row(3, 33, "c"),
    ];
    rows[1].nice = None;
    rows[2].nice = Some(PriorityTier::High.canonical_nice());
    let selection = ProcessSelection::from_rows(&rows, &[0, 1, 2]).expect("selection");
    let action = BatchAction::SetPriority(PriorityTier::High);
    let plan = batch_plan(
        BatchPlatform::Linux,
        &selection,
        &rows,
        &action,
        None,
        &approval(&action, &selection),
    )
    .expect("priority plan");
    assert!(matches!(
        plan.entries[0].state,
        BatchTargetState::Actionable {
            rollback: BatchRollback::RestorePriority { previous_nice: 5 }
        }
    ));
    assert!(matches!(
        plan.entries[1].state,
        BatchTargetState::Actionable {
            rollback: BatchRollback::Unavailable
        }
    ));
    assert_eq!(
        plan.entries[2].state,
        BatchTargetState::Skipped {
            reason: BatchSkipReason::AlreadyInDesiredState
        }
    );
    let report = plan
        .record_outcomes(
            2_000,
            [
                (key(1, 11), BatchTargetOutcome::Applied),
                (
                    key(2, 22),
                    BatchTargetOutcome::Failed {
                        failure: FailureKind::PermissionDenied,
                    },
                ),
            ],
        )
        .expect("outcomes recorded");
    assert!(report.partial_failure);
    assert_eq!(report.outcomes.len(), 3);
    assert_eq!(report.audit.len(), 3);
    assert_eq!(report.audit[0].at_ms, 2_000);
    assert_eq!(report.audit[0].request_id, "req-1");
    assert_eq!(report.rollback.len(), 1);
    assert_eq!(report.rollback[0].0.pid, 1);
    assert_eq!(
        report.rollback[0].1,
        BatchRollback::RestorePriority { previous_nice: 5 }
    );
    assert_eq!(
        report.outcomes[1].1,
        BatchTargetOutcome::Failed {
            failure: FailureKind::PermissionDenied
        }
    );
    assert_eq!(
        plan.record_outcomes(2_000, [(key(1, 11), BatchTargetOutcome::Applied)]),
        Err(BatchOutcomeError::MissingOutcome { target: key(2, 22) })
    );
    assert_eq!(
        plan.record_outcomes(
            2_000,
            [
                (key(1, 11), BatchTargetOutcome::Applied),
                (key(2, 22), BatchTargetOutcome::Applied),
                (key(3, 33), BatchTargetOutcome::Applied),
            ],
        ),
        Err(BatchOutcomeError::OutcomeForSkippedTarget { target: key(3, 33) })
    );
}

#[test]
fn batch_freeze_thaw_platform_skip_and_end_tree_requests() {
    let mut rows = vec![
        process_row(1, 11, "a"),
        process_row(2, 22, "b"),
        process_row(3, 33, "c"),
    ];
    rows[0].frozen = Some(true);
    rows[1].frozen = Some(false);
    let selection = ProcessSelection::from_rows(&rows, &[0, 1, 2]).expect("selection");
    let freeze = BatchAction::Freeze;
    let plan = batch_plan(
        BatchPlatform::Linux,
        &selection,
        &rows,
        &freeze,
        None,
        &approval(&freeze, &selection),
    )
    .expect("freeze plan");
    assert_eq!(
        plan.entries[0].state,
        BatchTargetState::Skipped {
            reason: BatchSkipReason::AlreadyInDesiredState
        }
    );
    assert!(matches!(
        plan.entries[1].state,
        BatchTargetState::Actionable {
            rollback: BatchRollback::RestoreFrozenState { was_frozen: false }
        }
    ));
    let thaw = BatchAction::Thaw;
    let plan = batch_plan(
        BatchPlatform::Linux,
        &selection,
        &rows,
        &thaw,
        None,
        &approval(&thaw, &selection),
    )
    .expect("thaw plan");
    assert!(matches!(
        plan.entries[0].state,
        BatchTargetState::Actionable {
            rollback: BatchRollback::RestoreFrozenState { was_frozen: true }
        }
    ));
    let stop = BatchAction::Signal(ProcessSignal::Stop);
    assert!(!batch_action_supported(BatchPlatform::Windows, &stop));
    let plan = batch_plan(
        BatchPlatform::Windows,
        &selection,
        &rows,
        &stop,
        None,
        &approval(&stop, &selection),
    )
    .expect("platform skip");
    assert!(plan.entries.iter().all(|entry| entry.state
        == BatchTargetState::Skipped {
            reason: BatchSkipReason::PlatformUnsupported {
                platform: BatchPlatform::Windows,
                action_kind: BatchActionKind::Signal,
            }
        }));
    let end_tree = BatchAction::EndTree;
    let plan = batch_plan(
        BatchPlatform::Linux,
        &selection,
        &rows,
        &end_tree,
        None,
        &approval(&end_tree, &selection),
    )
    .expect("end tree request");
    assert!(plan.entries.iter().all(|entry| matches!(
        entry.state,
        BatchTargetState::Actionable {
            rollback: BatchRollback::Unavailable
        }
    )));
}

#[test]
fn batch_affinity_action_validates_topology_and_platform_skip() {
    let rows = vec![process_row(1, 11, "a"), process_row(2, 22, "b")];
    let selection = ProcessSelection::from_rows(&rows, &[0, 1]).expect("selection");
    let topology = topology();
    let action = BatchAction::SetAffinity(CpuCoreMask::new([0, 2]).expect("mask"));
    let plan = batch_plan(
        BatchPlatform::Linux,
        &selection,
        &rows,
        &action,
        Some(&topology),
        &approval(&action, &selection),
    )
    .expect("affinity plan");
    assert!(plan.entries.iter().all(|entry| matches!(
        entry.state,
        BatchTargetState::Actionable {
            rollback: BatchRollback::Unavailable
        }
    )));
    assert!(matches!(
        batch_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &action,
            None,
            &approval(&action, &selection),
        ),
        Err(BatchPlanError::CoreSelection {
            error: CoreSelectionError::Topology {
                error: CpuTopologyError::NotObserved
            }
        })
    ));
    let unknown = BatchAction::SetAffinity(CpuCoreMask::new([0, 9]).expect("mask"));
    assert!(matches!(
        batch_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &unknown,
            Some(&topology),
            &approval(&unknown, &selection),
        ),
        Err(BatchPlanError::CoreSelection {
            error: CoreSelectionError::UnknownCoreIds { core_ids }
        }) if core_ids == vec![9]
    ));
    let disallowed = BatchAction::SetAffinity(CpuCoreMask::new([0, 3]).expect("mask"));
    assert!(matches!(
        batch_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &disallowed,
            Some(&topology),
            &approval(&disallowed, &selection),
        ),
        Err(BatchPlanError::CoreSelection {
            error: CoreSelectionError::DisallowedCoreIds { core_ids }
        }) if core_ids == vec![3]
    ));
    let empty = BatchAction::SetAffinity(CpuCoreMask::new([]).expect("empty"));
    assert!(matches!(
        batch_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &empty,
            Some(&topology),
            &approval(&empty, &selection),
        ),
        Err(BatchPlanError::CoreSelection {
            error: CoreSelectionError::EmptySelection
        })
    ));
    assert!(!batch_action_supported(BatchPlatform::MacOs, &action));
    let plan = batch_plan(
        BatchPlatform::MacOs,
        &selection,
        &rows,
        &action,
        None,
        &approval(&action, &selection),
    )
    .expect("macos affinity skips");
    assert!(plan.entries.iter().all(|entry| entry.state
        == BatchTargetState::Skipped {
            reason: BatchSkipReason::PlatformUnsupported {
                platform: BatchPlatform::MacOs,
                action_kind: BatchActionKind::Affinity,
            }
        }));
}

#[test]
fn core_mask_is_bounded_sorted_and_hex_encoded() {
    let mask = CpuCoreMask::new([5, 0, 2, 0]).expect("mask");
    assert_eq!(mask.cores(), &[0, 2, 5]);
    assert!(mask.contains(0) && mask.contains(2) && mask.contains(5) && !mask.contains(1));
    assert_eq!(mask.mask_u64(), Some(1 | 4 | 32));
    assert_eq!(mask.hex_mask(), "25");
    let wide = CpuCoreMask::new([0, 3, 63]).expect("wide mask");
    assert_eq!(wide.mask_u64(), Some(0x8000_0000_0000_0009));
    assert_eq!(wide.hex_mask(), "8000000000000009");
    assert_eq!(CpuCoreMask::new([64]).expect("mask").mask_u64(), None);
    let empty = CpuCoreMask::new([]).expect("empty mask");
    assert!(empty.is_empty());
    assert_eq!(empty.hex_mask(), "0");
    assert_eq!(
        CpuCoreMask::new([MAX_CPU_CORE_ID + 1]),
        Err(CpuMaskError::CoreIdOutOfRange {
            core_id: MAX_CPU_CORE_ID + 1,
            maximum: MAX_CPU_CORE_ID,
        })
    );
}

#[test]
fn observed_topology_validates_ids_allowed_set_and_unobserved() {
    let cores = vec![core(0, Some(0)), core(1, Some(0)), core(2, Some(1))];
    let topology = ObservedCpuTopology::new(BatchPlatform::Linux, cores, vec![0, 1, 2])
        .expect("valid topology");
    assert_eq!(topology.platform, BatchPlatform::Linux);
    assert_eq!(topology.allowed_core_ids, vec![0, 1, 2]);
    assert_eq!(
        ObservedCpuTopology::unobserved(BatchPlatform::Linux).validate(),
        Err(CpuTopologyError::NotObserved)
    );
    assert_eq!(
        ObservedCpuTopology::new(
            BatchPlatform::Linux,
            vec![core(0, None), core(0, None)],
            vec![0]
        ),
        Err(CpuTopologyError::DuplicateCoreId { core_id: 0 })
    );
    assert_eq!(
        ObservedCpuTopology::new(BatchPlatform::Linux, topology.cores.clone(), vec![9]),
        Err(CpuTopologyError::UnknownAllowedCore { core_id: 9 })
    );
    assert_eq!(
        ObservedCpuTopology::new(
            BatchPlatform::Linux,
            vec![core(MAX_CPU_CORE_ID + 1, None)],
            vec![MAX_CPU_CORE_ID + 1],
        ),
        Err(CpuTopologyError::CoreIdOutOfRange {
            core_id: MAX_CPU_CORE_ID + 1,
            maximum: MAX_CPU_CORE_ID,
        })
    );
}

#[test]
fn core_selection_modes_resolve_against_observed_topology() {
    let topology = topology();
    let mask = |mode: CoreSelectionMode| resolve_core_selection(&topology, &mode);
    assert_eq!(
        mask(CoreSelectionMode::All).expect("all").cores(),
        &[0, 1, 2]
    );
    assert_eq!(
        mask(CoreSelectionMode::None),
        Err(CoreSelectionError::EmptySelection)
    );
    assert_eq!(
        mask(CoreSelectionMode::Explicit {
            cores: vec![2, 0, 0]
        })
        .expect("explicit")
        .cores(),
        &[0, 2]
    );
    assert_eq!(
        mask(CoreSelectionMode::Explicit { cores: vec![9] }),
        Err(CoreSelectionError::UnknownCoreIds { core_ids: vec![9] })
    );
    assert_eq!(
        mask(CoreSelectionMode::Explicit { cores: vec![3] }),
        Err(CoreSelectionError::DisallowedCoreIds { core_ids: vec![3] })
    );
    assert_eq!(
        mask(CoreSelectionMode::Subtract {
            base: vec![0, 1, 2],
            remove: vec![1]
        })
        .expect("subtract")
        .cores(),
        &[0, 2]
    );
    assert_eq!(
        mask(CoreSelectionMode::AllExcept { remove: vec![2] })
            .expect("except")
            .cores(),
        &[0, 1]
    );
    assert_eq!(
        mask(CoreSelectionMode::Subtract {
            base: vec![0],
            remove: vec![0]
        }),
        Err(CoreSelectionError::EmptySelection)
    );
}

#[test]
fn core_affinity_plan_validates_topology_selection_confirmation_and_mask() {
    let rows = vec![process_row(1, 11, "a"), process_row(2, 22, "b")];
    let selection = ProcessSelection::from_rows(&rows, &[1, 0]).expect("selection");
    let topology = topology();
    let mode = CoreSelectionMode::Explicit { cores: vec![2, 0] };
    let expected = CpuCoreMask::new([0, 2]).expect("mask");
    assert_eq!(
        resolve_core_selection(&topology, &mode).expect("resolve"),
        expected
    );
    let confirmation = CoreAffinityConfirmation::confirmed(&expected, &selection);
    let plan = core_plan(
        BatchPlatform::Linux,
        &selection,
        &rows,
        &topology,
        mode.clone(),
        &confirmation,
        &audit(),
    )
    .expect("valid core plan");
    assert_eq!(plan.mask.cores(), &[0, 2]);
    assert_eq!(plan.mask_hex, "5");
    assert_eq!(frozen_tokens(&plan.targets), vec![(1, 11), (2, 22)]);
    assert_eq!(
        plan.batch_action(),
        BatchAction::SetAffinity(expected.clone())
    );
    assert_eq!(
        core_plan(
            BatchPlatform::MacOs,
            &selection,
            &rows,
            &topology,
            mode.clone(),
            &confirmation,
            &audit(),
        ),
        Err(CoreSelectionError::PlatformUnsupported {
            platform: BatchPlatform::MacOs
        })
    );
    assert_eq!(
        core_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &ObservedCpuTopology::unobserved(BatchPlatform::Linux),
            mode.clone(),
            &confirmation,
            &audit(),
        ),
        Err(CoreSelectionError::Topology {
            error: CpuTopologyError::NotObserved
        })
    );
    assert_eq!(
        core_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &topology,
            CoreSelectionMode::None,
            &confirmation,
            &audit(),
        ),
        Err(CoreSelectionError::EmptySelection)
    );
    assert_eq!(
        core_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &topology,
            CoreSelectionMode::Explicit { cores: vec![9] },
            &confirmation,
            &audit(),
        ),
        Err(CoreSelectionError::UnknownCoreIds { core_ids: vec![9] })
    );
    assert_eq!(
        core_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &topology,
            CoreSelectionMode::Explicit { cores: vec![3] },
            &confirmation,
            &audit(),
        ),
        Err(CoreSelectionError::DisallowedCoreIds { core_ids: vec![3] })
    );
    let mut unconfirmed = confirmation.clone();
    unconfirmed.confirmed = false;
    assert_eq!(
        core_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &topology,
            mode.clone(),
            &unconfirmed,
            &audit(),
        ),
        Err(CoreSelectionError::ConfirmationRequired)
    );
    let mut bad_audit = audit();
    bad_audit.request_id = String::new();
    assert_eq!(
        core_plan(
            BatchPlatform::Linux,
            &selection,
            &rows,
            &topology,
            mode.clone(),
            &confirmation,
            &bad_audit,
        ),
        Err(CoreSelectionError::InvalidAuditField {
            field: BatchAuditField::RequestId
        })
    );
    let stale = ProcessSelection::from_identities(vec![key(1, 11), key(2, 99)]).expect("stale");
    assert!(matches!(
        core_plan(
            BatchPlatform::Linux,
            &stale,
            &rows,
            &topology,
            mode,
            &CoreAffinityConfirmation::confirmed(&expected, &stale),
            &audit(),
        ),
        Err(CoreSelectionError::SelectionInvalid { issues })
            if issues == vec![SelectionTargetIssue::StaleIdentity {
                selected: key(2, 99),
                observed: vec![key(2, 22)],
            }]
    ));
}
