//! UIFRAME-159 operations settings, consent gate and multi-host identity
//! contract tests.

use std::collections::BTreeSet;

use taskforest_core::core::FailureKind;

use super::{
    AuditReceiptPresence, ConsentGateError, ConsentGrant, ConsentRequirement, ConsentState,
    HostConnectionState, HostIdentityError, HostIdentityToken, HostInventoryError,
    HostInventoryProjection, LOCAL_HOST_BADGE_KEY, LOCAL_HOST_IDENTITY_NAMESPACE, LocalHostRow,
    MAX_HOST_IDENTITY_CHARS, MAX_OPS_AUDIT_EVENTS, MAX_OPS_STATUS_ROWS, MAX_REMOTE_HOST_ROWS,
    OPS_MULTI_HOST_SCENE, OPS_RISK_VERSION, OPS_SCENES, OPS_SETTING_COUNT, OPS_SETTINGS,
    OPS_SETTINGS_CONSENT_SCENE, OPS_SETTINGS_PAGE_SCENE, OpsAuditEventKind,
    OpsCapabilityAvailability, OpsConsentGate, OpsProjectionError, OpsRiskLevel, OpsScope,
    OpsSettingCategory, OpsSettingId, OpsSettingProjectionInput, OpsStatusProjection,
    OpsStatusState, OpsToggleValue, REMOTE_HOST_BADGE_KEY, REMOTE_HOST_IDENTITY_NAMESPACE,
    REMOTE_HOST_READ_ONLY_BADGE_KEY, RemoteHostRow, SecretRedactionMarker, SnapshotAgeToken,
    ops_scene_spec, ops_setting_for_scene, ops_setting_spec,
};
use crate::feature_coverage::FeatureId;

fn default_input(setting: OpsSettingId) -> OpsSettingProjectionInput {
    OpsSettingProjectionInput {
        setting,
        availability: OpsCapabilityAvailability::Available,
        status: OpsStatusState::Disabled,
        last_change_ms: None,
        audit_receipt: AuditReceiptPresence::Absent,
        redaction: SecretRedactionMarker::None,
    }
}

#[test]
fn every_ops_setting_is_registered_default_off_and_requires_consent() {
    assert_eq!(OPS_SETTINGS.len(), OPS_SETTING_COUNT);
    assert_eq!(OpsSettingId::ALL.len(), OPS_SETTING_COUNT);
    assert_eq!(OpsSettingCategory::ALL.len(), OPS_SETTING_COUNT);
    let mut codes = BTreeSet::new();
    let mut keys = BTreeSet::new();
    let mut scenes = BTreeSet::new();
    let mut consent_tokens = BTreeSet::new();
    for (index, id) in OpsSettingId::ALL.into_iter().enumerate() {
        let spec = OPS_SETTINGS[index];
        assert_eq!(spec.id, id);
        assert_eq!(ops_setting_spec(id), spec);
        assert_eq!(spec.category, id.category());
        assert_eq!(spec.scene_token, id.scene_token());
        assert_eq!(spec.consent_token, id.consent_token());
        assert_eq!(spec.source_task, id.source_task());
        assert_eq!(spec.risk_version, OPS_RISK_VERSION);
        assert_eq!(spec.default_value, OpsToggleValue::Disabled);
        assert!(!spec.default_value.is_enabled());
        assert!(OpsRiskLevel::ALL.contains(&spec.risk));
        assert!(ConsentRequirement::ALL.contains(&spec.consent_requirement));
        assert!(spec.consent_requirement.requires_consent());
        assert!(OpsScope::ALL.contains(&spec.scope));
        if spec.risk.requires_explicit_acknowledgement() {
            assert!(spec.consent_requirement.requires_risk_acknowledgement());
        }
        if spec.risk == OpsRiskLevel::Critical {
            assert!(spec.consent_requirement.requires_second_confirmation());
        }
        if let Some(feature) = spec.feature {
            assert!(FeatureId::ALL.contains(&feature));
        }
        assert!(codes.insert(id.stable_code()));
        assert!(keys.insert(id.i18n_key()));
        assert!(scenes.insert(spec.scene_token));
        assert!(consent_tokens.insert(spec.consent_token));
        assert!(
            id.stable_code()
                .chars()
                .all(|character| character.is_ascii_lowercase() || character == '_')
        );
        assert!(id.i18n_key().starts_with("ops.setting."));
        assert_eq!(ops_setting_for_scene(spec.scene_token), Some(spec));
    }
    assert_eq!(codes.len(), OPS_SETTING_COUNT);
    assert_eq!(keys.len(), OPS_SETTING_COUNT);
    assert_eq!(scenes.len(), OPS_SETTING_COUNT);
    assert_eq!(consent_tokens.len(), OPS_SETTING_COUNT);
    assert!(ops_setting_for_scene("ops.settings.panel.unknown").is_none());
    let remote = ops_setting_spec(OpsSettingId::RemoteHosts);
    assert_eq!(remote.scope, OpsScope::Remote);
    assert_eq!(remote.feature, None);
    for id in OpsSettingId::ALL {
        if id != OpsSettingId::RemoteHosts {
            assert_eq!(ops_setting_spec(id).scope, OpsScope::Local);
        }
    }
}

