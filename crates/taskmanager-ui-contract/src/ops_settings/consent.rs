//! Pure consent gate state machine for 0.9 operations settings
//! (UIFRAME-159).
//!
//! Consent is explicit and bound to a setting's consent token and risk
//! version. Enabling requires a matching granted consent and, for high or
//! critical risk, an explicit risk acknowledgement (plus a second confirmation
//! where the requirement is two-step). Declining or revoking keeps the switch
//! disabled. A stale or mismatched consent token, or a changed risk version,
//! fails closed. Every transition emits a bounded audit event; audit events
//! never store consent tokens or other sensitive values.

use taskforest_core::core::FailureKind;

use super::vocabulary::{
    AuditReceiptPresence, OpsSettingId, OpsSettingSpec, OpsStatusState, ops_setting_spec,
};

/// Maximum number of audit events retained by one consent gate.
pub const MAX_OPS_AUDIT_EVENTS: usize = 64;

/// Typed consent decision state of one operations setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConsentState {
    #[default]
    NotRequested,
    Granted {
        at_ms: u64,
    },
    Declined {
        at_ms: u64,
    },
    Revoked {
        at_ms: u64,
    },
}

impl ConsentState {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::NotRequested => "not_requested",
            Self::Granted { .. } => "granted",
            Self::Declined { .. } => "declined",
            Self::Revoked { .. } => "revoked",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::NotRequested => "ops.consent.state.not_requested",
            Self::Granted { .. } => "ops.consent.state.granted",
            Self::Declined { .. } => "ops.consent.state.declined",
            Self::Revoked { .. } => "ops.consent.state.revoked",
        }
    }

    /// Caller-supplied decision timestamp, if any.
    #[must_use]
    pub const fn decided_at_ms(self) -> Option<u64> {
        match self {
            Self::NotRequested => None,
            Self::Granted { at_ms } | Self::Declined { at_ms } | Self::Revoked { at_ms } => {
                Some(at_ms)
            }
        }
    }

    /// Whether consent is currently granted.
    #[must_use]
    pub const fn is_granted(self) -> bool {
        matches!(self, Self::Granted { .. })
    }

    /// Whether consent was declined.
    #[must_use]
    pub const fn is_declined(self) -> bool {
        matches!(self, Self::Declined { .. })
    }

    /// Whether consent was revoked.
    #[must_use]
    pub const fn is_revoked(self) -> bool {
        matches!(self, Self::Revoked { .. })
    }
}

/// Explicit consent grant input bound to a setting's token and risk version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsentGrant {
    pub setting: OpsSettingId,
    pub consent_token: &'static str,
    pub risk_version: u32,
    pub risk_acknowledged: bool,
    pub second_confirmed: bool,
}

impl ConsentGrant {
    /// Grant input bound to the setting's current registry token and version.
    #[must_use]
    pub const fn for_setting(setting: OpsSettingId) -> Self {
        let spec = ops_setting_spec(setting);
        Self {
            setting,
            consent_token: spec.consent_token,
            risk_version: spec.risk_version,
            risk_acknowledged: false,
            second_confirmed: false,
        }
    }

    /// Replace the consent token (used to model a stale binding).
    #[must_use]
    pub const fn with_consent_token(mut self, consent_token: &'static str) -> Self {
        self.consent_token = consent_token;
        self
    }

    /// Replace the risk version (used to model a changed risk contract).
    #[must_use]
    pub const fn with_risk_version(mut self, risk_version: u32) -> Self {
        self.risk_version = risk_version;
        self
    }

    /// Mark the explicit risk acknowledgement as given.
    #[must_use]
    pub const fn with_risk_acknowledgement(mut self) -> Self {
        self.risk_acknowledged = true;
        self
    }

    /// Mark the second confirmation step as completed.
    #[must_use]
    pub const fn with_second_confirmation(mut self) -> Self {
        self.second_confirmed = true;
        self
    }
}

