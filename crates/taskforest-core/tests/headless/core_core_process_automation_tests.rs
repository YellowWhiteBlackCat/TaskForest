//! Behavior tests for typed per-program process automation (DIAG-0906).

use super::*;

fn key(pid: u32, token: u64) -> ProcessLiveKey {
    ProcessLiveKey::new(pid, token).expect("non-zero fixture identity")
}

fn path_match(path: &str) -> ProcessAutomationMatch {
    ProcessAutomationMatch {
        executable_path: Some(path.to_owned()),
        case_insensitive: None,
        application_launcher_id: None,
        user: None,
        session_id: None,
    }
}

fn consent(rule_id: &str, risk: bool, elev: bool) -> ProcessAutomationConsent {
    ProcessAutomationConsent {
        rule_id: rule_id.to_owned(),
        granted_by: "operator".into(),
        granted_at_ms: 100,
        risk_acknowledged: risk,
        allow_os_elevation: elev,
    }
}

fn rule(id: &str, path: &str, actions: Vec<AutomationAction>) -> ProcessAutomationRule {
    ProcessAutomationRule::new(id, path_match(path), actions)
}

fn enable(rule: &mut ProcessAutomationRule, risk: bool, elev: bool) {
    rule.enabled = true;
    rule.consent = Some(consent(&rule.id, risk, elev));
}

fn host(
    platform: DiagnosticPlatform,
    processes: Vec<AutomationProcessSnapshot>,
) -> ProcessAutomationSnapshot {
    ProcessAutomationSnapshot {
        platform,
        observed_at_ms: 5_000,
        processes,
        manual_override_targets: Vec::new(),
    }
}

fn proc(pid: u32, path: &str, token: u64) -> AutomationProcessSnapshot {
    AutomationProcessSnapshot {
        pid,
        executable_path: Some(path.to_owned()),
        identity: Some(key(pid, token)),
        current_nice: Some(0),
        current_affinity: Some(vec![0, 1, 2, 3]),
        allowed_cores: Some(vec![0, 1, 2, 3]),
        current_power_preference: Some(PowerPreference::Balanced),
        current_io_priority: Some(ProcessIoPriority::BEST_EFFORT.packed()),
        current_budget_reference: Some("budget-old".into()),
        ..AutomationProcessSnapshot::default()
    }
}

fn entry_for(plan: &ProcessAutomationPlan, pid: u32) -> &ProcessAutomationPlanEntry {
    plan.entries
        .iter()
        .find(|entry| entry.pid == pid)
        .expect("plan entry for pid")
}

#[test]
fn default_off_rule_never_plans_without_enable_and_consent() {
    let mut disabled = rule(
        "r-off",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(5)],
    );
    assert!(!disabled.enabled);
    assert!(disabled.consent.is_none());
    assert_eq!(disabled.retry_max_attempts, 1);

    let input = host(
        DiagnosticPlatform::Linux,
        vec![proc(10, "/usr/bin/worker", 1)],
    );
    let plan =
        dry_run_process_automation(&[disabled.clone()], &input).expect("valid disabled rule");
    assert!(plan.dry_run);
    assert!(plan.entries.is_empty());
    assert!(plan.audit.is_empty());

    // A stored consent alone does not activate a disabled rule, including
    // after a serialize/reload restart round-trip.
    disabled.consent = Some(consent("r-off", false, false));
    let reloaded: ProcessAutomationRule =
        serde_json::from_str(&serde_json::to_string(&disabled).expect("serialize disabled"))
            .expect("reload disabled rule");
    assert!(!reloaded.enabled);
    let plan = dry_run_process_automation(&[reloaded], &input).expect("disabled reloaded");
    assert!(plan.entries.is_empty());

    let mut no_consent = rule(
        "r-no-consent",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(5)],
    );
    no_consent.enabled = true;
    assert_eq!(
        dry_run_process_automation(&[no_consent], &input),
        Err(ProcessAutomationValidationError::ConsentRequired(
            "r-no-consent".into()
        ))
    );

    let mut risk = rule(
        "r-risk",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityTier(PriorityTier::High)],
    );
    enable(&mut risk, false, false);
    assert_eq!(
        dry_run_process_automation(&[risk.clone()], &input),
        Err(ProcessAutomationValidationError::RiskActionWithoutConsent(
            "r-risk".into()
        ))
    );

    // Risk acknowledged is still not permission to silently elevate: the
    // action is typed PrivilegeRequired until elevation consent is explicit.
    risk.consent = Some(consent("r-risk", true, false));
    let plan = dry_run_process_automation(&[risk.clone()], &input).expect("risk acknowledged");
    let entry = entry_for(&plan, 10);
    assert!(entry.planned_actions.is_empty());
    assert_eq!(
        entry.skipped_actions,
        vec![(
            AutomationActionKind::Priority,
            AutomationSkipReason::PrivilegeRequired(
                AutomationActionKind::Priority,
                DiagnosticPlatform::Linux
            )
        )]
    );
    assert!(entry.undo.is_none());

    risk.consent = Some(consent("r-risk", true, true));
    let plan = dry_run_process_automation(&[risk], &input).expect("explicit elevation consent");
    let entry = entry_for(&plan, 10);
    assert_eq!(entry.planned_actions.len(), 1);
    assert!(entry.planned_actions[0].elevation_required);
    assert_eq!(
        entry.planned_actions[0].before,
        AutomationSettingValue::Priority { nice: 0 }
    );
    assert_eq!(
        entry.planned_actions[0].after,
        AutomationSettingValue::Priority { nice: -10 }
    );
}