#[test]
fn vocabulary_codes_and_key_tokens_are_unique_and_copy_free() {
    fn check(label: &str, pairs: &[(&str, &str)]) {
        let mut codes = BTreeSet::new();
        let mut keys = BTreeSet::new();
        for (code, key) in pairs {
            assert!(!code.is_empty(), "{label}");
            assert!(!key.is_empty(), "{label}");
            assert!(
                !code.chars().any(|character| character.is_whitespace()),
                "{label}: {code}"
            );
            assert!(
                !key.chars().any(|character| character.is_whitespace()),
                "{label}: {key}"
            );
            assert!(codes.insert(*code), "{label}: duplicate code {code}");
            assert!(keys.insert(*key), "{label}: duplicate key {key}");
        }
    }
    check(
        "categories",
        &OpsSettingCategory::ALL.map(|value| (value.stable_code(), value.i18n_key())),
    );
    check(
        "settings",
        &OpsSettingId::ALL.map(|value| (value.stable_code(), value.i18n_key())),
    );
    check(
        "risks",
        &OpsRiskLevel::ALL.map(|value| (value.stable_code(), value.i18n_key())),
    );
    check(
        "consent requirements",
        &ConsentRequirement::ALL.map(|value| (value.stable_code(), value.i18n_key())),
    );
    check(
        "scopes",
        &OpsScope::ALL.map(|value| (value.stable_code(), value.i18n_key())),
    );
    check(
        "toggle values",
        &OpsToggleValue::ALL.map(|value| (value.stable_code(), value.i18n_key())),
    );
    check(
        "availability states",
        &OpsCapabilityAvailability::ALL.map(|value| (value.stable_code(), value.i18n_key())),
    );
    check(
        "audit receipt presence",
        &AuditReceiptPresence::ALL.map(|value| (value.stable_code(), value.i18n_key())),
    );
    check(
        "redaction markers",
        &SecretRedactionMarker::ALL.map(|value| (value.stable_code(), value.i18n_key())),
    );
    let statuses = [
        OpsStatusState::Disabled,
        OpsStatusState::Enabled,
        OpsStatusState::Starting,
        OpsStatusState::Degraded,
        OpsStatusState::Stopped,
        OpsStatusState::Failed {
            reason: FailureKind::TimedOut,
        },
        OpsStatusState::PendingConsent,
    ];
    check(
        "status states",
        &statuses.map(|value| (value.stable_code(), value.i18n_key())),
    );
    let consent_states = [
        ConsentState::NotRequested,
        ConsentState::Granted { at_ms: 1 },
        ConsentState::Declined { at_ms: 2 },
        ConsentState::Revoked { at_ms: 3 },
    ];
    check(
        "consent states",
        &consent_states.map(|value| (value.stable_code(), value.i18n_key())),
    );
    let audit_kinds = [
        OpsAuditEventKind::Requested,
        OpsAuditEventKind::Granted,
        OpsAuditEventKind::Declined,
        OpsAuditEventKind::Revoked,
        OpsAuditEventKind::Enabled,
        OpsAuditEventKind::Disabled,
        OpsAuditEventKind::Failed {
            reason: FailureKind::Rejected,
        },
    ];
    check(
        "audit event kinds",
        &audit_kinds.map(|value| (value.stable_code(), value.i18n_key())),
    );
}

