//! 0.9 operations settings, consent gate and multi-host identity UI contract
//! (UIFRAME-159).
//!
//! NSH and TUI share this one toolkit-neutral contract for the 0.9 operations
//! surfaces: exporter, scheduled snapshots/reports, alert routing, history
//! retention, remote hosts/multi-host inventory, local read-only MCP, local
//! read-only web dashboard, resident monitoring, process automation and
//! resource budgets. Every switch is default off and carries a risk level, a
//! consent requirement, a local/remote scope, capability availability, typed
//! status/failure state, an audit-receipt presence marker and stable i18n key
//! tokens. The consent gate is a pure state machine bound to a consent token
//! and risk version: granting is explicit, enabling requires matching consent
//! and (for high/critical risk) an explicit risk acknowledgement, decline or
//! revoke keeps the switch disabled, and stale or mismatched consent tokens or
//! a changed risk version fail closed.
//!
//! The multi-host identity contract keeps the local host row structurally
//! separate from remote host rows: the local row carries an explicit Local
//! badge token, remote rows carry a typed identity token, a typed connection
//! state and a last-snapshot age token, and credentials are never part of the
//! display vocabulary. No clock, OS or network I/O is performed here; every
//! timestamp is caller-supplied.
//!
//! # Module map
//!
//! * `vocabulary` — setting ids, categories, risk levels, consent requirement
//!   kinds, scopes, availability/status state, default-off registry and
//!   stable i18n key tokens.
//! * `scenes` — stable scene/route tokens for the ops settings page, consent
//!   gate, per-setting panels and multi-host inventory, referencing existing
//!   `FeatureId`s where suitable.
//! * `consent` — typed consent state, risk-bound grants, pure transitions,
//!   fail-closed validation and a bounded audit event log.
//! * `projection` — bounded, deterministically ordered status/failure rows for
//!   NSH/TUI with redaction markers and no secret values.
//! * `multi_host` — local vs remote host identity display rows, connection
//!   states, snapshot age tokens and bounded inventory validation.

mod consent;
mod multi_host;
mod projection;
mod scenes;
mod vocabulary;

pub use consent::{
    ConsentGateError, ConsentGrant, ConsentState, MAX_OPS_AUDIT_EVENTS, OpsAuditEvent,
    OpsAuditEventKind, OpsAuditLog, OpsConsentGate,
};
pub use multi_host::{
    HostConnectionState, HostIdentityError, HostIdentityToken, HostInventoryError,
    HostInventoryProjection, LOCAL_HOST_BADGE_KEY, LOCAL_HOST_IDENTITY_NAMESPACE, LocalHostRow,
    MAX_HOST_IDENTITY_CHARS, MAX_REMOTE_HOST_ROWS, REMOTE_HOST_BADGE_KEY,
    REMOTE_HOST_IDENTITY_NAMESPACE, REMOTE_HOST_READ_ONLY_BADGE_KEY, RemoteHostRow,
    SnapshotAgeToken,
};
pub use projection::{
    MAX_OPS_STATUS_ROWS, OpsProjectionError, OpsSettingProjectionInput, OpsSettingRow,
    OpsStatusProjection,
};
pub use scenes::{
    OPS_MULTI_HOST_SCENE, OPS_SCENES, OPS_SETTINGS_CONSENT_SCENE, OPS_SETTINGS_PAGE_SCENE,
    OpsSceneSpec, ops_scene_spec, ops_setting_for_scene,
};
pub use vocabulary::{
    AuditReceiptPresence, ConsentRequirement, OPS_RISK_VERSION, OPS_SETTING_COUNT, OPS_SETTINGS,
    OpsCapabilityAvailability, OpsRiskLevel, OpsScope, OpsSettingCategory, OpsSettingId,
    OpsSettingSpec, OpsStatusState, OpsToggleValue, SecretRedactionMarker, ops_setting_spec,
};

#[cfg(test)]
#[path = "../tests/headless/ui_ops_settings.rs"]
mod tests;