#[test]
fn exact_executable_path_match_never_fuzzy_and_respects_case_policy() {
    let mut r = rule(
        "r-exact",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(5)],
    );
    enable(&mut r, false, false);
    let input = host(
        DiagnosticPlatform::Linux,
        vec![
            proc(10, "/usr/bin/worker", 1),
            proc(11, "/usr/bin/worker-helper", 2),
            proc(12, "/usr/local/bin/worker", 3),
            proc(13, "/usr/bin/Worker", 4),
            proc(14, "/usr/bin/work", 5),
        ],
    );
    let plan = dry_run_process_automation(&[r.clone()], &input).expect("valid plan");
    assert_eq!(plan.entries.len(), 1, "similar paths/names must not match");
    let entry = entry_for(&plan, 10);
    assert_eq!(
        entry.planned_actions,
        vec![PlannedAutomationAction {
            action_kind: AutomationActionKind::Priority,
            before: AutomationSettingValue::Priority { nice: 0 },
            after: AutomationSettingValue::Priority { nice: 5 },
            elevation_required: false,
        }]
    );
    assert_eq!(entry.undo.as_ref().map_or(0, Vec::len), 1);
    assert_eq!(plan.audit.len(), 1);
    assert!(matches!(
        plan.audit[0].outcome,
        ProcessAutomationAuditOutcome::DryRunPlanned
    ));
    assert!(plan.audit[0].undo_available);

    // Windows platform default is case-insensitive, Linux default is sensitive.
    let win_rule = rule(
        "r-win",
        "C:\\Program Files\\App\\App.exe",
        vec![AutomationAction::PriorityDelta(1)],
    );
    let mut win_enabled = win_rule;
    enable(&mut win_enabled, false, false);
    let lower = process_with(20, "c:\\program files\\app\\app.exe", 6);
    let win_plan = dry_run_process_automation(
        &[win_enabled.clone()],
        &host(DiagnosticPlatform::Windows, vec![lower.clone()]),
    )
    .expect("windows plan");
    assert_eq!(win_plan.entries.len(), 1);
    let linux_plan = dry_run_process_automation(
        &[win_enabled.clone()],
        &host(DiagnosticPlatform::Linux, vec![lower.clone()]),
    )
    .expect("linux plan");
    assert!(linux_plan.entries.is_empty());

    // Explicit case override applies even on a normally sensitive platform.
    let mut insensitive = win_enabled;
    insensitive.match_predicate.case_insensitive = Some(true);
    let linux_plan = dry_run_process_automation(
        &[insensitive],
        &host(DiagnosticPlatform::Linux, vec![lower]),
    )
    .expect("explicit case-insensitive plan");
    assert_eq!(linux_plan.entries.len(), 1);
}

fn process_with(pid: u32, path: &str, token: u64) -> AutomationProcessSnapshot {
    proc(pid, path, token)
}

#[test]
fn user_session_and_application_identity_conditions_filter() {
    let mut r = rule(
        "r-cond",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(5)],
    );
    r.match_predicate.user = Some("alice".into());
    r.match_predicate.session_id = Some("session-1".into());
    enable(&mut r, false, false);

    let mut bob = proc(21, "/usr/bin/worker", 2);
    bob.user = Some("bob".into());
    bob.session_id = Some("session-1".into());
    let mut other_session = proc(22, "/usr/bin/worker", 3);
    other_session.user = Some("alice".into());
    other_session.session_id = Some("session-2".into());
    let mut missing_user = proc(23, "/usr/bin/worker", 4);
    missing_user.session_id = Some("session-1".into());
    let mut alice = proc(20, "/usr/bin/worker", 1);
    alice.user = Some("alice".into());
    alice.session_id = Some("session-1".into());

    let input = host(
        DiagnosticPlatform::Linux,
        vec![alice, bob, other_session, missing_user],
    );
    let plan = dry_run_process_automation(&[r], &input).expect("condition plan");
    assert_eq!(plan.entries.len(), 2);
    let matched = entry_for(&plan, 20);
    assert_eq!(matched.planned_actions.len(), 1);
    assert!(matched.process_skip.is_none());
    let unavailable = entry_for(&plan, 23);
    assert!(unavailable.planned_actions.is_empty());
    assert_eq!(
        unavailable.process_skip,
        Some(AutomationSkipReason::MissingPredicateEvidence)
    );

    // Application identity is matched by exact launcher id, never display text.
    let mut app_rule = ProcessAutomationRule::new(
        "r-app",
        ProcessAutomationMatch {
            application_launcher_id: Some("org.example.App".into()),
            ..ProcessAutomationMatch::default()
        },
        vec![AutomationAction::PriorityDelta(2)],
    );
    enable(&mut app_rule, false, false);
    let mut same_app = proc(30, "/opt/app/app", 9);
    same_app.application_launcher_id = Some("org.example.App".into());
    let mut similar_app = proc(31, "/opt/app/app", 10);
    similar_app.application_launcher_id = Some("org.example.App.Helper".into());
    let mut no_app = proc(32, "/opt/app/app", 11);
    no_app.application_launcher_id = None;
    let plan = dry_run_process_automation(
        &[app_rule],
        &host(
            DiagnosticPlatform::Linux,
            vec![same_app, similar_app, no_app],
        ),
    )
    .expect("app identity plan");
    assert_eq!(plan.entries.len(), 2);
    assert_eq!(entry_for(&plan, 30).planned_actions.len(), 1);
    assert_eq!(
        entry_for(&plan, 32).process_skip,
        Some(AutomationSkipReason::MissingPredicateEvidence)
    );
}