#[test]
fn consent_gate_defaults_off_and_requires_consent_before_enabling() {
    for id in OpsSettingId::ALL {
        let mut gate = OpsConsentGate::new(id);
        assert_eq!(gate.setting(), id);
        assert_eq!(gate.spec(), ops_setting_spec(id));
        assert!(!gate.is_enabled());
        assert_eq!(gate.consent(), ConsentState::NotRequested);
        assert_eq!(gate.status(), OpsStatusState::Disabled);
        assert!(gate.audit().is_empty());
        assert_eq!(gate.audit_receipt_presence(), AuditReceiptPresence::Absent);
        let error = gate.enable(1_000).unwrap_err();
        assert_eq!(error, ConsentGateError::ConsentRequired);
        assert!(!gate.is_enabled());
        assert_eq!(gate.audit_receipt_presence(), AuditReceiptPresence::Present);
        assert_eq!(gate.audit().len(), 1);
        let last = gate.audit().last().unwrap();
        assert_eq!(last.setting, id);
        assert_eq!(last.at_ms, 1_000);
        assert_eq!(
            last.kind,
            OpsAuditEventKind::Failed {
                reason: FailureKind::Rejected
            }
        );
        let requested = gate.request_consent(1_100);
        assert_eq!(requested.kind, OpsAuditEventKind::Requested);
        assert_eq!(gate.status(), OpsStatusState::PendingConsent);
        assert!(!gate.is_enabled());
    }
}

#[test]
fn consent_lifecycle_enables_after_grant_and_keeps_decline_or_revoke_disabled() {
    let id = OpsSettingId::ResidentMonitoring;
    let mut gate = OpsConsentGate::new(id);
    let requested = gate.request_consent(100);
    assert_eq!(requested.kind, OpsAuditEventKind::Requested);
    let granted = gate
        .grant_consent(ConsentGrant::for_setting(id), 200)
        .unwrap();
    assert_eq!(granted.kind, OpsAuditEventKind::Granted);
    assert_eq!(gate.consent(), ConsentState::Granted { at_ms: 200 });
    assert_eq!(gate.consent().decided_at_ms(), Some(200));
    assert!(!gate.is_enabled());
    assert_eq!(gate.status(), OpsStatusState::Disabled);
    let enabled = gate.enable(300).unwrap();
    assert_eq!(enabled.kind, OpsAuditEventKind::Enabled);
    assert!(gate.is_enabled());
    assert_eq!(gate.status(), OpsStatusState::Enabled);
    let disabled = gate.disable(400);
    assert_eq!(disabled.kind, OpsAuditEventKind::Disabled);
    assert!(!gate.is_enabled());
    let kinds: Vec<OpsAuditEventKind> = gate
        .audit()
        .events()
        .iter()
        .map(|event| event.kind)
        .collect();
    assert_eq!(
        kinds,
        vec![
            OpsAuditEventKind::Requested,
            OpsAuditEventKind::Granted,
            OpsAuditEventKind::Enabled,
            OpsAuditEventKind::Disabled,
        ]
    );

    let mut declined = OpsConsentGate::new(id);
    declined.request_consent(10);
    let event = declined.decline_consent(20);
    assert_eq!(event.kind, OpsAuditEventKind::Declined);
    assert_eq!(declined.consent(), ConsentState::Declined { at_ms: 20 });
    assert!(!declined.is_enabled());
    assert_eq!(
        declined.enable(30).unwrap_err(),
        ConsentGateError::ConsentDeclined
    );
    assert!(!declined.is_enabled());

    let mut revoked = OpsConsentGate::new(id);
    revoked
        .grant_consent(ConsentGrant::for_setting(id), 1)
        .unwrap();
    revoked.enable(2).unwrap();
    assert!(revoked.is_enabled());
    let event = revoked.revoke_consent(3);
    assert_eq!(event.kind, OpsAuditEventKind::Revoked);
    assert_eq!(revoked.consent(), ConsentState::Revoked { at_ms: 3 });
    assert!(!revoked.is_enabled());
    assert_eq!(
        revoked.enable(4).unwrap_err(),
        ConsentGateError::ConsentRevoked
    );
    assert!(!revoked.is_enabled());

    let mut bounded = OpsConsentGate::new(id);
    for step in 0..(MAX_OPS_AUDIT_EVENTS as u64 + 10) {
        let _ = bounded.record_failure(FailureKind::TimedOut, step);
    }
    assert_eq!(bounded.audit().len(), MAX_OPS_AUDIT_EVENTS);
    assert_eq!(
        bounded.audit().last().unwrap().at_ms,
        MAX_OPS_AUDIT_EVENTS as u64 + 9
    );
}

