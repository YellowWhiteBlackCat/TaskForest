//! Typed per-program process automation rules, dry-run planning, conflict
//! precedence, consent, audit and undo (DIAG-0906).
//!
//! Pure model: no clock, no OS reads/writes, no process mutation. Rules match
//! exact executable paths or verified application identities, are disabled by
//! default, require explicit rule-scoped consent before planning, resolve
//! conflicts deterministically by explicit precedence then rule id, and report
//! typed skip, permission, unsupported, audit, undo and bounded-retry state.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::core::FailureKind;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::on_demand_diagnostics::DiagnosticPlatform;
use crate::core::process::identity::ProcessLiveKey;
use crate::core::process::{PriorityTier, ProcessIoPriority, ProcessIoPriorityClass};

pub const MAX_AUTOMATION_RULES: usize = 256;
pub const MAX_AUTOMATION_RULE_ID_CHARS: usize = 128;
pub const MAX_AUTOMATION_PATH_CHARS: usize = 4096;
pub const MAX_AUTOMATION_BUDGET_REF_CHARS: usize = 128;
pub const MAX_AUTOMATION_AFFINITY_CORE: u32 = 4095;
pub const MAX_AUTOMATION_RETRY_ATTEMPTS: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AutomationCapabilitySupport {
    Supported,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AutomationActionKind {
    Priority,
    Affinity,
    PowerPreference,
    IoPriority,
    ResourceBudget,
}

/// Platform support declaration; unavailable actions are typed `Unsupported`.
#[must_use]
pub const fn process_automation_action_support(
    platform: DiagnosticPlatform,
    kind: AutomationActionKind,
) -> AutomationCapabilitySupport {
    match (platform, kind) {
        (
            DiagnosticPlatform::MacOs,
            AutomationActionKind::Affinity
            | AutomationActionKind::PowerPreference
            | AutomationActionKind::IoPriority
            | AutomationActionKind::ResourceBudget,
        )
        | (DiagnosticPlatform::Windows, AutomationActionKind::IoPriority) => {
            AutomationCapabilitySupport::Unsupported
        }
        _ => AutomationCapabilitySupport::Supported,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProcessAutomationMatch {
    pub executable_path: Option<String>,
    /// `None` uses the platform default: sensitive on Linux/macOS, insensitive on Windows.
    pub case_insensitive: Option<bool>,
    pub application_launcher_id: Option<String>,
    pub user: Option<String>,
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PowerPreference {
    Efficiency,
    Balanced,
    Performance,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationAction {
    PriorityTier(PriorityTier),
    PriorityDelta(i8),
    Affinity(Vec<u32>),
    Power(PowerPreference),
    IoPriority(ProcessIoPriority),
    BudgetReference(String),
}

#[rustfmt::skip]
impl AutomationAction {
    #[must_use]
    pub fn kind(&self) -> AutomationActionKind {
        match self {
            Self::PriorityTier(_) | Self::PriorityDelta(_) => AutomationActionKind::Priority,
            Self::Affinity(_) => AutomationActionKind::Affinity,
            Self::Power(_) => AutomationActionKind::PowerPreference,
            Self::IoPriority(_) => AutomationActionKind::IoPriority,
            Self::BudgetReference(_) => AutomationActionKind::ResourceBudget,
        }
    }

    fn has_risk(&self) -> bool {
        match self {
            Self::PriorityTier(PriorityTier::High) => true,
            Self::PriorityDelta(delta) => *delta < 0,
            Self::IoPriority(io) => io.class == ProcessIoPriorityClass::RealTime,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessAutomationConsent {
    pub rule_id: String,
    pub granted_by: String,
    pub granted_at_ms: u64,
    pub risk_acknowledged: bool,
    pub allow_os_elevation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessAutomationRule {
    pub id: String,
    pub enabled: bool,
    pub precedence: i32,
    pub match_predicate: ProcessAutomationMatch,
    pub actions: Vec<AutomationAction>,
    pub consent: Option<ProcessAutomationConsent>,
    pub retry_max_attempts: u8,
}

#[rustfmt::skip]
impl ProcessAutomationRule {
    #[must_use]
    pub fn new(id: impl Into<String>, match_predicate: ProcessAutomationMatch, actions: Vec<AutomationAction>) -> Self {
        Self { id: id.into(), enabled: false, precedence: 0, match_predicate, actions, consent: None, retry_max_attempts: 1 }
    }

    fn validate(&self) -> Result<(), ProcessAutomationValidationError> {
        use ProcessAutomationValidationError;
        let ensure = |ok: bool, error: ProcessAutomationValidationError| -> Result<(), ProcessAutomationValidationError> { if ok { Ok(()) } else { Err(error) } };
        ensure(!self.id.trim().is_empty(), ProcessAutomationValidationError::EmptyRuleId)?;
        ensure(self.id.trim() == self.id && self.id.chars().count() <= MAX_AUTOMATION_RULE_ID_CHARS, ProcessAutomationValidationError::InvalidRuleId(self.id.clone()))?;
        let p = &self.match_predicate;
        let empty = |value: &Option<String>| value.as_deref().is_some_and(|v| v.trim().is_empty());
        ensure(
            (p.executable_path.is_some() || p.application_launcher_id.is_some())
                && !empty(&p.application_launcher_id) && !empty(&p.user) && !empty(&p.session_id),
            ProcessAutomationValidationError::InvalidMatchPredicate,
        )?;
        if let Some(path) = &p.executable_path { validate_exact_path(path)?; }
        ensure(!self.actions.is_empty(), ProcessAutomationValidationError::NoActions)?;
        let mut kinds = Vec::new();
        for action in &self.actions {
            let kind = action.kind();
            ensure(!kinds.contains(&kind), ProcessAutomationValidationError::ConflictingActions)?;
            kinds.push(kind);
            match action {
                AutomationAction::PriorityDelta(d) if *d == 0 || !(-20..=19).contains(d) => return Err(ProcessAutomationValidationError::InvalidPriorityDelta(*d)),
                AutomationAction::Affinity(cores) => validate_affinity_mask(cores)?,
                AutomationAction::IoPriority(io) => validate_io_priority(*io)?,
                AutomationAction::BudgetReference(r) => validate_budget_ref(r)?,
                _ => {}
            }
        }
        match &self.consent {
            Some(c) => {
                ensure(c.rule_id == self.id, ProcessAutomationValidationError::ConsentScopeMismatch)?;
                ensure(!c.granted_by.trim().is_empty(), ProcessAutomationValidationError::ConsentGrantorMissing(self.id.clone()))?;
                ensure(
                    !(self.enabled && self.actions.iter().any(AutomationAction::has_risk) && !c.risk_acknowledged),
                    ProcessAutomationValidationError::RiskActionWithoutConsent(self.id.clone()),
                )?;
            }
            None => ensure(!self.enabled, ProcessAutomationValidationError::ConsentRequired(self.id.clone()))?,
        }
        ensure((1..=MAX_AUTOMATION_RETRY_ATTEMPTS).contains(&self.retry_max_attempts), ProcessAutomationValidationError::InvalidRetryBound(self.retry_max_attempts))
    }
}

#[rustfmt::skip]
fn validate_exact_path(path: &str) -> Result<(), ProcessAutomationValidationError> {
    use ProcessAutomationValidationError;
    let b = path.as_bytes();
    let absolute = path.starts_with('/') || path.starts_with("\\\\")
        || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'));
    let ok = !path.trim().is_empty() && !path.contains('\0') && !path.contains('*') && !path.contains('?')
        && path.chars().count() <= MAX_AUTOMATION_PATH_CHARS && absolute;
    ok.then_some(()).ok_or(ProcessAutomationValidationError::InvalidExecutablePath)
}

#[rustfmt::skip]
fn validate_affinity_mask(cores: &[u32]) -> Result<(), ProcessAutomationValidationError> {
    let ok = !cores.is_empty() && cores.windows(2).all(|p| p[0] < p[1])
        && cores.iter().all(|c| *c <= MAX_AUTOMATION_AFFINITY_CORE);
    ok.then_some(()).ok_or(ProcessAutomationValidationError::InvalidAffinityMask)
}

#[rustfmt::skip]
fn validate_io_priority(io: ProcessIoPriority) -> Result<(), ProcessAutomationValidationError> {
    let ok = match io.class { ProcessIoPriorityClass::BestEffort => io.level <= 7, _ => io.level == 0 };
    ok.then_some(()).ok_or(ProcessAutomationValidationError::InvalidIoPriority)
}

#[rustfmt::skip]
fn validate_budget_ref(reference: &str) -> Result<(), ProcessAutomationValidationError> {
    let ok = !reference.trim().is_empty() && reference.trim() == reference
        && reference.chars().count() <= MAX_AUTOMATION_BUDGET_REF_CHARS;
    ok.then_some(()).ok_or(ProcessAutomationValidationError::InvalidBudgetReference)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessAutomationValidationError {
    EmptyRuleId,
    InvalidRuleId(String),
    DuplicateRuleId(String),
    TooManyRules(usize),
    InvalidMatchPredicate,
    InvalidExecutablePath,
    NoActions,
    ConflictingActions,
    InvalidPriorityDelta(i8),
    InvalidAffinityMask,
    InvalidIoPriority,
    InvalidBudgetReference,
    ConsentRequired(String),
    ConsentScopeMismatch,
    ConsentGrantorMissing(String),
    RiskActionWithoutConsent(String),
    InvalidRetryBound(u8),
}

#[rustfmt::skip]
pub fn validate_process_automation_rules(rules: &[ProcessAutomationRule]) -> Result<(), ProcessAutomationValidationError> {
    use ProcessAutomationValidationError;
    if rules.len() > MAX_AUTOMATION_RULES { return Err(ProcessAutomationValidationError::TooManyRules(rules.len())); }
    let mut ids = Vec::new();
    for rule in rules {
        rule.validate()?;
        if ids.contains(&rule.id.as_str()) { return Err(ProcessAutomationValidationError::DuplicateRuleId(rule.id.clone())); }
        ids.push(rule.id.as_str());
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AutomationProcessSnapshot {
    pub pid: u32,
    pub is_group_or_root_row: bool,
    pub identity: Option<ProcessLiveKey>,
    /// Typed unavailable state when `identity` is absent (`None` = missing).
    pub identity_state: Option<DiagnosticEvidenceState>,
    pub executable_path: Option<String>,
    pub application_launcher_id: Option<String>,
    pub user: Option<String>,
    pub session_id: Option<String>,
    pub current_nice: Option<i32>,
    pub current_affinity: Option<Vec<u32>>,
    pub allowed_cores: Option<Vec<u32>>,
    pub current_power_preference: Option<PowerPreference>,
    pub current_io_priority: Option<u16>,
    pub current_budget_reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessAutomationSnapshot {
    pub platform: DiagnosticPlatform,
    pub observed_at_ms: u64,
    pub processes: Vec<AutomationProcessSnapshot>,
    pub manual_override_targets: Vec<ProcessLiveKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationSettingValue {
    Priority { nice: i32 },
    Affinity { cores: Vec<u32> },
    PowerPreference { preference: PowerPreference },
    IoPriority { packed: u16 },
    BudgetReference { reference_id: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedAutomationAction {
    pub action_kind: AutomationActionKind,
    pub before: AutomationSettingValue,
    pub after: AutomationSettingValue,
    pub elevation_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationSkipReason {
    GroupOrRootRowNotActionable,
    IdentityUnavailable(DiagnosticEvidenceState),
    ManualOverride(String),
    MissingPredicateEvidence,
    PlatformUnsupported(AutomationActionKind, DiagnosticPlatform),
    PrivilegeRequired(AutomationActionKind, DiagnosticPlatform),
    MissingBaseline(AutomationActionKind),
    AllowedCoreSetUnavailable,
    AffinityOutsideAllowedCores(Vec<u32>),
}

pub type SkippedAutomationAction = (AutomationActionKind, AutomationSkipReason);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationConflictResolution {
    HigherPrecedence { winner: i32, loser: i32 },
    RuleIdTieBreak,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationRuleConflict {
    pub winner_rule_id: String,
    pub loser_rule_id: String,
    pub resolution: AutomationConflictResolution,
}

#[rustfmt::skip]
impl AutomationRuleConflict {
    #[must_use]
    pub fn explanation(&self) -> String {
        match &self.resolution {
            AutomationConflictResolution::HigherPrecedence { winner, loser } =>
                format!("rule {} wins over {} by precedence ({} > {})", self.winner_rule_id, self.loser_rule_id, winner, loser),
            AutomationConflictResolution::RuleIdTieBreak =>
                format!("rule {} wins over {} by rule-id tie-break", self.winner_rule_id, self.loser_rule_id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessAutomationUndoStep {
    pub action_kind: AutomationActionKind,
    pub expected_current: AutomationSettingValue,
    pub restore_to: AutomationSettingValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessAutomationPlanEntry {
    pub pid: u32,
    pub identity: Option<ProcessLiveKey>,
    pub winning_rule_id: Option<String>,
    pub planned_actions: Vec<PlannedAutomationAction>,
    pub skipped_actions: Vec<SkippedAutomationAction>,
    pub conflicts: Vec<AutomationRuleConflict>,
    pub process_skip: Option<AutomationSkipReason>,
    pub undo: Option<Vec<ProcessAutomationUndoStep>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutomationUndoFailure {
    TargetNotFound,
    IdentityChanged,
    StateChanged(AutomationActionKind),
    ApplyFailed(FailureKind),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessAutomationUndoOutcome {
    Restored,
    Failed(AutomationUndoFailure),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessAutomationAuditOutcome {
    DryRunPlanned,
    DryRunSkipped,
    ConflictResolved,
    UndoRestored,
    UndoFailed(AutomationUndoFailure),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessAutomationAuditEntry {
    pub at_ms: u64,
    pub rule_id: String,
    pub target: Option<ProcessLiveKey>,
    pub pid: u32,
    pub action_kind: Option<AutomationActionKind>,
    pub outcome: ProcessAutomationAuditOutcome,
    pub undo_available: bool,
    pub related_rule_id: Option<String>,
}

#[rustfmt::skip]
impl ProcessAutomationPlanEntry {
    fn audit(&self, at_ms: u64, rule_id: &str, action_kind: Option<AutomationActionKind>, outcome: ProcessAutomationAuditOutcome, undo_available: bool, related_rule_id: Option<String>) -> ProcessAutomationAuditEntry {
        ProcessAutomationAuditEntry { at_ms, rule_id: rule_id.to_owned(), target: self.identity, pid: self.pid, action_kind, outcome, undo_available, related_rule_id }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessAutomationPlan {
    pub platform: DiagnosticPlatform,
    pub dry_run: bool,
    pub entries: Vec<ProcessAutomationPlanEntry>,
    pub audit: Vec<ProcessAutomationAuditEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessAutomationUndoResult {
    pub outcomes: Vec<ProcessAutomationUndoOutcome>,
    pub audit: Vec<ProcessAutomationAuditEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessAutomationRetryDecision {
    RetryAllowed { next_attempt: u8, max_attempts: u8 },
    RetryExhausted { attempts: u8 },
    NonRetryable(FailureKind),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessAutomationRetryGuard {
    pub attempts: u8,
    pub max_attempts: u8,
    pub last_failure: Option<FailureKind>,
    pub halted: bool,
}

#[rustfmt::skip]
impl ProcessAutomationRetryGuard {
    #[must_use]
    pub fn new(max_attempts: u8) -> Option<Self> {
        (1..=MAX_AUTOMATION_RETRY_ATTEMPTS).contains(&max_attempts)
            .then_some(Self { attempts: 0, max_attempts, last_failure: None, halted: false })
    }

    #[must_use]
    pub const fn can_attempt(&self) -> bool { !self.halted && self.attempts < self.max_attempts }

    pub fn record_failure(&mut self, failure: FailureKind) -> ProcessAutomationRetryDecision {
        use ProcessAutomationRetryDecision;
        if !self.can_attempt() { return ProcessAutomationRetryDecision::RetryExhausted { attempts: self.attempts }; }
        self.attempts = self.attempts.saturating_add(1).min(self.max_attempts);
        self.last_failure = Some(failure);
        if !matches!(failure, FailureKind::TimedOut | FailureKind::TemporarilyUnavailable | FailureKind::ProviderFault) {
            self.halted = true;
            return ProcessAutomationRetryDecision::NonRetryable(failure);
        }
        if self.attempts >= self.max_attempts {
            self.halted = true;
            ProcessAutomationRetryDecision::RetryExhausted { attempts: self.attempts }
        } else {
            ProcessAutomationRetryDecision::RetryAllowed { next_attempt: self.attempts + 1, max_attempts: self.max_attempts }
        }
    }
}

/// `Some(true)` = matched, `Some(false)` = unavailable evidence, `None` = non-match.
#[rustfmt::skip]
fn evaluate_match(predicate: &ProcessAutomationMatch, process: &AutomationProcessSnapshot, platform: DiagnosticPlatform) -> Option<bool> {
    if let Some(expected) = &predicate.executable_path {
        let Some(actual) = process.executable_path.as_deref() else { return Some(false) };
        let insensitive = predicate.case_insensitive.unwrap_or(platform == DiagnosticPlatform::Windows);
        let equal = if insensitive { expected.to_lowercase() == actual.to_lowercase() } else { expected == actual };
        if !equal { return None; }
    }
    let pairs = [
        (&predicate.application_launcher_id, process.application_launcher_id.as_deref()),
        (&predicate.user, process.user.as_deref()),
        (&predicate.session_id, process.session_id.as_deref()),
    ];
    if pairs.iter().any(|(expected, actual)| expected.is_some() && actual.is_none()) { return Some(false); }
    pairs.into_iter()
        .all(|(expected, actual)| expected.as_deref().is_none_or(|expected| actual == Some(expected)))
        .then_some(true)
}

#[rustfmt::skip]
fn rule_order(left: &ProcessAutomationRule, right: &ProcessAutomationRule) -> Ordering {
    right.precedence.cmp(&left.precedence).then_with(|| left.id.cmp(&right.id))
}

#[rustfmt::skip]
fn platform_skip(action_kind: AutomationActionKind, platform: DiagnosticPlatform) -> Option<AutomationSkipReason> {
    (process_automation_action_support(platform, action_kind) == AutomationCapabilitySupport::Unsupported)
        .then_some(AutomationSkipReason::PlatformUnsupported(action_kind, platform))
}

#[rustfmt::skip]
fn plan_action(action: &AutomationAction, process: &AutomationProcessSnapshot, platform: DiagnosticPlatform, allow_elevation: bool) -> Result<PlannedAutomationAction, AutomationSkipReason> {
    use AutomationSettingValue;
    let kind = action.kind();
    if let Some(reason) = platform_skip(kind, platform) { return Err(reason); }
    let missing = || AutomationSkipReason::MissingBaseline(kind);
    let (before, after, elevation) = match action {
        AutomationAction::PriorityTier(tier) => {
            let before = process.current_nice.ok_or_else(missing)?;
            let after = tier.canonical_nice();
            (AutomationSettingValue::Priority { nice: before }, AutomationSettingValue::Priority { nice: after }, after < before)
        }
        AutomationAction::PriorityDelta(delta) => {
            let before = process.current_nice.ok_or_else(missing)?;
            let after = before.saturating_add(i32::from(*delta)).clamp(-20, 19);
            (AutomationSettingValue::Priority { nice: before }, AutomationSettingValue::Priority { nice: after }, after < before)
        }
        AutomationAction::Affinity(mask) => {
            let before = process.current_affinity.clone().ok_or_else(missing)?;
            let allowed = process.allowed_cores.as_ref().filter(|a| !a.is_empty())
                .ok_or(AutomationSkipReason::AllowedCoreSetUnavailable)?;
            let bad: Vec<u32> = mask.iter().copied().filter(|c| !allowed.contains(c)).collect();
            if !bad.is_empty() { return Err(AutomationSkipReason::AffinityOutsideAllowedCores(bad)); }
            (AutomationSettingValue::Affinity { cores: before }, AutomationSettingValue::Affinity { cores: mask.clone() }, false)
        }
        AutomationAction::Power(preference) => {
            let before = process.current_power_preference.ok_or_else(missing)?;
            (AutomationSettingValue::PowerPreference { preference: before }, AutomationSettingValue::PowerPreference { preference: *preference }, false)
        }
        AutomationAction::IoPriority(io) => {
            let before = process.current_io_priority.ok_or_else(missing)?;
            let elevation = io.class == ProcessIoPriorityClass::RealTime;
            (AutomationSettingValue::IoPriority { packed: before }, AutomationSettingValue::IoPriority { packed: io.packed() }, elevation)
        }
        AutomationAction::BudgetReference(reference) => (
            AutomationSettingValue::BudgetReference { reference_id: process.current_budget_reference.clone() },
            AutomationSettingValue::BudgetReference { reference_id: Some(reference.clone()) },
            false,
        ),
    };
    if elevation && !allow_elevation { return Err(AutomationSkipReason::PrivilegeRequired(kind, platform)); }
    Ok(PlannedAutomationAction { action_kind: kind, before, after, elevation_required: elevation })
}

#[rustfmt::skip]
fn plan_rule_actions(rule: &ProcessAutomationRule, process: &AutomationProcessSnapshot, platform: DiagnosticPlatform) -> (Vec<PlannedAutomationAction>, Vec<SkippedAutomationAction>) {
    let allow = rule.consent.as_ref().is_some_and(|c| c.allow_os_elevation);
    let mut planned = Vec::new();
    let mut skipped = Vec::new();
    for action in &rule.actions {
        match plan_action(action, process, platform, allow) {
            Ok(planned_action) => planned.push(planned_action),
            Err(reason) => skipped.push((action.kind(), reason)),
        }
    }
    (planned, skipped)
}

#[rustfmt::skip]
fn build_audit(entries: &[ProcessAutomationPlanEntry], at_ms: u64) -> Vec<ProcessAutomationAuditEntry> {
    use ProcessAutomationAuditOutcome;
    let mut audit = Vec::new();
    for entry in entries {
        let rule_id = entry.winning_rule_id.clone().unwrap_or_default();
        for c in &entry.conflicts {
            audit.push(entry.audit(at_ms, &c.winner_rule_id, None, ProcessAutomationAuditOutcome::ConflictResolved, false, Some(c.loser_rule_id.clone())));
        }
        if entry.process_skip.is_some() {
            audit.push(entry.audit(at_ms, &rule_id, None, ProcessAutomationAuditOutcome::DryRunSkipped, false, None));
            continue;
        }
        for a in &entry.planned_actions {
            audit.push(entry.audit(at_ms, &rule_id, Some(a.action_kind), ProcessAutomationAuditOutcome::DryRunPlanned, true, None));
        }
        for (kind, _) in &entry.skipped_actions {
            audit.push(entry.audit(at_ms, &rule_id, Some(*kind), ProcessAutomationAuditOutcome::DryRunSkipped, false, None));
        }
    }
    audit
}

/// Pure dry-run planning; validates rules, matches exact predicates, resolves
/// conflicts deterministically, and never performs an OS write.
#[rustfmt::skip]
pub fn dry_run_process_automation(rules: &[ProcessAutomationRule], snapshot: &ProcessAutomationSnapshot) -> Result<ProcessAutomationPlan, ProcessAutomationValidationError> {
    validate_process_automation_rules(rules)?;
    let mut entries = Vec::new();
    for process in &snapshot.processes {
        let active: Vec<_> = rules.iter().filter(|r| r.enabled && r.consent.is_some()).collect();
        let mut matched = Vec::new();
        let mut unavailable = None;
        for rule in active {
            match evaluate_match(&rule.match_predicate, process, snapshot.platform) {
                Some(true) => matched.push(rule),
                None => {}
                Some(false) if unavailable.is_none_or(|current| rule_order(rule, current).is_lt()) => unavailable = Some(rule),
                Some(false) => {}
            }
        }
        let mut entry = ProcessAutomationPlanEntry {
            pid: process.pid, identity: process.identity, winning_rule_id: None,
            planned_actions: Vec::new(), skipped_actions: Vec::new(), conflicts: Vec::new(),
            process_skip: None, undo: None,
        };
        if matched.is_empty() {
            if let Some(rule) = unavailable {
                entry.winning_rule_id = Some(rule.id.clone());
                entry.process_skip = Some(if process.is_group_or_root_row {
                    AutomationSkipReason::GroupOrRootRowNotActionable
                } else {
                    AutomationSkipReason::MissingPredicateEvidence
                });
                entries.push(entry);
            }
            continue;
        }
        matched.sort_by(|a, b| rule_order(a, b));
        let winner = matched[0];
        entry.winning_rule_id = Some(winner.id.clone());
        entry.conflicts = matched[1..].iter().map(|loser| AutomationRuleConflict {
            winner_rule_id: winner.id.clone(),
            loser_rule_id: loser.id.clone(),
            resolution: if winner.precedence > loser.precedence {
                AutomationConflictResolution::HigherPrecedence { winner: winner.precedence, loser: loser.precedence }
            } else {
                AutomationConflictResolution::RuleIdTieBreak
            },
        }).collect();
        entry.process_skip = if process.is_group_or_root_row {
            Some(AutomationSkipReason::GroupOrRootRowNotActionable)
        } else if process.identity.is_none() {
            let state = process.identity_state.unwrap_or(DiagnosticEvidenceState::MissingObservation);
            Some(AutomationSkipReason::IdentityUnavailable(state))
        } else if snapshot.manual_override_targets.iter().any(|t| Some(*t) == process.identity) {
            Some(AutomationSkipReason::ManualOverride(winner.id.clone()))
        } else {
            None
        };
        if entry.process_skip.is_some() { entries.push(entry); continue; }
        let (planned, skipped) = plan_rule_actions(winner, process, snapshot.platform);
        entry.undo = (!planned.is_empty()).then(|| planned.iter().map(|a| ProcessAutomationUndoStep {
            action_kind: a.action_kind,
            expected_current: a.after.clone(),
            restore_to: a.before.clone(),
        }).collect());
        entry.planned_actions = planned;
        entry.skipped_actions = skipped;
        entries.push(entry);
    }
    let audit = build_audit(&entries, snapshot.observed_at_ms);
    Ok(ProcessAutomationPlan { platform: snapshot.platform, dry_run: true, entries, audit })
}

#[rustfmt::skip]
fn current_setting(process: &AutomationProcessSnapshot, kind: AutomationActionKind) -> Option<AutomationSettingValue> {
    use AutomationActionKind;
    use AutomationSettingValue;
    match kind {
        AutomationActionKind::Priority => process.current_nice.map(|nice| AutomationSettingValue::Priority { nice }),
        AutomationActionKind::Affinity => process.current_affinity.clone().map(|cores| AutomationSettingValue::Affinity { cores }),
        AutomationActionKind::PowerPreference => process.current_power_preference.map(|preference| AutomationSettingValue::PowerPreference { preference }),
        AutomationActionKind::IoPriority => process.current_io_priority.map(|packed| AutomationSettingValue::IoPriority { packed }),
        AutomationActionKind::ResourceBudget => Some(AutomationSettingValue::BudgetReference { reference_id: process.current_budget_reference.clone() }),
    }
}

/// Revalidate exact target identity and expected current values, then invoke
/// the adapter closure per step; failures do not stop later steps so partial
/// restoration is reported honestly.
#[rustfmt::skip]
pub fn execute_process_automation_undo(rule_id: &str, target: ProcessLiveKey, steps: &[ProcessAutomationUndoStep], current: &[AutomationProcessSnapshot], at_ms: u64, mut apply: impl FnMut(&ProcessAutomationUndoStep) -> Result<(), FailureKind>) -> ProcessAutomationUndoResult {
    use AutomationUndoFailure;
    use ProcessAutomationAuditOutcome;
    use ProcessAutomationUndoOutcome;
    let exact = current.iter().find(|p| p.identity == Some(target));
    let identity_failure = if exact.is_some() {
        None
    } else if current.iter().any(|p| p.pid == target.pid()) {
        Some(AutomationUndoFailure::IdentityChanged)
    } else {
        Some(AutomationUndoFailure::TargetNotFound)
    };
    let outcomes: Vec<_> = steps.iter().map(|step| {
        if let Some(failure) = &identity_failure {
            ProcessAutomationUndoOutcome::Failed(failure.clone())
        } else if let Some(process) = exact {
            match current_setting(process, step.action_kind) {
                Some(observed) if observed == step.expected_current => match apply(step) {
                    Ok(()) => ProcessAutomationUndoOutcome::Restored,
                    Err(failure) => ProcessAutomationUndoOutcome::Failed(AutomationUndoFailure::ApplyFailed(failure)),
                },
                _ => ProcessAutomationUndoOutcome::Failed(AutomationUndoFailure::StateChanged(step.action_kind)),
            }
        } else {
            ProcessAutomationUndoOutcome::Failed(AutomationUndoFailure::TargetNotFound)
        }
    }).collect();
    let audit = steps.iter().zip(outcomes.iter()).map(|(step, outcome)| {
        let outcome = match outcome {
            ProcessAutomationUndoOutcome::Restored => ProcessAutomationAuditOutcome::UndoRestored,
            ProcessAutomationUndoOutcome::Failed(failure) => ProcessAutomationAuditOutcome::UndoFailed(failure.clone()),
        };
        ProcessAutomationAuditEntry {
            at_ms, rule_id: rule_id.to_owned(), target: Some(target), pid: target.pid(),
            action_kind: Some(step.action_kind), outcome, undo_available: false, related_rule_id: None,
        }
    }).collect();
    ProcessAutomationUndoResult { outcomes, audit }
}

#[cfg(test)]
#[path = "../../tests/headless/core_core_process_automation_tests.rs"]
mod tests;