#[test]
fn conflict_precedence_is_deterministic_and_explained() {
    let mut low = rule(
        "r-low",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(1)],
    );
    enable(&mut low, false, false);
    low.precedence = 1;
    let mut high_b = rule(
        "r-high-b",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(2)],
    );
    enable(&mut high_b, false, false);
    high_b.precedence = 5;
    let mut high_a = rule(
        "r-high-a",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(3)],
    );
    enable(&mut high_a, false, false);
    high_a.precedence = 5;

    let input = host(
        DiagnosticPlatform::Linux,
        vec![proc(10, "/usr/bin/worker", 1)],
    );
    let plan_one =
        dry_run_process_automation(&[low.clone(), high_b.clone(), high_a.clone()], &input)
            .expect("conflict plan");
    let plan_two =
        dry_run_process_automation(&[high_a.clone(), low.clone(), high_b.clone()], &input)
            .expect("reversed conflict plan");
    assert_eq!(
        plan_one, plan_two,
        "conflict order must not depend on input order"
    );

    let entry = entry_for(&plan_one, 10);
    assert_eq!(entry.winning_rule_id.as_deref(), Some("r-high-a"));
    assert_eq!(
        entry.planned_actions[0].after,
        AutomationSettingValue::Priority { nice: 3 }
    );
    assert_eq!(entry.conflicts.len(), 2);
    assert_eq!(
        entry.conflicts[0],
        AutomationRuleConflict {
            winner_rule_id: "r-high-a".into(),
            loser_rule_id: "r-high-b".into(),
            resolution: AutomationConflictResolution::RuleIdTieBreak,
        }
    );
    assert!(entry.conflicts[0].explanation().contains("r-high-a"));
    assert!(entry.conflicts[0].explanation().contains("tie-break"));
    assert_eq!(
        entry.conflicts[1],
        AutomationRuleConflict {
            winner_rule_id: "r-high-a".into(),
            loser_rule_id: "r-low".into(),
            resolution: AutomationConflictResolution::HigherPrecedence {
                winner: 5,
                loser: 1
            },
        }
    );
    assert!(entry.conflicts[1].explanation().contains("precedence"));
    let conflict_audits: Vec<_> = plan_one
        .audit
        .iter()
        .filter(|a| matches!(a.outcome, ProcessAutomationAuditOutcome::ConflictResolved))
        .collect();
    assert_eq!(conflict_audits.len(), 2);
    assert_eq!(
        conflict_audits[0].related_rule_id.as_deref(),
        Some("r-high-b")
    );
    assert_eq!(conflict_audits[1].related_rule_id.as_deref(), Some("r-low"));

    // Manual actions override automation and are skipped, not silently rerouted.
    let mut overridden = input.clone();
    overridden.manual_override_targets = vec![key(10, 1)];
    for r in [low, high_b] {
        let plan = dry_run_process_automation(std::slice::from_ref(&r), &overridden)
            .expect("override plan");
        let entry = entry_for(&plan, 10);
        assert_eq!(
            entry.process_skip,
            Some(AutomationSkipReason::ManualOverride(r.id.clone()))
        );
        assert!(entry.planned_actions.is_empty());
    }
}