#[test]
fn high_and_critical_risk_require_acknowledgement_and_two_step_confirmation() {
    let mut risky_settings = 0;
    for id in OpsSettingId::ALL {
        let spec = ops_setting_spec(id);
        if !spec.risk.requires_explicit_acknowledgement() {
            continue;
        }
        risky_settings += 1;
        let mut gate = OpsConsentGate::new(id);
        gate.grant_consent(ConsentGrant::for_setting(id), 100)
            .unwrap();
        let error = gate.enable(200).unwrap_err();
        assert_eq!(error, ConsentGateError::RiskAcknowledgementRequired);
        assert!(!gate.is_enabled());
        assert_eq!(
            gate.audit().last().unwrap().kind,
            OpsAuditEventKind::Failed {
                reason: FailureKind::Rejected
            }
        );

        let mut acknowledged = ConsentGrant::for_setting(id).with_risk_acknowledgement();
        if spec.consent_requirement.requires_second_confirmation() {
            let mut gate = OpsConsentGate::new(id);
            gate.grant_consent(acknowledged, 300).unwrap();
            let error = gate.enable(400).unwrap_err();
            assert_eq!(error, ConsentGateError::SecondConfirmationRequired);
            assert!(!gate.is_enabled());
            acknowledged = acknowledged.with_second_confirmation();
        }
        let mut gate = OpsConsentGate::new(id);
        gate.grant_consent(acknowledged, 500).unwrap();
        let event = gate.enable(600).unwrap();
        assert_eq!(event.kind, OpsAuditEventKind::Enabled);
        assert!(gate.is_enabled());
    }
    assert!(risky_settings > 0);
}

#[test]
fn stale_or_mismatched_consent_token_and_changed_risk_version_fail_closed() {
    let id = OpsSettingId::McpService;
    let spec = ops_setting_spec(id);
    assert_eq!(spec.risk, OpsRiskLevel::High);

    let mut gate = OpsConsentGate::new(id);
    let stale = ConsentGrant::for_setting(id)
        .with_consent_token("ops.consent.mcp-service.stale")
        .with_risk_acknowledgement();
    assert_eq!(
        gate.grant_consent(stale, 100).unwrap_err(),
        ConsentGateError::ConsentTokenMismatch
    );
    assert_eq!(gate.consent(), ConsentState::NotRequested);
    assert!(!gate.is_enabled());

    let mut gate = OpsConsentGate::new(id);
    let wrong_version = ConsentGrant::for_setting(id)
        .with_risk_version(spec.risk_version + 1)
        .with_risk_acknowledgement();
    assert_eq!(
        gate.grant_consent(wrong_version, 100).unwrap_err(),
        ConsentGateError::RiskVersionMismatch
    );
    assert_eq!(gate.consent(), ConsentState::NotRequested);

    let mut gate = OpsConsentGate::new(id);
    let other = ConsentGrant::for_setting(OpsSettingId::Exporter);
    assert_eq!(
        gate.grant_consent(other, 100).unwrap_err(),
        ConsentGateError::SettingMismatch {
            expected: id,
            actual: OpsSettingId::Exporter,
        }
    );

    let mut gate = OpsConsentGate::new(id);
    gate.grant_consent(
        ConsentGrant::for_setting(id).with_risk_acknowledgement(),
        100,
    )
    .unwrap();
    let mut changed_token = spec;
    changed_token.consent_token = "ops.consent.mcp-service.changed";
    assert_eq!(
        gate.enable_against(changed_token, 200).unwrap_err(),
        ConsentGateError::ConsentTokenMismatch
    );
    assert!(!gate.is_enabled());

    let mut gate = OpsConsentGate::new(id);
    gate.grant_consent(
        ConsentGrant::for_setting(id).with_risk_acknowledgement(),
        100,
    )
    .unwrap();
    let mut changed_version = spec;
    changed_version.risk_version += 1;
    assert_eq!(
        gate.enable_against(changed_version, 200).unwrap_err(),
        ConsentGateError::RiskVersionMismatch
    );
    assert!(!gate.is_enabled());
    assert!(gate.enable(300).is_ok());
    assert!(gate.is_enabled());
}