/// Typed fail-closed rejection of a consent or enable transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConsentGateError {
    SettingMismatch {
        expected: OpsSettingId,
        actual: OpsSettingId,
    },
    ConsentRequired,
    ConsentDeclined,
    ConsentRevoked,
    ConsentTokenMismatch,
    RiskVersionMismatch,
    RiskAcknowledgementRequired,
    SecondConfirmationRequired,
    AlreadyEnabled,
}

impl ConsentGateError {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::SettingMismatch { .. } => "setting_mismatch",
            Self::ConsentRequired => "consent_required",
            Self::ConsentDeclined => "consent_declined",
            Self::ConsentRevoked => "consent_revoked",
            Self::ConsentTokenMismatch => "consent_token_mismatch",
            Self::RiskVersionMismatch => "risk_version_mismatch",
            Self::RiskAcknowledgementRequired => "risk_acknowledgement_required",
            Self::SecondConfirmationRequired => "second_confirmation_required",
            Self::AlreadyEnabled => "already_enabled",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::SettingMismatch { .. } => "ops.consent.error.setting_mismatch",
            Self::ConsentRequired => "ops.consent.error.consent_required",
            Self::ConsentDeclined => "ops.consent.error.consent_declined",
            Self::ConsentRevoked => "ops.consent.error.consent_revoked",
            Self::ConsentTokenMismatch => "ops.consent.error.consent_token_mismatch",
            Self::RiskVersionMismatch => "ops.consent.error.risk_version_mismatch",
            Self::RiskAcknowledgementRequired => "ops.consent.error.risk_acknowledgement_required",
            Self::SecondConfirmationRequired => "ops.consent.error.second_confirmation_required",
            Self::AlreadyEnabled => "ops.consent.error.already_enabled",
        }
    }

    /// Typed core failure kind recorded for a failed gate transition.
    #[must_use]
    pub const fn failure_kind(self) -> FailureKind {
        FailureKind::Rejected
    }
}

/// Bounded audit-event vocabulary for operations settings transitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpsAuditEventKind {
    Requested,
    Granted,
    Declined,
    Revoked,
    Enabled,
    Disabled,
    Failed { reason: FailureKind },
}

impl OpsAuditEventKind {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Granted => "granted",
            Self::Declined => "declined",
            Self::Revoked => "revoked",
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
            Self::Failed { .. } => "failed",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Requested => "ops.audit.requested",
            Self::Granted => "ops.audit.granted",
            Self::Declined => "ops.audit.declined",
            Self::Revoked => "ops.audit.revoked",
            Self::Enabled => "ops.audit.enabled",
            Self::Disabled => "ops.audit.disabled",
            Self::Failed { .. } => "ops.audit.failed",
        }
    }

    /// Typed failure reason when the event is `Failed`.
    #[must_use]
    pub const fn failure_reason(self) -> Option<FailureKind> {
        match self {
            Self::Failed { reason } => Some(reason),
            _ => None,
        }
    }
}

/// One audit event emitted by a consent-gate transition.
///
/// Events carry only the setting, event kind and caller-supplied timestamp;
/// consent tokens and other sensitive values are never stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpsAuditEvent {
    pub setting: OpsSettingId,
    pub kind: OpsAuditEventKind,
    pub at_ms: u64,
}

/// Bounded audit log retained by one consent gate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpsAuditLog {
    events: Vec<OpsAuditEvent>,
}

impl OpsAuditLog {
    /// Create an empty audit log.
    #[must_use]
    pub fn new() -> Self {
        Self { events: Vec::new() }
    }

    /// Append one event, dropping the oldest when the bound is reached.
    pub fn record(&mut self, event: OpsAuditEvent) {
        if self.events.len() >= MAX_OPS_AUDIT_EVENTS {
            self.events.remove(0);
        }
        self.events.push(event);
    }

    /// Recorded events in chronological append order.
    #[must_use]
    pub fn events(&self) -> &[OpsAuditEvent] {
        &self.events
    }

    /// Number of retained events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether no event has been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Most recently recorded event.
    #[must_use]
    pub fn last(&self) -> Option<OpsAuditEvent> {
        self.events.last().copied()
    }

    /// Whether this log contains any receipt for `setting`.
    #[must_use]
    pub fn has_receipt(&self, setting: OpsSettingId) -> bool {
        self.events.iter().any(|event| event.setting == setting)
    }
}