#[test]
fn dry_run_plan_has_before_after_undo_and_typed_skips() {
    let mut all = rule(
        "r-all",
        "/usr/bin/worker",
        vec![
            AutomationAction::PriorityDelta(5),
            AutomationAction::Affinity(vec![0, 2]),
            AutomationAction::Power(PowerPreference::Efficiency),
            AutomationAction::IoPriority(ProcessIoPriority::IDLE),
            AutomationAction::BudgetReference("budget-new".into()),
        ],
    );
    enable(&mut all, false, false);
    let input = host(
        DiagnosticPlatform::Linux,
        vec![proc(10, "/usr/bin/worker", 1)],
    );
    let plan = dry_run_process_automation(&[all], &input).expect("full plan");
    let entry = entry_for(&plan, 10);
    assert_eq!(entry.planned_actions.len(), 5);
    assert!(entry.skipped_actions.is_empty());
    assert!(entry.process_skip.is_none());
    assert_eq!(
        entry.planned_actions[0].before,
        AutomationSettingValue::Priority { nice: 0 }
    );
    assert_eq!(
        entry.planned_actions[0].after,
        AutomationSettingValue::Priority { nice: 5 }
    );
    assert_eq!(
        entry.planned_actions[1].before,
        AutomationSettingValue::Affinity {
            cores: vec![0, 1, 2, 3]
        }
    );
    assert_eq!(
        entry.planned_actions[1].after,
        AutomationSettingValue::Affinity { cores: vec![0, 2] }
    );
    assert_eq!(
        entry.planned_actions[2].after,
        AutomationSettingValue::PowerPreference {
            preference: PowerPreference::Efficiency
        }
    );
    assert_eq!(
        entry.planned_actions[3].before,
        AutomationSettingValue::IoPriority {
            packed: ProcessIoPriority::BEST_EFFORT.packed()
        }
    );
    assert_eq!(
        entry.planned_actions[3].after,
        AutomationSettingValue::IoPriority {
            packed: ProcessIoPriority::IDLE.packed()
        }
    );
    assert_eq!(
        entry.planned_actions[4].before,
        AutomationSettingValue::BudgetReference {
            reference_id: Some("budget-old".into())
        }
    );
    assert_eq!(
        entry.planned_actions[4].after,
        AutomationSettingValue::BudgetReference {
            reference_id: Some("budget-new".into())
        }
    );
    let undo = entry.undo.as_ref().expect("undo plan");
    assert_eq!(undo.len(), 5);
    for (step, action) in undo.iter().zip(&entry.planned_actions) {
        assert_eq!(step.action_kind, action.action_kind);
        assert_eq!(step.expected_current, action.after);
        assert_eq!(step.restore_to, action.before);
    }
    assert_eq!(
        plan.audit
            .iter()
            .filter(|a| matches!(a.outcome, ProcessAutomationAuditOutcome::DryRunPlanned))
            .count(),
        5
    );
    assert!(
        plan.audit
            .iter()
            .all(|a| a.undo_available && a.pid == 10 && a.target == Some(key(10, 1)))
    );

    // Missing baselines produce typed skip reasons, never fabricated values.
    let mut priority_rule = rule(
        "r-prio",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(5)],
    );
    enable(&mut priority_rule, false, false);
    let mut no_nice = proc(31, "/usr/bin/worker", 2);
    no_nice.current_nice = None;
    let plan = dry_run_process_automation(
        &[priority_rule],
        &host(DiagnosticPlatform::Linux, vec![no_nice]),
    )
    .expect("missing baseline plan");
    let entry = entry_for(&plan, 31);
    assert!(entry.planned_actions.is_empty());
    assert_eq!(
        entry.skipped_actions,
        vec![(
            AutomationActionKind::Priority,
            AutomationSkipReason::MissingBaseline(AutomationActionKind::Priority)
        )]
    );

    let mut affinity_rule = rule(
        "r-aff",
        "/usr/bin/worker",
        vec![AutomationAction::Affinity(vec![0, 2])],
    );
    enable(&mut affinity_rule, false, false);
    let mut disallowed = proc(32, "/usr/bin/worker", 3);
    disallowed.allowed_cores = Some(vec![0, 1]);
    let plan = dry_run_process_automation(
        &[affinity_rule.clone()],
        &host(DiagnosticPlatform::Linux, vec![disallowed]),
    )
    .expect("affinity mask plan");
    assert_eq!(
        entry_for(&plan, 32).skipped_actions,
        vec![(
            AutomationActionKind::Affinity,
            AutomationSkipReason::AffinityOutsideAllowedCores(vec![2])
        )]
    );
    let mut no_allowed = proc(33, "/usr/bin/worker", 4);
    no_allowed.allowed_cores = None;
    let plan = dry_run_process_automation(
        &[affinity_rule],
        &host(DiagnosticPlatform::Linux, vec![no_allowed]),
    )
    .expect("allowed core unavailable plan");
    assert_eq!(
        entry_for(&plan, 33).skipped_actions,
        vec![(
            AutomationActionKind::Affinity,
            AutomationSkipReason::AllowedCoreSetUnavailable
        )]
    );

    // Missing executable path evidence fails closed as predicate unavailable.
    let mut no_path = proc(34, "/usr/bin/worker", 5);
    no_path.executable_path = None;
    let mut exact = rule(
        "r-exact",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(1)],
    );
    enable(&mut exact, false, false);
    let plan =
        dry_run_process_automation(&[exact], &host(DiagnosticPlatform::Linux, vec![no_path]))
            .expect("missing path plan");
    let entry = entry_for(&plan, 34);
    assert_eq!(
        entry.process_skip,
        Some(AutomationSkipReason::MissingPredicateEvidence)
    );
    assert!(entry.planned_actions.is_empty());
}