#[test]
fn status_projection_is_deterministic_bounded_and_carries_typed_failures() {
    let mut inputs: Vec<OpsSettingProjectionInput> = OpsSettingId::ALL
        .into_iter()
        .rev()
        .map(|setting| {
            let mut input = default_input(setting);
            input.last_change_ms = Some(1_000);
            input.audit_receipt = AuditReceiptPresence::Present;
            input.redaction = SecretRedactionMarker::Redacted;
            input
        })
        .collect();
    let failed_index = inputs
        .iter()
        .position(|input| input.setting == OpsSettingId::McpService)
        .unwrap();
    inputs[failed_index].status = OpsStatusState::Failed {
        reason: FailureKind::PermissionDenied,
    };
    inputs[failed_index].availability = OpsCapabilityAvailability::PermissionDenied;
    let degraded_index = inputs
        .iter()
        .position(|input| input.setting == OpsSettingId::Exporter)
        .unwrap();
    inputs[degraded_index].status = OpsStatusState::Degraded;
    let pending_index = inputs
        .iter()
        .position(|input| input.setting == OpsSettingId::LocalWebDashboard)
        .unwrap();
    inputs[pending_index].status = OpsStatusState::PendingConsent;
    inputs[pending_index].audit_receipt = AuditReceiptPresence::Absent;
    inputs[pending_index].last_change_ms = None;

    let projection = OpsStatusProjection::build(&inputs).unwrap();
    assert_eq!(projection.len(), OpsSettingId::ALL.len());
    assert!(!projection.is_empty());
    assert_eq!(
        projection
            .rows()
            .iter()
            .map(|row| row.setting)
            .collect::<Vec<_>>(),
        OpsSettingId::ALL.to_vec()
    );
    for row in projection.rows() {
        let spec = ops_setting_spec(row.setting);
        assert_eq!(row.id_token, spec.id.stable_code());
        assert_eq!(row.category, spec.category);
        assert_eq!(row.label_key, spec.id.i18n_key());
        assert_eq!(row.value_key, row.status.i18n_key());
        assert_eq!(row.risk, spec.risk);
        assert_eq!(row.default_value, OpsToggleValue::Disabled);
        assert_eq!(row.consent_requirement, spec.consent_requirement);
        assert_eq!(row.scope, spec.scope);
        assert_eq!(row.feature, spec.feature);
        assert_eq!(row.failure_reason, row.status.failure_reason());
    }
    let failed = projection.row(OpsSettingId::McpService).unwrap();
    assert_eq!(
        failed.status,
        OpsStatusState::Failed {
            reason: FailureKind::PermissionDenied
        }
    );
    assert_eq!(failed.failure_reason, Some(FailureKind::PermissionDenied));
    assert!(failed.has_typed_failure());
    assert_eq!(
        failed.availability,
        OpsCapabilityAvailability::PermissionDenied
    );
    assert_eq!(failed.value_key, "ops.status.failed");
    assert_eq!(failed.last_change_ms, Some(1_000));
    assert_eq!(failed.redaction, SecretRedactionMarker::Redacted);
    assert!(failed.redaction.is_redacted());
    let degraded = projection.row(OpsSettingId::Exporter).unwrap();
    assert_eq!(degraded.status, OpsStatusState::Degraded);
    assert_eq!(degraded.failure_reason, None);
    assert!(!degraded.has_typed_failure());
    let pending = projection.row(OpsSettingId::LocalWebDashboard).unwrap();
    assert_eq!(pending.status, OpsStatusState::PendingConsent);
    assert_eq!(pending.audit_receipt, AuditReceiptPresence::Absent);
    assert_eq!(pending.last_change_ms, None);

    let mut reversed = inputs.clone();
    reversed.reverse();
    let second = OpsStatusProjection::build(&reversed).unwrap();
    assert_eq!(projection, second);

    let mut duplicate = inputs.clone();
    duplicate.push(default_input(OpsSettingId::Exporter));
    assert_eq!(
        OpsStatusProjection::build(&duplicate),
        Err(OpsProjectionError::DuplicateSetting(OpsSettingId::Exporter))
    );

    let oversized = vec![default_input(OpsSettingId::Exporter); MAX_OPS_STATUS_ROWS + 1];
    assert_eq!(
        OpsStatusProjection::build(&oversized),
        Err(OpsProjectionError::TooManyRows {
            count: MAX_OPS_STATUS_ROWS + 1,
            maximum: MAX_OPS_STATUS_ROWS,
        })
    );

    assert_eq!(
        OpsStatusState::Failed {
            reason: FailureKind::TimedOut
        }
        .failure_reason(),
        Some(FailureKind::TimedOut)
    );
    assert_eq!(OpsStatusState::Enabled.failure_reason(), None);
    assert_eq!(
        OpsCapabilityAvailability::from_failure_kind(FailureKind::Unsupported),
        OpsCapabilityAvailability::Unsupported
    );
    assert_eq!(
        OpsCapabilityAvailability::from_failure_kind(FailureKind::PermissionDenied),
        OpsCapabilityAvailability::PermissionDenied
    );
    assert_eq!(
        OpsCapabilityAvailability::from_failure_kind(FailureKind::TimedOut),
        OpsCapabilityAvailability::ExternalBlocked
    );
    assert_eq!(
        OpsCapabilityAvailability::from_failure_kind(FailureKind::IdentityChanged),
        OpsCapabilityAvailability::MissingObservation
    );
    assert!(OpsCapabilityAvailability::Available.is_available());
}