/// Pure consent gate for one operations setting.
///
/// A fresh gate is disabled with consent `NotRequested`. All transitions are
/// pure over caller-supplied timestamps and never perform I/O or read a clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpsConsentGate {
    spec: OpsSettingSpec,
    consent: ConsentState,
    bound_token: Option<&'static str>,
    bound_risk_version: Option<u32>,
    risk_acknowledged: bool,
    second_confirmed: bool,
    enabled: bool,
    pending_request: bool,
    audit: OpsAuditLog,
}

impl OpsConsentGate {
    /// Create a default-off gate bound to the registered setting contract.
    #[must_use]
    pub fn new(setting: OpsSettingId) -> Self {
        Self::with_spec(ops_setting_spec(setting))
    }

    /// Create a default-off gate bound to an explicit contract row.
    #[must_use]
    pub fn with_spec(spec: OpsSettingSpec) -> Self {
        Self {
            spec,
            consent: ConsentState::NotRequested,
            bound_token: None,
            bound_risk_version: None,
            risk_acknowledged: false,
            second_confirmed: false,
            enabled: false,
            pending_request: false,
            audit: OpsAuditLog::new(),
        }
    }

    /// Contract row this gate is bound to.
    #[must_use]
    pub const fn spec(&self) -> OpsSettingSpec {
        self.spec
    }

    /// Setting this gate controls.
    #[must_use]
    pub const fn setting(&self) -> OpsSettingId {
        self.spec.id
    }

    /// Current typed consent state.
    #[must_use]
    pub const fn consent(&self) -> ConsentState {
        self.consent
    }

    /// Whether the setting is currently enabled.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Projected gate status (before runtime failure overlays).
    #[must_use]
    pub const fn status(&self) -> OpsStatusState {
        if self.enabled {
            OpsStatusState::Enabled
        } else if self.pending_request && matches!(self.consent, ConsentState::NotRequested) {
            OpsStatusState::PendingConsent
        } else {
            OpsStatusState::Disabled
        }
    }

    /// Bounded audit log of this gate.
    #[must_use]
    pub fn audit(&self) -> &OpsAuditLog {
        &self.audit
    }

    /// Whether an audit receipt exists for this setting.
    #[must_use]
    pub fn audit_receipt_presence(&self) -> AuditReceiptPresence {
        if self.audit.has_receipt(self.spec.id) {
            AuditReceiptPresence::Present
        } else {
            AuditReceiptPresence::Absent
        }
    }

    /// Record a consent request. The switch remains disabled.
    pub fn request_consent(&mut self, at_ms: u64) -> OpsAuditEvent {
        self.pending_request = true;
        self.emit(OpsAuditEventKind::Requested, at_ms)
    }

    /// Grant consent after validating the setting, token and risk version.
    ///
    /// Granting does not enable the switch; enabling is a separate transition.
    pub fn grant_consent(
        &mut self,
        grant: ConsentGrant,
        at_ms: u64,
    ) -> Result<OpsAuditEvent, ConsentGateError> {
        if grant.setting != self.spec.id {
            let error = ConsentGateError::SettingMismatch {
                expected: self.spec.id,
                actual: grant.setting,
            };
            return Err(self.fail(error, at_ms));
        }
        if grant.consent_token != self.spec.consent_token {
            return Err(self.fail(ConsentGateError::ConsentTokenMismatch, at_ms));
        }
        if grant.risk_version != self.spec.risk_version {
            return Err(self.fail(ConsentGateError::RiskVersionMismatch, at_ms));
        }
        self.consent = ConsentState::Granted { at_ms };
        self.bound_token = Some(grant.consent_token);
        self.bound_risk_version = Some(grant.risk_version);
        self.risk_acknowledged = grant.risk_acknowledged;
        self.second_confirmed = grant.second_confirmed;
        self.pending_request = false;
        if self.enabled && self.validate_requirements(&self.spec).is_err() {
            self.enabled = false;
        }
        Ok(self.emit(OpsAuditEventKind::Granted, at_ms))
    }