#[test]
fn stale_missing_identity_and_group_rows_are_refused() {
    let mut r = rule(
        "r-id",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(5)],
    );
    enable(&mut r, false, false);

    let mut stale = proc(40, "/usr/bin/worker", 1);
    stale.identity = None;
    stale.identity_state = None;
    let mut denied = proc(41, "/usr/bin/worker", 2);
    denied.identity = None;
    denied.identity_state = Some(DiagnosticEvidenceState::PermissionDenied);
    let mut group = proc(42, "/usr/bin/worker", 3);
    group.is_group_or_root_row = true;
    let mut group_no_id = proc(43, "/usr/bin/worker", 4);
    group_no_id.is_group_or_root_row = true;
    group_no_id.identity = None;
    let child = proc(44, "/usr/bin/worker", 5);

    let plan = dry_run_process_automation(
        &[r],
        &host(
            DiagnosticPlatform::Linux,
            vec![stale, denied, group, group_no_id, child],
        ),
    )
    .expect("identity plan");
    assert_eq!(
        entry_for(&plan, 40).process_skip,
        Some(AutomationSkipReason::IdentityUnavailable(
            DiagnosticEvidenceState::MissingObservation
        ))
    );
    assert_eq!(
        entry_for(&plan, 41).process_skip,
        Some(AutomationSkipReason::IdentityUnavailable(
            DiagnosticEvidenceState::PermissionDenied
        ))
    );
    assert_eq!(
        entry_for(&plan, 42).process_skip,
        Some(AutomationSkipReason::GroupOrRootRowNotActionable)
    );
    assert_eq!(
        entry_for(&plan, 43).process_skip,
        Some(AutomationSkipReason::GroupOrRootRowNotActionable)
    );
    assert!(entry_for(&plan, 44).planned_actions.len() == 1);
    for pid in [40, 41, 42, 43] {
        let entry = entry_for(&plan, pid);
        assert!(entry.planned_actions.is_empty());
        assert!(entry.undo.is_none());
    }
}

#[test]
fn unsupported_platform_reports_typed_unsupported_outcomes() {
    use DiagnosticPlatform::{Linux, MacOs, Windows};
    let all = [
        AutomationActionKind::Priority,
        AutomationActionKind::Affinity,
        AutomationActionKind::PowerPreference,
        AutomationActionKind::IoPriority,
        AutomationActionKind::ResourceBudget,
    ];
    for kind in all {
        assert_eq!(
            process_automation_action_support(Linux, kind),
            AutomationCapabilitySupport::Supported
        );
        assert_eq!(
            process_automation_action_support(Windows, kind),
            if kind == AutomationActionKind::IoPriority {
                AutomationCapabilitySupport::Unsupported
            } else {
                AutomationCapabilitySupport::Supported
            }
        );
        assert_eq!(
            process_automation_action_support(MacOs, kind),
            if kind == AutomationActionKind::Priority {
                AutomationCapabilitySupport::Supported
            } else {
                AutomationCapabilitySupport::Unsupported
            }
        );
    }

    let mut mac_aff = rule(
        "r-mac-aff",
        "/usr/bin/worker",
        vec![AutomationAction::Affinity(vec![0])],
    );
    enable(&mut mac_aff, false, false);
    let plan = dry_run_process_automation(
        &[mac_aff],
        &host(MacOs, vec![proc(10, "/usr/bin/worker", 1)]),
    )
    .expect("mac plan");
    let entry = entry_for(&plan, 10);
    assert!(entry.planned_actions.is_empty());
    assert_eq!(
        entry.skipped_actions,
        vec![(
            AutomationActionKind::Affinity,
            AutomationSkipReason::PlatformUnsupported(AutomationActionKind::Affinity, MacOs)
        )]
    );
    assert!(entry.undo.is_none());
    assert_eq!(
        plan.audit[0].outcome,
        ProcessAutomationAuditOutcome::DryRunSkipped
    );

    let mut win_io = rule(
        "r-win-io",
        "C:\\worker.exe",
        vec![AutomationAction::IoPriority(ProcessIoPriority::IDLE)],
    );
    enable(&mut win_io, false, false);
    let plan = dry_run_process_automation(
        &[win_io],
        &host(Windows, vec![proc(11, "C:\\worker.exe", 2)]),
    )
    .expect("windows io plan");
    assert_eq!(
        entry_for(&plan, 11).skipped_actions,
        vec![(
            AutomationActionKind::IoPriority,
            AutomationSkipReason::PlatformUnsupported(AutomationActionKind::IoPriority, Windows)
        )]
    );
}