#[test]
fn projections_and_audit_events_never_contain_secret_values() {
    let secret_values = [
        "Bearer super-secret-token",
        "password=hunter2",
        "PRIVATE KEY",
        "/home/<user>/.ssh/id_ed25519",
        "C:\\Users\\<user>\\.ssh\\id_rsa",
        "ssh://maintainer@users.noreply.github.com",
    ];
    let inputs: Vec<OpsSettingProjectionInput> = OpsSettingId::ALL
        .into_iter()
        .map(|setting| {
            let mut input = default_input(setting);
            input.redaction = SecretRedactionMarker::Redacted;
            input
        })
        .collect();
    let projection = OpsStatusProjection::build(&inputs).unwrap();
    let debug = format!("{projection:?}");
    for row in projection.rows() {
        assert!(row.redaction.is_redacted());
        for secret in secret_values {
            assert!(!row.label_key.contains(secret));
            assert!(!row.value_key.contains(secret));
        }
    }
    for secret in secret_values {
        assert!(!debug.contains(secret), "projection leaked {secret}");
    }

    let mut gate = OpsConsentGate::new(OpsSettingId::McpService);
    let grant = ConsentGrant::for_setting(OpsSettingId::McpService).with_risk_acknowledgement();
    let consent_token = grant.consent_token;
    gate.grant_consent(grant, 100).unwrap();
    gate.enable(200).unwrap();
    let audit_debug = format!("{:?}", gate.audit());
    assert!(!audit_debug.contains(consent_token));
    assert!(!audit_debug.contains("ops.consent."));
    assert!(gate.audit_receipt_presence().is_present());
}

#[test]
fn host_identity_tokens_reject_credentials_paths_and_oversized_values() {
    for rejected in [
        "",
        "maintainer@users.noreply.github.com",
        "ssh://host",
        "host:22",
        "/home/<user>/.ssh/id_ed25519",
        "C:\\Users\\<user>\\.ssh\\id_rsa",
        "host name",
        "host\nname",
    ] {
        assert!(
            HostIdentityToken::new(rejected).is_err(),
            "{rejected:?} must be rejected"
        );
    }
    assert_eq!(HostIdentityToken::new(""), Err(HostIdentityError::Empty));
    assert_eq!(
        HostIdentityToken::new("a".repeat(MAX_HOST_IDENTITY_CHARS + 1)),
        Err(HostIdentityError::TooLong)
    );
    assert_eq!(
        HostIdentityToken::new("user@host"),
        Err(HostIdentityError::InvalidCharacter)
    );
    let token = HostIdentityToken::new("remote-office-1").unwrap();
    assert_eq!(token.as_str(), "remote-office-1");
    assert_eq!(token.to_string(), "remote-office-1");
    assert_eq!(HostIdentityError::Empty.stable_code(), "empty");
    assert_eq!(
        HostIdentityError::Empty.i18n_key(),
        "ops.host.identity.error.empty"
    );
}