    /// Decline consent; any enabled switch is stopped immediately.
    pub fn decline_consent(&mut self, at_ms: u64) -> OpsAuditEvent {
        self.consent = ConsentState::Declined { at_ms };
        self.clear_binding();
        self.pending_request = false;
        self.enabled = false;
        self.emit(OpsAuditEventKind::Declined, at_ms)
    }

    /// Revoke consent; any enabled switch is stopped immediately.
    pub fn revoke_consent(&mut self, at_ms: u64) -> OpsAuditEvent {
        self.consent = ConsentState::Revoked { at_ms };
        self.clear_binding();
        self.pending_request = false;
        self.enabled = false;
        self.emit(OpsAuditEventKind::Revoked, at_ms)
    }

    /// Enable the setting after validating the gate against its bound contract.
    pub fn enable(&mut self, at_ms: u64) -> Result<OpsAuditEvent, ConsentGateError> {
        self.enable_against(self.spec, at_ms)
    }

    /// Enable after validating against a possibly evolved contract row.
    ///
    /// A changed consent token or risk version fails closed.
    pub fn enable_against(
        &mut self,
        current: OpsSettingSpec,
        at_ms: u64,
    ) -> Result<OpsAuditEvent, ConsentGateError> {
        if current.id != self.spec.id {
            let error = ConsentGateError::SettingMismatch {
                expected: self.spec.id,
                actual: current.id,
            };
            return Err(self.fail(error, at_ms));
        }
        if self.enabled {
            return Err(self.fail(ConsentGateError::AlreadyEnabled, at_ms));
        }
        if let Err(error) = self.validate_requirements(&current) {
            return Err(self.fail(error, at_ms));
        }
        self.spec = current;
        self.enabled = true;
        Ok(self.emit(OpsAuditEventKind::Enabled, at_ms))
    }

    /// Disable the setting; consent remains recorded for a later explicit enable.
    pub fn disable(&mut self, at_ms: u64) -> OpsAuditEvent {
        self.enabled = false;
        self.emit(OpsAuditEventKind::Disabled, at_ms)
    }

    /// Record a typed runtime failure in the audit log.
    pub fn record_failure(&mut self, reason: FailureKind, at_ms: u64) -> OpsAuditEvent {
        self.emit(OpsAuditEventKind::Failed { reason }, at_ms)
    }

    fn validate_requirements(&self, current: &OpsSettingSpec) -> Result<(), ConsentGateError> {
        if current.consent_requirement.requires_consent() {
            match self.consent {
                ConsentState::Granted { .. } => {}
                ConsentState::NotRequested => return Err(ConsentGateError::ConsentRequired),
                ConsentState::Declined { .. } => return Err(ConsentGateError::ConsentDeclined),
                ConsentState::Revoked { .. } => return Err(ConsentGateError::ConsentRevoked),
            }
            if self.bound_token != Some(current.consent_token) {
                return Err(ConsentGateError::ConsentTokenMismatch);
            }
            if self.bound_risk_version != Some(current.risk_version) {
                return Err(ConsentGateError::RiskVersionMismatch);
            }
        }
        if (current.risk.requires_explicit_acknowledgement()
            || current.consent_requirement.requires_risk_acknowledgement())
            && !self.risk_acknowledged
        {
            return Err(ConsentGateError::RiskAcknowledgementRequired);
        }
        if current.consent_requirement.requires_second_confirmation() && !self.second_confirmed {
            return Err(ConsentGateError::SecondConfirmationRequired);
        }
        Ok(())
    }

    fn clear_binding(&mut self) {
        self.bound_token = None;
        self.bound_risk_version = None;
        self.risk_acknowledged = false;
        self.second_confirmed = false;
    }

    fn fail(&mut self, error: ConsentGateError, at_ms: u64) -> ConsentGateError {
        self.record_failure(error.failure_kind(), at_ms);
        error
    }

    fn emit(&mut self, kind: OpsAuditEventKind, at_ms: u64) -> OpsAuditEvent {
        let event = OpsAuditEvent {
            setting: self.spec.id,
            kind,
            at_ms,
        };
        self.audit.record(event);
        event
    }
}