#[test]
fn undo_restores_prior_values_and_reports_partial_failure() {
    let mut r = rule(
        "r-undo",
        "/usr/bin/worker",
        vec![
            AutomationAction::PriorityDelta(5),
            AutomationAction::IoPriority(ProcessIoPriority::IDLE),
        ],
    );
    enable(&mut r, false, false);
    let before = proc(50, "/usr/bin/worker", 7);
    let plan = dry_run_process_automation(&[r], &host(DiagnosticPlatform::Linux, vec![before]))
        .expect("plan");
    let entry = entry_for(&plan, 50);
    let steps = entry.undo.as_ref().expect("undo steps");
    assert_eq!(steps.len(), 2);
    assert_eq!(
        steps[0].restore_to,
        AutomationSettingValue::Priority { nice: 0 }
    );
    assert_eq!(
        steps[1].restore_to,
        AutomationSettingValue::IoPriority {
            packed: ProcessIoPriority::BEST_EFFORT.packed()
        }
    );

    // After-state snapshot matches expected_current for both steps.
    let mut after = proc(50, "/usr/bin/worker", 7);
    after.current_nice = Some(5);
    after.current_io_priority = Some(ProcessIoPriority::IDLE.packed());

    let mut applied = Vec::new();
    let result = execute_process_automation_undo(
        entry.winning_rule_id.as_deref().expect("rule id"),
        key(50, 7),
        steps,
        &[after.clone()],
        9_000,
        |step| {
            applied.push(step.restore_to.clone());
            if step.action_kind == AutomationActionKind::IoPriority {
                Err(FailureKind::PermissionDenied)
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(applied.len(), 2);
    assert_eq!(result.outcomes[0], ProcessAutomationUndoOutcome::Restored);
    assert_eq!(
        result.outcomes[1],
        ProcessAutomationUndoOutcome::Failed(AutomationUndoFailure::ApplyFailed(
            FailureKind::PermissionDenied
        ))
    );
    assert_eq!(result.audit.len(), 2);
    assert_eq!(
        result.audit[0].outcome,
        ProcessAutomationAuditOutcome::UndoRestored
    );
    assert_eq!(
        result.audit[1].outcome,
        ProcessAutomationAuditOutcome::UndoFailed(AutomationUndoFailure::ApplyFailed(
            FailureKind::PermissionDenied
        ))
    );
    assert!(!result.audit[0].undo_available);

    // Full success restores every step.
    let result = execute_process_automation_undo(
        "r-undo",
        key(50, 7),
        steps,
        &[after.clone()],
        9_001,
        |_| Ok(()),
    );
    assert!(
        result
            .outcomes
            .iter()
            .all(|o| *o == ProcessAutomationUndoOutcome::Restored)
    );
    assert!(
        result
            .audit
            .iter()
            .all(|a| a.outcome == ProcessAutomationAuditOutcome::UndoRestored)
    );

    // Stale identity fails closed before invoking the adapter.
    let mut reused = after.clone();
    reused.identity = Some(key(50, 8));
    let mut calls = 0;
    let result =
        execute_process_automation_undo("r-undo", key(50, 7), steps, &[reused], 9_002, |_| {
            calls += 1;
            Ok(())
        });
    assert_eq!(calls, 0);
    assert!(result.outcomes.iter().all(
        |o| *o == ProcessAutomationUndoOutcome::Failed(AutomationUndoFailure::IdentityChanged)
    ));

    // Missing target is distinct from identity change.
    let result =
        execute_process_automation_undo("r-undo", key(50, 7), steps, &[], 9_003, |_| Ok(()));
    assert!(
        result
            .outcomes
            .iter()
            .all(|o| *o
                == ProcessAutomationUndoOutcome::Failed(AutomationUndoFailure::TargetNotFound))
    );

    // Current value drift is reported as typed StateChanged, not overwritten.
    let mut drifted = after;
    drifted.current_nice = Some(9);
    let result =
        execute_process_automation_undo("r-undo", key(50, 7), steps, &[drifted], 9_004, |_| Ok(()));
    assert_eq!(
        result.outcomes[0],
        ProcessAutomationUndoOutcome::Failed(AutomationUndoFailure::StateChanged(
            AutomationActionKind::Priority
        ))
    );
    assert_eq!(result.outcomes[1], ProcessAutomationUndoOutcome::Restored);

    // Budget reference undo restores the prior reference value.
    let mut budget_rule = rule(
        "r-budget",
        "/usr/bin/worker",
        vec![AutomationAction::BudgetReference("budget-new".into())],
    );
    enable(&mut budget_rule, false, false);
    let plan = dry_run_process_automation(
        &[budget_rule],
        &host(
            DiagnosticPlatform::Linux,
            vec![proc(51, "/usr/bin/worker", 9)],
        ),
    )
    .expect("budget plan");
    let entry = entry_for(&plan, 51);
    let steps = entry.undo.as_ref().expect("budget undo");
    assert_eq!(steps.len(), 1);
    assert_eq!(
        steps[0].expected_current,
        AutomationSettingValue::BudgetReference {
            reference_id: Some("budget-new".into())
        }
    );
    assert_eq!(
        steps[0].restore_to,
        AutomationSettingValue::BudgetReference {
            reference_id: Some("budget-old".into())
        }
    );
    let mut after_budget = proc(51, "/usr/bin/worker", 9);
    after_budget.current_budget_reference = Some("budget-new".into());
    let mut restored_to = None;
    let result = execute_process_automation_undo(
        "r-budget",
        key(51, 9),
        steps,
        &[after_budget],
        9_005,
        |step| {
            restored_to = Some(step.restore_to.clone());
            Ok(())
        },
    );
    assert_eq!(
        result.outcomes,
        vec![ProcessAutomationUndoOutcome::Restored]
    );
    assert_eq!(
        restored_to,
        Some(AutomationSettingValue::BudgetReference {
            reference_id: Some("budget-old".into())
        })
    );
}

#[test]
fn retry_guard_is_bounded_and_prevents_storms() {
    assert!(ProcessAutomationRetryGuard::new(0).is_none());
    assert!(ProcessAutomationRetryGuard::new(MAX_AUTOMATION_RETRY_ATTEMPTS + 1).is_none());
    let mut guard = ProcessAutomationRetryGuard::new(MAX_AUTOMATION_RETRY_ATTEMPTS).expect("guard");
    assert_eq!(guard.attempts, 0);
    assert!(guard.can_attempt());

    let mut decisions = Vec::new();
    for _ in 0..10 {
        decisions.push(guard.record_failure(FailureKind::TimedOut));
    }
    assert_eq!(
        decisions[0],
        ProcessAutomationRetryDecision::RetryAllowed {
            next_attempt: 2,
            max_attempts: 3
        }
    );
    assert_eq!(
        decisions[1],
        ProcessAutomationRetryDecision::RetryAllowed {
            next_attempt: 3,
            max_attempts: 3
        }
    );
    for decision in &decisions[2..] {
        assert_eq!(
            decision,
            &ProcessAutomationRetryDecision::RetryExhausted { attempts: 3 }
        );
    }
    assert_eq!(guard.attempts, 3, "attempts never exceed the bound");
    assert!(guard.halted);
    assert!(!guard.can_attempt());

    let mut denied = ProcessAutomationRetryGuard::new(3).expect("guard");
    assert_eq!(
        denied.record_failure(FailureKind::PermissionDenied),
        ProcessAutomationRetryDecision::NonRetryable(FailureKind::PermissionDenied)
    );
    assert!(denied.halted);
    assert_eq!(denied.attempts, 1);
    assert_eq!(
        denied.record_failure(FailureKind::Unsupported),
        ProcessAutomationRetryDecision::RetryExhausted { attempts: 1 }
    );
    assert_eq!(denied.attempts, 1);

    let mut default_policy = rule(
        "r-retry",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityDelta(1)],
    );
    assert_eq!(default_policy.retry_max_attempts, 1);
    default_policy.retry_max_attempts = 0;
    assert!(matches!(
        validate_process_automation_rules(&[default_policy]),
        Err(ProcessAutomationValidationError::InvalidRetryBound(0))
    ));
}

#[test]
fn validation_reports_typed_failures() {
    use ProcessAutomationValidationError;
    let valid_actions = || vec![AutomationAction::PriorityDelta(5)];

    let empty_id = rule("   ", "/usr/bin/worker", valid_actions());
    assert_eq!(
        validate_process_automation_rules(&[empty_id]),
        Err(ProcessAutomationValidationError::EmptyRuleId)
    );

    let dup_a = rule("dup", "/usr/bin/worker", valid_actions());
    let dup_b = rule("dup", "/usr/bin/other", valid_actions());
    assert_eq!(
        validate_process_automation_rules(&[dup_a, dup_b]),
        Err(ProcessAutomationValidationError::DuplicateRuleId(
            "dup".into()
        ))
    );

    for mask in [
        vec![],
        vec![0, 0],
        vec![2, 1],
        vec![MAX_AUTOMATION_AFFINITY_CORE + 1],
    ] {
        let bad = rule(
            "bad-mask",
            "/usr/bin/worker",
            vec![AutomationAction::Affinity(mask)],
        );
        assert_eq!(
            validate_process_automation_rules(&[bad]),
            Err(ProcessAutomationValidationError::InvalidAffinityMask)
        );
    }

    for path in ["worker.exe", "/usr/bin/*", "C:\\bad?path", ""] {
        let bad = rule("bad-path", path, valid_actions());
        assert_eq!(
            validate_process_automation_rules(&[bad]),
            Err(ProcessAutomationValidationError::InvalidExecutablePath)
        );
    }

    let no_target = ProcessAutomationRule::new(
        "no-target",
        ProcessAutomationMatch {
            user: Some("alice".into()),
            ..ProcessAutomationMatch::default()
        },
        valid_actions(),
    );
    assert_eq!(
        validate_process_automation_rules(&[no_target]),
        Err(ProcessAutomationValidationError::InvalidMatchPredicate)
    );
    let mut empty_user = rule("empty-user", "/usr/bin/worker", valid_actions());
    empty_user.match_predicate.user = Some(" ".into());
    assert_eq!(
        validate_process_automation_rules(&[empty_user]),
        Err(ProcessAutomationValidationError::InvalidMatchPredicate)
    );

    let no_actions = rule("no-actions", "/usr/bin/worker", vec![]);
    assert_eq!(
        validate_process_automation_rules(&[no_actions]),
        Err(ProcessAutomationValidationError::NoActions)
    );

    let conflict = rule(
        "conflict-actions",
        "/usr/bin/worker",
        vec![
            AutomationAction::PriorityTier(PriorityTier::Normal),
            AutomationAction::PriorityDelta(5),
        ],
    );
    assert_eq!(
        validate_process_automation_rules(&[conflict]),
        Err(ProcessAutomationValidationError::ConflictingActions)
    );

    for delta in [0, -21, 20] {
        let bad = rule(
            "bad-delta",
            "/usr/bin/worker",
            vec![AutomationAction::PriorityDelta(delta)],
        );
        assert_eq!(
            validate_process_automation_rules(&[bad]),
            Err(ProcessAutomationValidationError::InvalidPriorityDelta(
                delta
            ))
        );
    }

    let bad_io = ProcessIoPriority {
        class: ProcessIoPriorityClass::RealTime,
        level: 1,
    };
    let bad_io_rule = rule(
        "bad-io",
        "/usr/bin/worker",
        vec![AutomationAction::IoPriority(bad_io)],
    );
    assert_eq!(
        validate_process_automation_rules(&[bad_io_rule]),
        Err(ProcessAutomationValidationError::InvalidIoPriority)
    );
    let bad_io_level = ProcessIoPriority {
        class: ProcessIoPriorityClass::BestEffort,
        level: 8,
    };
    let bad_io_rule = rule(
        "bad-io-level",
        "/usr/bin/worker",
        vec![AutomationAction::IoPriority(bad_io_level)],
    );
    assert_eq!(
        validate_process_automation_rules(&[bad_io_rule]),
        Err(ProcessAutomationValidationError::InvalidIoPriority)
    );

    for reference in [
        String::new(),
        " leading".to_owned(),
        "x".repeat(MAX_AUTOMATION_BUDGET_REF_CHARS + 1),
    ] {
        let bad = rule(
            "bad-budget",
            "/usr/bin/worker",
            vec![AutomationAction::BudgetReference(reference)],
        );
        assert_eq!(
            validate_process_automation_rules(&[bad]),
            Err(ProcessAutomationValidationError::InvalidBudgetReference)
        );
    }

    let mut mismatched = rule("scope", "/usr/bin/worker", valid_actions());
    mismatched.consent = Some(consent("other-rule", false, false));
    assert_eq!(
        validate_process_automation_rules(&[mismatched]),
        Err(ProcessAutomationValidationError::ConsentScopeMismatch)
    );
    let mut blank_grantor = rule("grantor", "/usr/bin/worker", valid_actions());
    blank_grantor.consent = Some(ProcessAutomationConsent {
        granted_by: " ".into(),
        ..consent("grantor", false, false)
    });
    assert_eq!(
        validate_process_automation_rules(&[blank_grantor]),
        Err(ProcessAutomationValidationError::ConsentGrantorMissing(
            "grantor".into()
        ))
    );

    let mut enabled = rule("enabled", "/usr/bin/worker", valid_actions());
    enabled.enabled = true;
    assert_eq!(
        validate_process_automation_rules(&[enabled]),
        Err(ProcessAutomationValidationError::ConsentRequired(
            "enabled".into()
        ))
    );

    let mut too_many = Vec::new();
    for index in 0..=MAX_AUTOMATION_RULES {
        too_many.push(rule(
            &format!("r{index}"),
            "/usr/bin/worker",
            valid_actions(),
        ));
    }
    assert_eq!(
        validate_process_automation_rules(&too_many),
        Err(ProcessAutomationValidationError::TooManyRules(
            MAX_AUTOMATION_RULES + 1
        ))
    );

    // A disabled risk rule with no consent is a valid default-off draft.
    let draft = rule(
        "draft",
        "/usr/bin/worker",
        vec![AutomationAction::PriorityTier(PriorityTier::High)],
    );
    assert!(validate_process_automation_rules(&[draft]).is_ok());
}

#[test]
fn serde_round_trips_rule_snapshot_and_plan() {
    let mut r = ProcessAutomationRule::new(
        "r-serde",
        ProcessAutomationMatch {
            executable_path: Some("/usr/bin/worker".into()),
            case_insensitive: Some(false),
            application_launcher_id: Some("org.example.App".into()),
            user: Some("alice".into()),
            session_id: Some("session-1".into()),
        },
        vec![
            AutomationAction::PriorityTier(PriorityTier::Low),
            AutomationAction::Affinity(vec![0, 3]),
            AutomationAction::Power(PowerPreference::Efficiency),
            AutomationAction::IoPriority(ProcessIoPriority::IDLE),
            AutomationAction::BudgetReference("budget-a".into()),
        ],
    );
    r.precedence = 4;
    r.retry_max_attempts = 2;
    r.consent = Some(consent("r-serde", true, true));
    r.enabled = true;
    let encoded = serde_json::to_string(&r).expect("rule serializes");
    let decoded: ProcessAutomationRule = serde_json::from_str(&encoded).expect("rule decodes");
    assert_eq!(decoded, r);

    let mut process = proc(60, "/usr/bin/worker", 99);
    process.user = Some("alice".into());
    process.session_id = Some("session-1".into());
    process.application_launcher_id = Some("org.example.App".into());
    let input = host(DiagnosticPlatform::Linux, vec![process]);
    let encoded = serde_json::to_string(&input).expect("snapshot serializes");
    let decoded: ProcessAutomationSnapshot =
        serde_json::from_str(&encoded).expect("snapshot decodes");
    assert_eq!(decoded, input);

    let plan = dry_run_process_automation(&[r], &input).expect("plan");
    assert_eq!(plan.entries.len(), 1);
    let encoded = serde_json::to_string(&plan).expect("plan serializes");
    let decoded: ProcessAutomationPlan = serde_json::from_str(&encoded).expect("plan decodes");
    assert_eq!(decoded, plan);
}