#[test]
fn multi_host_inventory_keeps_local_and_remote_identities_separate_and_ordered() {
    let local_token = HostIdentityToken::new("local-workstation").unwrap();
    let local = LocalHostRow::new(local_token.clone());
    assert_eq!(local.badge_key(), LOCAL_HOST_BADGE_KEY);
    assert_eq!(local.identity_namespace(), LOCAL_HOST_IDENTITY_NAMESPACE);
    assert_eq!(local.scope(), OpsScope::Local);
    assert_eq!(local.identity_token(), &local_token);

    let remotes = vec![
        RemoteHostRow::from_age_ms(
            HostIdentityToken::new("remote-zeta").unwrap(),
            HostConnectionState::Connected,
            Some(5_000),
        ),
        RemoteHostRow::from_age_ms(
            HostIdentityToken::new("remote-alpha").unwrap(),
            HostConnectionState::AuthFailed,
            None,
        ),
        RemoteHostRow::from_age_ms(
            HostIdentityToken::new("remote-beta").unwrap(),
            HostConnectionState::HostKeyMismatch,
            Some(120_000),
        ),
    ];
    let inventory = HostInventoryProjection::new(local, remotes).unwrap();
    assert_eq!(inventory.host_count(), 4);
    assert_eq!(inventory.local().identity_token(), &local_token);
    assert_eq!(inventory.local().badge_key(), LOCAL_HOST_BADGE_KEY);
    assert_eq!(inventory.local().scope(), OpsScope::Local);
    assert_eq!(
        inventory
            .remotes()
            .iter()
            .map(|row| row.identity_token().as_str())
            .collect::<Vec<_>>(),
        vec!["remote-alpha", "remote-beta", "remote-zeta"]
    );
    for remote in inventory.remotes() {
        assert_ne!(remote.identity_token(), inventory.local().identity_token());
        assert_ne!(remote.badge_key(), inventory.local().badge_key());
        assert_eq!(remote.badge_key(), REMOTE_HOST_BADGE_KEY);
        assert_eq!(
            remote.read_only_badge_key(),
            REMOTE_HOST_READ_ONLY_BADGE_KEY
        );
        assert_eq!(remote.identity_namespace(), REMOTE_HOST_IDENTITY_NAMESPACE);
        assert_eq!(remote.scope(), OpsScope::Remote);
        assert_ne!(
            remote.identity_namespace(),
            inventory.local().identity_namespace()
        );
    }
    let alpha = &inventory.remotes()[0];
    assert_eq!(alpha.connection(), HostConnectionState::AuthFailed);
    assert_eq!(alpha.snapshot_age(), SnapshotAgeToken::Unknown);
    let beta = &inventory.remotes()[1];
    assert_eq!(beta.connection(), HostConnectionState::HostKeyMismatch);
    assert_eq!(beta.snapshot_age(), SnapshotAgeToken::Minutes);
    let zeta = &inventory.remotes()[2];
    assert_eq!(zeta.connection(), HostConnectionState::Connected);
    assert_eq!(zeta.snapshot_age(), SnapshotAgeToken::Fresh);
    assert!(zeta.connection().is_connected());
    assert!(!alpha.connection().is_connected());
}

#[test]
fn multi_host_inventory_rejects_collisions_duplicates_and_excess_rows() {
    let local = LocalHostRow::new(HostIdentityToken::new("local-host").unwrap());
    let duplicate = vec![
        RemoteHostRow::new(
            HostIdentityToken::new("remote-a").unwrap(),
            HostConnectionState::Connected,
            SnapshotAgeToken::Fresh,
        ),
        RemoteHostRow::new(
            HostIdentityToken::new("remote-a").unwrap(),
            HostConnectionState::Offline,
            SnapshotAgeToken::Unknown,
        ),
    ];
    assert_eq!(
        HostInventoryProjection::new(local.clone(), duplicate),
        Err(HostInventoryError::DuplicateRemoteIdentity)
    );

    let collision = vec![RemoteHostRow::new(
        HostIdentityToken::new("local-host").unwrap(),
        HostConnectionState::Connected,
        SnapshotAgeToken::Fresh,
    )];
    assert_eq!(
        HostInventoryProjection::new(local.clone(), collision),
        Err(HostInventoryError::RemoteMatchesLocalIdentity)
    );

    let too_many: Vec<RemoteHostRow> = (0..=MAX_REMOTE_HOST_ROWS)
        .map(|index| {
            RemoteHostRow::new(
                HostIdentityToken::new(format!("remote-{index}")).unwrap(),
                HostConnectionState::Connected,
                SnapshotAgeToken::Fresh,
            )
        })
        .collect();
    assert_eq!(
        HostInventoryProjection::new(local, too_many),
        Err(HostInventoryError::TooManyRemoteHosts {
            count: MAX_REMOTE_HOST_ROWS + 1,
            maximum: MAX_REMOTE_HOST_ROWS,
        })
    );
}

#[test]
fn connection_and_snapshot_age_tokens_are_complete_and_unique() {
    let connection_codes: BTreeSet<&str> = HostConnectionState::ALL
        .iter()
        .map(|state| state.stable_code())
        .collect();
    let connection_keys: BTreeSet<&str> = HostConnectionState::ALL
        .iter()
        .map(|state| state.i18n_key())
        .collect();
    assert_eq!(connection_codes.len(), HostConnectionState::ALL.len());
    assert_eq!(connection_keys.len(), HostConnectionState::ALL.len());
    for state in HostConnectionState::ALL {
        assert_eq!(
            state.is_connected(),
            state == HostConnectionState::Connected
        );
        assert!(state.i18n_key().starts_with("ops.host.connection."));
    }
    let age_codes: BTreeSet<&str> = SnapshotAgeToken::ALL
        .iter()
        .map(|age| age.stable_code())
        .collect();
    let age_keys: BTreeSet<&str> = SnapshotAgeToken::ALL
        .iter()
        .map(|age| age.i18n_key())
        .collect();
    assert_eq!(age_codes.len(), SnapshotAgeToken::ALL.len());
    assert_eq!(age_keys.len(), SnapshotAgeToken::ALL.len());
    assert_eq!(
        SnapshotAgeToken::from_age_ms(None),
        SnapshotAgeToken::Unknown
    );
    assert_eq!(
        SnapshotAgeToken::from_age_ms(Some(0)),
        SnapshotAgeToken::Fresh
    );
    assert_eq!(
        SnapshotAgeToken::from_age_ms(Some(10_000)),
        SnapshotAgeToken::Recent
    );
    assert_eq!(
        SnapshotAgeToken::from_age_ms(Some(60_000)),
        SnapshotAgeToken::Minutes
    );
    assert_eq!(
        SnapshotAgeToken::from_age_ms(Some(3_600_000)),
        SnapshotAgeToken::Hours
    );
    assert_eq!(
        SnapshotAgeToken::from_age_ms(Some(86_400_000)),
        SnapshotAgeToken::Days
    );
}

#[test]
fn scenes_register_page_consent_panels_and_multi_host_with_existing_features() {
    assert_eq!(OPS_SCENES.len(), OPS_SETTING_COUNT + 3);
    let mut scene_tokens = BTreeSet::new();
    for scene in OPS_SCENES {
        assert!(scene_tokens.insert(scene.scene_token));
        assert_eq!(ops_scene_spec(scene.scene_token), Some(scene));
        if let Some(feature) = scene.feature {
            assert!(FeatureId::ALL.contains(&feature));
        }
        if let Some(setting) = scene.setting {
            let spec = ops_setting_spec(setting);
            assert_eq!(scene.scene_token, spec.scene_token);
            assert_eq!(scene.feature, spec.feature);
        }
    }
    assert_eq!(OPS_SCENES.len(), scene_tokens.len());
    assert_eq!(
        ops_scene_spec(OPS_SETTINGS_PAGE_SCENE).unwrap().setting,
        None
    );
    assert_eq!(
        ops_scene_spec(OPS_SETTINGS_CONSENT_SCENE).unwrap().setting,
        None
    );
    assert_eq!(ops_scene_spec(OPS_MULTI_HOST_SCENE).unwrap().setting, None);
    assert!(ops_scene_spec("ops.settings.unknown").is_none());
    assert_eq!(ops_setting_for_scene(OPS_SETTINGS_PAGE_SCENE), None);
    assert_eq!(ops_setting_for_scene(OPS_MULTI_HOST_SCENE), None);
    for id in OpsSettingId::ALL {
        assert_eq!(
            ops_setting_for_scene(id.scene_token()),
            Some(ops_setting_spec(id))
        );
    }
}
