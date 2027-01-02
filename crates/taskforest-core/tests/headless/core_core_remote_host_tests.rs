//! test-intent: behavior
//!
//! Behavior tests for read-only remote host observation (OPS-0906) and the
//! multi-host inventory (OPS-0907): default-off consent, host-key
//! verification, closed command allowlist, bounded evaluation, typed
//! outcomes, host-scoped process identity, deterministic inventory rows,
//! credential redaction, bounded audit and serde round-trips.

use std::collections::HashSet;

use serde_json::Value;

use super::*;
use crate::core::history::HistoryMetric;
use crate::core::process::ProcessLiveKey;

const SECRET_HANDLE: &str = "credential-handle-secret-token-abc123";

#[rustfmt::skip]
fn id(value: &str) -> RemoteHostId { RemoteHostId::new(value).expect("valid host id") }
#[rustfmt::skip]
fn endpoint() -> RemoteEndpoint { RemoteEndpoint::new("host-a.example", 22, Some("observer")).expect("valid endpoint") }
#[rustfmt::skip]
fn fingerprint(byte: u8) -> HostKeyFingerprint { HostKeyFingerprint::new(HostKeyAlgorithm::Ed25519, format!("{byte:02x}").repeat(32)).expect("valid fingerprint") }
#[rustfmt::skip]
fn probe<'a>(key: &'a HostKeyFingerprint, now_ms: u64) -> RemoteHostProbe<'a> {
    RemoteHostProbe { now_ms, online: true, authenticated: true, presented_host_key: Some(key), remote_schema_version: Some(REMOTE_HOST_SCHEMA_VERSION), elapsed_ms: 0, active_requests: 0, response_bytes: Some(64) }
}
#[rustfmt::skip]
fn enabled_config(host_id: &str) -> RemoteHostConfig {
    let mut config = RemoteHostConfig::new(id(host_id), endpoint());
    config.stale_after_ms = 5_000;
    config.record_host_key(fingerprint(0x11), 100);
    config.grant_consent(110);
    config.enable(120).expect("enable after consent");
    config
}
#[rustfmt::skip]
fn round_trip<T>(value: &T) -> T where T: serde::Serialize + serde::de::DeserializeOwned {
    let encoded = serde_json::to_string(value).expect("encode");
    serde_json::from_str(&encoded).expect("decode")
}

#[test]
#[rustfmt::skip]
fn default_off_host_is_never_polled_or_enabled() {
    let config = RemoteHostConfig::new(id("host-a"), endpoint());
    assert!(!config.enabled);
    assert_eq!(config.consent, RemoteConsentState::NotRequested);
    assert!(!config.consent.is_granted());
    assert!(!config.is_polling_enabled());
    assert_eq!(config.transport, RemoteTransport::SshReadOnly);
    assert!(config.transport.is_read_only());
    assert_eq!(config.transport.stable_code(), "ssh_read_only");
    assert!(config.credential.is_none());
    assert!(config.host_key.is_none());
    assert_eq!(config.validate(), Ok(()));

    let key = fingerprint(0x11);
    let p = probe(&key, 1_000);
    assert_eq!(evaluate_remote_request(&config, &p), RemoteOutcome::Denied);

    let mut inventory = MultiHostInventory::new();
    assert!(inventory.is_empty());
    inventory.register_host(config).expect("register default-off host");
    assert_eq!(inventory.host_count(), 1);
    let rows = inventory.rows(1_000);
    assert_eq!(rows.len(), 2);
    assert!(rows[0].identity.is_local());
    assert_eq!(rows[0].identity.host_id(), LOCAL_HOST_ROW_ID);
    assert_eq!(rows[0].state, HostRowState::Local);
    assert!(rows[0].last_success_ms.is_none());
    assert!(rows[0].observed_version.is_none());
    assert_eq!(rows[0].capabilities.command_count(), 0);
    assert_eq!(rows[1].identity.remote_host_id(), Some(&id("host-a")));
    assert_eq!(rows[1].state, HostRowState::Disabled);
    assert!(rows[1].last_success_ms.is_none());
    assert!(!rows[1].state.is_fresh());

    let outcome = inventory.evaluate_host(&id("host-a"), RemoteCommand::Snapshot, &p, None).expect("evaluate registered host");
    assert_eq!(outcome, RemoteOutcome::Denied);
    let audit = inventory.audit();
    assert_eq!(audit.len(), 1);
    let entry = &audit.entries()[0];
    assert_eq!(entry.host_id, id("host-a"));
    assert_eq!(entry.command, RemoteCommand::Snapshot);
    assert_eq!(entry.outcome, RemoteOutcome::Denied);
    assert_eq!(entry.result_size_bytes, None);
    assert_eq!(entry.recorded_at_ms, 1_000);

    assert_eq!(inventory.enable_host(&id("host-a"), 2_000), Err(RemoteHostError::ConsentRequired));
    assert_eq!(inventory.decline_consent(&id("host-a"), 2_100), Ok(RemoteConfigEvent::ConsentDeclined { decided_at_ms: 2_100 }));
    assert_eq!(inventory.enable_host(&id("host-a"), 2_200), Err(RemoteHostError::ConsentDeclined));
    assert!(!inventory.host_config(&id("host-a")).expect("registered").enabled);
    assert_eq!(inventory.rows(2_300)[1].state, HostRowState::Disabled);
}

#[test]
#[rustfmt::skip]
fn opt_in_and_disable_lifecycle_stops_polling() {
    let host = id("host-a");
    let mut inventory = MultiHostInventory::new();
    inventory.register_host(RemoteHostConfig::new(host.clone(), endpoint())).expect("register");
    assert_eq!(inventory.grant_consent(&host, 10), Ok(RemoteConfigEvent::ConsentGranted { decided_at_ms: 10 }));
    assert!(!inventory.host_config(&host).expect("host").is_polling_enabled());
    assert_eq!(inventory.enable_host(&host, 20), Ok(RemoteConfigEvent::Enabled { at_ms: 20 }));
    assert!(inventory.host_config(&host).expect("host").is_polling_enabled());
    assert_eq!(inventory.record_host_key(&host, fingerprint(0x11), 30), Ok(RemoteConfigEvent::HostKeyRecorded { at_ms: 30 }));

    let key = fingerprint(0x11);
    let caps = RemoteCapabilitySummary::new(REMOTE_HOST_SCHEMA_VERSION, [RemoteCommand::DiagnosticsHealth, RemoteCommand::Snapshot]);
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &probe(&key, 1_000), Some(&caps)).expect("evaluate"), RemoteOutcome::Success);
    let rows = inventory.rows(1_000);
    assert_eq!((rows[1].state, rows[1].last_success_ms, rows[1].observed_version), (HostRowState::Fresh, Some(1_000), Some(1)));
    assert_eq!(rows[1].capabilities, caps.normalized());

    assert_eq!(inventory.disable_host(&host, 2_000), Ok(RemoteConfigEvent::Disabled { at_ms: 2_000 }));
    assert!(!inventory.host_config(&host).expect("host").is_polling_enabled());
    let rows = inventory.rows(2_000);
    assert_eq!(rows[1].state, HostRowState::Disabled);
    assert!(!rows[1].state.is_fresh());
    assert_eq!(rows[1].last_success_ms, Some(1_000));
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &probe(&key, 2_500), None).expect("evaluate"), RemoteOutcome::Denied);

    assert_eq!(inventory.enable_host(&host, 3_000), Ok(RemoteConfigEvent::Enabled { at_ms: 3_000 }));
    assert_eq!(inventory.rows(3_000)[1].state, HostRowState::Stale, "re-enable must not look fresh");
    assert_eq!(inventory.decline_consent(&host, 4_000), Ok(RemoteConfigEvent::ConsentDeclined { decided_at_ms: 4_000 }));
    assert_eq!(inventory.enable_host(&host, 4_100), Err(RemoteHostError::ConsentDeclined));
    assert_eq!(inventory.rows(4_100)[1].state, HostRowState::Disabled);

    inventory.grant_consent(&host, 4_200).expect("consent");
    inventory.enable_host(&host, 4_300).expect("enable");
    assert_eq!(inventory.remove_host(&host, 5_000), Ok(RemoteConfigEvent::Removed { at_ms: 5_000 }));
    assert_eq!(inventory.host_count(), 0);
    assert!(inventory.is_empty());
    let rows = inventory.rows(5_000);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].identity.is_local());
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &probe(&key, 5_050), None), Err(RemoteHostError::HostNotFound));
    assert_eq!(inventory.disable_host(&host, 5_100), Err(RemoteHostError::HostNotFound));
    assert!(inventory.host_config(&host).is_none());
}

#[test]
#[rustfmt::skip]
fn host_key_verification_fails_closed_without_trust_on_first_use() {
    let recorded_key = fingerprint(0x11);
    let other_key = fingerprint(0x22);
    assert_eq!(verify_host_key(None, Some(&recorded_key)), HostKeyVerificationOutcome::Unknown);
    assert_eq!(HostKeyVerificationOutcome::Unknown.require_verified(), Err(RemoteHostError::HostKeyUnknown));

    let recorded = RecordedHostKey::new(recorded_key.clone(), 5);
    assert!(!recorded.is_revoked());
    assert_eq!(verify_host_key(Some(&recorded), None), HostKeyVerificationOutcome::Unknown);
    assert_eq!(verify_host_key(Some(&recorded), Some(&other_key)), HostKeyVerificationOutcome::Mismatch);
    assert_eq!(verify_host_key(Some(&recorded), Some(&recorded_key)), HostKeyVerificationOutcome::Match);
    assert_eq!(HostKeyVerificationOutcome::Match.require_verified(), Ok(()));
    assert_eq!(HostKeyVerificationOutcome::Mismatch.require_verified(), Err(RemoteHostError::HostKeyMismatch));

    let mut revoked = recorded.clone();
    revoked.revoke(9);
    assert!(revoked.is_revoked());
    assert_eq!(verify_host_key(Some(&revoked), Some(&recorded_key)), HostKeyVerificationOutcome::Revoked);
    assert_eq!(HostKeyVerificationOutcome::Revoked.require_verified(), Err(RemoteHostError::HostKeyRevoked));
    let distinct: HashSet<&str> = HostKeyVerificationOutcome::ALL.iter().map(|o| o.stable_code()).collect();
    assert_eq!(HostKeyVerificationOutcome::ALL.len(), 4);
    assert_eq!(distinct.len(), 4);

    assert_eq!(HostKeyFingerprint::new(HostKeyAlgorithm::Ed25519, "abc"), Err(RemoteHostError::InvalidHostKeyFingerprint));
    assert_eq!(HostKeyFingerprint::new(HostKeyAlgorithm::Ed25519, "zz".repeat(32)), Err(RemoteHostError::InvalidHostKeyFingerprint));
    let upper = HostKeyFingerprint::new(HostKeyAlgorithm::EcdsaSha256, "AB".repeat(32)).expect("upper");
    assert_eq!((upper.algorithm(), upper.digest_hex()), (HostKeyAlgorithm::EcdsaSha256, "ab".repeat(32).as_str()));
    assert_eq!(upper.to_string(), format!("ecdsa_sha256:{}", "ab".repeat(32)));
    assert_eq!(HostKeyAlgorithm::ALL.len(), 3);

    let mut config = RemoteHostConfig::new(id("host-a"), endpoint());
    config.grant_consent(10);
    config.record_host_key(recorded_key.clone(), 20);
    config.enable(30).expect("enable");
    assert_eq!(evaluate_remote_request(&config, &probe(&other_key, 1_000)), RemoteOutcome::HostKeyMismatch);
    let mut absent = probe(&other_key, 1_000);
    absent.presented_host_key = None;
    assert_eq!(evaluate_remote_request(&config, &absent), RemoteOutcome::HostKeyUnknown);
    config.revoke_host_key(40).expect("revoke");
    assert_eq!(evaluate_remote_request(&config, &probe(&recorded_key, 1_000)), RemoteOutcome::HostKeyMismatch);

    let mut inventory = MultiHostInventory::new();
    inventory.register_host(RemoteHostConfig { consent: RemoteConsentState::Granted { decided_at_ms: 10 }, ..RemoteHostConfig::new(id("host-b"), endpoint()) }).expect("register");
    inventory.enable_host(&id("host-b"), 20).expect("enable");
    assert_eq!(inventory.evaluate_host(&id("host-b"), RemoteCommand::Snapshot, &probe(&recorded_key, 1_000), None).expect("evaluate"), RemoteOutcome::HostKeyUnknown);
    assert!(inventory.host_config(&id("host-b")).expect("host").host_key.is_none());
    assert_eq!(inventory.rows(1_000)[1].state, HostRowState::HostKeyUnknown);
}

#[test]
#[rustfmt::skip]
fn allowlist_rejects_arbitrary_commands_and_smuggled_parameters() {
    assert_eq!(RemoteCommand::ALL.len(), 7);
    let mut tokens = HashSet::new();
    for command in RemoteCommand::ALL {
        assert!(command.is_read_only());
        assert_eq!(RemoteCommand::parse(command.token()), Some(command));
        assert!(tokens.insert(command.token()));
        assert!(command.schema_id().starts_with("taskforest.remote.command."));
    }
    for arbitrary in ["bash", "shell", "sudo", "snapshot; rm -rf /", "SNAPSHOT", "", "history_query --write"] {
        assert_eq!(RemoteCommand::parse(arbitrary), None);
    }
    let reject = RemoteCommandRequest::decode_json;
    assert_eq!(reject(r#"{"command":"shell","parameters":{}}"#), Err(RemoteHostError::CommandNotAllowed));
    assert_eq!(reject(r#"{"command":"snapshot; rm -rf /","parameters":{}}"#), Err(RemoteHostError::CommandNotAllowed));
    assert_eq!(reject(r#"{"parameters":{}}"#), Err(RemoteHostError::MissingParameter));
    assert_eq!(reject(r#"{"command":7,"parameters":{}}"#), Err(RemoteHostError::InvalidParameter));
    assert_eq!(reject(r#"{"command":"snapshot","parameters":{},"shell":"id"}"#), Err(RemoteHostError::UnknownParameter));
    assert_eq!(reject(r#"{"command":"snapshot","parameters":{"path":"/etc/passwd"}}"#), Err(RemoteHostError::UnknownParameter));
    assert_eq!(reject(r#"{"command":"process_list","parameters":{"command":"kill"}}"#), Err(RemoteHostError::UnknownParameter));
    assert_eq!(reject(r#"{"command":"process_list","parameters":{"limit":0}}"#), Err(RemoteHostError::InvalidParameter));
    assert_eq!(reject(r#"{"command":"process_list","parameters":{"limit":129}}"#), Err(RemoteHostError::InvalidParameter));
    assert_eq!(reject(r#"{"command":"process_list","parameters":{"limit":"10"}}"#), Err(RemoteHostError::InvalidParameter));
    assert_eq!(reject(r#"{"command":"history_query","parameters":{"metric":"not-a-metric"}}"#), Err(RemoteHostError::InvalidParameter));
    assert_eq!(reject(r#"{"command":"history_query","parameters":{}}"#), Err(RemoteHostError::MissingParameter));
    assert_eq!(reject(r#"{"command":"history_query","parameters":{"metric":"cpu-usage-pct","since_ms":10,"until_ms":5}}"#), Err(RemoteHostError::InvalidParameter));
    assert_eq!(reject(r#"{"command":"process_detail","parameters":{"pid":0,"start_token":7}}"#), Err(RemoteHostError::InvalidParameter));
    assert_eq!(reject(r#"{"command":"process_detail","parameters":{"pid":42}}"#), Err(RemoteHostError::MissingParameter));
    assert_eq!(reject(r#"{"command":"process_detail","parameters":{"pid":"42","start_token":7}}"#), Err(RemoteHostError::InvalidParameter));
    assert_eq!(reject(r#"{"command":"snapshot","parameters":[]}"#), Err(RemoteHostError::InvalidParameter));
    assert_eq!(reject(r#""snapshot""#), Err(RemoteHostError::InvalidParameter));

    let padding = "x".repeat(MAX_REMOTE_PARAMS_BYTES + 16);
    let oversized = format!(r#"{{"command":"snapshot","parameters":{{}},"padding":"{padding}"}}"#);
    assert_eq!(RemoteCommandRequest::decode_json(&oversized), Err(RemoteHostError::ParameterPayloadTooLarge { max_bytes: MAX_REMOTE_PARAMS_BYTES }));

    let metric = HistoryMetric::CpuUsagePct;
    assert_eq!(RemoteCommandRequest::process_list(0).err(), Some(RemoteHostError::InvalidParameter));
    assert_eq!(RemoteCommandRequest::process_list(MAX_REMOTE_RESULT_ROWS + 1).err(), Some(RemoteHostError::InvalidParameter));
    assert!(RemoteCommandRequest::process_list(MAX_REMOTE_RESULT_ROWS).is_ok());
    assert_eq!(RemoteCommandRequest::service_list(0).err(), Some(RemoteHostError::InvalidParameter));
    assert_eq!(RemoteCommandRequest::startup_list(0).err(), Some(RemoteHostError::InvalidParameter));
    assert_eq!(RemoteCommandRequest::history_query(metric, 0, None, None).err(), Some(RemoteHostError::InvalidParameter));
    assert_eq!(RemoteCommandRequest::history_query(metric, MAX_REMOTE_HISTORY_POINTS + 1, None, None).err(), Some(RemoteHostError::InvalidParameter));
    assert_eq!(RemoteCommandRequest::history_query(metric, 4, Some(10), Some(5)).err(), Some(RemoteHostError::InvalidParameter));
    assert_eq!(RemoteCommandRequest::from_parts(RemoteCommand::Snapshot, RemoteCommandParameters::DiagnosticsHealth), Err(RemoteHostError::InvalidParameter));

    let target = ProcessLiveKey::new(42, 7).expect("process key");
    let requests = [
        RemoteCommandRequest::snapshot(),
        RemoteCommandRequest::history_query(metric, 12, Some(100), Some(200)).expect("history"),
        RemoteCommandRequest::process_list(8).expect("process list"),
        RemoteCommandRequest::process_detail(target),
        RemoteCommandRequest::service_list(16).expect("service list"),
        RemoteCommandRequest::startup_list(32).expect("startup list"),
        RemoteCommandRequest::diagnostics_health(),
    ];
    for request in requests {
        let value = serde_json::to_value(&request).expect("encode request");
        assert!(value.get("command").and_then(Value::as_str).is_some());
        assert_eq!(RemoteCommandRequest::decode_value(value.clone()).expect("decode"), request);
        let text = serde_json::to_string(&request).expect("encode text");
        assert_eq!(RemoteCommandRequest::decode_json(&text).expect("decode json"), request);
        let decoded: RemoteCommandRequest = serde_json::from_value(value).expect("serde decode");
        assert_eq!(decoded, request);
    }
    assert_eq!(RemoteCommandRequest::decode_json(r#"{"command":"snapshot","parameters":null}"#), Ok(RemoteCommandRequest::snapshot()));
}

#[test]
#[rustfmt::skip]
fn bounded_evaluation_distinguishes_all_typed_outcomes() {
    let key = fingerprint(0x11);
    let mut config = enabled_config("host-a");
    let base = probe(&key, 1_000);
    assert_eq!(evaluate_remote_request(&config, &base), RemoteOutcome::Success);
    let mut offline = base;
    offline.online = false;
    assert_eq!(evaluate_remote_request(&config, &offline), RemoteOutcome::Offline);
    let mut unauthenticated = base;
    unauthenticated.authenticated = false;
    assert_eq!(evaluate_remote_request(&config, &unauthenticated), RemoteOutcome::AuthFailed);
    let mut timeout = base;
    timeout.elapsed_ms = config.request_timeout_ms;
    assert_eq!(evaluate_remote_request(&config, &timeout), RemoteOutcome::Timeout);
    let mut saturated = base;
    saturated.active_requests = config.max_concurrent_requests;
    assert_eq!(evaluate_remote_request(&config, &saturated), RemoteOutcome::OverLimit);
    let mut oversized = base;
    oversized.response_bytes = Some(config.max_response_bytes + 1);
    assert_eq!(evaluate_remote_request(&config, &oversized), RemoteOutcome::OverLimit);
    let mut missing = base;
    missing.response_bytes = None;
    assert_eq!(evaluate_remote_request(&config, &missing), RemoteOutcome::Stale);
    let mut newer = base;
    newer.remote_schema_version = Some(REMOTE_HOST_SCHEMA_VERSION + 1);
    assert_eq!(evaluate_remote_request(&config, &newer), RemoteOutcome::VersionIncompatible);
    let mut zero_version = base;
    zero_version.remote_schema_version = Some(0);
    assert_eq!(evaluate_remote_request(&config, &zero_version), RemoteOutcome::VersionIncompatible);
    let mut no_version = base;
    no_version.remote_schema_version = None;
    assert_eq!(evaluate_remote_request(&config, &no_version), RemoteOutcome::VersionIncompatible);
    let mismatch_key = fingerprint(0x22);
    assert_eq!(evaluate_remote_request(&config, &probe(&mismatch_key, 1_000)), RemoteOutcome::HostKeyMismatch);
    let mut no_key = probe(&key, 1_000);
    no_key.presented_host_key = None;
    assert_eq!(evaluate_remote_request(&config, &no_key), RemoteOutcome::HostKeyUnknown);
    config.disable(1_100);
    assert_eq!(evaluate_remote_request(&config, &base), RemoteOutcome::Denied);

    let codes: HashSet<&str> = RemoteOutcome::ALL.iter().map(|o| o.stable_code()).collect();
    assert_eq!(RemoteOutcome::ALL.len(), 10);
    assert_eq!(codes.len(), 10);
    for outcome in RemoteOutcome::ALL {
        assert_eq!(outcome.is_success(), outcome == RemoteOutcome::Success);
        assert_eq!(outcome.is_retryable(), matches!(outcome, RemoteOutcome::Offline | RemoteOutcome::Timeout));
    }
    let states = [HostRowState::Local, HostRowState::Disabled, HostRowState::Fresh, HostRowState::Stale, HostRowState::Offline, HostRowState::AuthFailed, HostRowState::HostKeyMismatch, HostRowState::HostKeyUnknown, HostRowState::VersionIncompatible, HostRowState::Timeout, HostRowState::OverLimit, HostRowState::Denied];
    let row_codes: HashSet<&str> = states.iter().map(|state| state.stable_code()).collect();
    assert_eq!(row_codes.len(), 12);
    for outcome in RemoteOutcome::ALL {
        assert_eq!(HostRowState::from_outcome(outcome) == HostRowState::Fresh, outcome == RemoteOutcome::Success);
    }
}

#[test]
#[rustfmt::skip]
fn config_endpoint_identity_and_bounds_validate_typed() {
    let base = RemoteHostConfig::new(id("host-a"), endpoint());
    let mut timeout_low = base.clone();
    timeout_low.request_timeout_ms = 0;
    assert_eq!(timeout_low.validate(), Err(RemoteHostError::RequestTimeoutOutOfRange { value_ms: 0, minimum_ms: MIN_REMOTE_TIMEOUT_MS, maximum_ms: MAX_REMOTE_TIMEOUT_MS }));
    let mut timeout_high = base.clone();
    timeout_high.request_timeout_ms = MAX_REMOTE_TIMEOUT_MS + 1;
    assert!(matches!(timeout_high.validate(), Err(RemoteHostError::RequestTimeoutOutOfRange { .. })));
    let mut concurrency_low = base.clone();
    concurrency_low.max_concurrent_requests = 0;
    assert!(matches!(concurrency_low.validate(), Err(RemoteHostError::ConcurrencyOutOfRange { .. })));
    let mut concurrency_high = base.clone();
    concurrency_high.max_concurrent_requests = MAX_REMOTE_CONCURRENT_REQUESTS + 1;
    assert!(matches!(concurrency_high.validate(), Err(RemoteHostError::ConcurrencyOutOfRange { .. })));
    let mut response_low = base.clone();
    response_low.max_response_bytes = MIN_REMOTE_RESPONSE_BYTES - 1;
    assert!(matches!(response_low.validate(), Err(RemoteHostError::ResponseLimitOutOfRange { .. })));
    let mut response_high = base.clone();
    response_high.max_response_bytes = MAX_REMOTE_RESPONSE_BYTES + 1;
    assert!(matches!(response_high.validate(), Err(RemoteHostError::ResponseLimitOutOfRange { .. })));
    let mut stale_low = base.clone();
    stale_low.stale_after_ms = 0;
    assert!(matches!(stale_low.validate(), Err(RemoteHostError::StaleThresholdOutOfRange { .. })));
    let mut stale_high = base.clone();
    stale_high.stale_after_ms = MAX_REMOTE_STALE_AFTER_MS + 1;
    assert!(matches!(stale_high.validate(), Err(RemoteHostError::StaleThresholdOutOfRange { .. })));
    let mut bad_retries = base.clone();
    bad_retries.retry_policy.max_retries = MAX_REMOTE_RETRIES + 1;
    assert_eq!(bad_retries.validate(), Err(RemoteHostError::InvalidRetryPolicy));
    let mut bad_base = base.clone();
    bad_base.retry_policy.base_backoff_ms = 0;
    assert_eq!(bad_base.validate(), Err(RemoteHostError::InvalidRetryPolicy));
    let mut bad_max = base.clone();
    bad_max.retry_policy.max_backoff_ms = bad_max.retry_policy.base_backoff_ms - 1;
    assert_eq!(bad_max.validate(), Err(RemoteHostError::InvalidRetryPolicy));
    let mut bad_ceiling = base.clone();
    bad_ceiling.retry_policy.max_backoff_ms = MAX_REMOTE_BACKOFF_MS + 1;
    assert_eq!(bad_ceiling.validate(), Err(RemoteHostError::InvalidRetryPolicy));
    let mut enabled_without_consent = base.clone();
    enabled_without_consent.enabled = true;
    assert_eq!(enabled_without_consent.validate(), Err(RemoteHostError::ConsentRequired));
    let mut declined = enabled_without_consent.clone();
    declined.consent = RemoteConsentState::Declined { decided_at_ms: 1 };
    assert_eq!(declined.validate(), Err(RemoteHostError::ConsentDeclined));

    for bad in ["", "UPPER", "-lead", "has space", "semi;colon", "slash/path"] {
        assert_eq!(RemoteHostId::new(bad), Err(RemoteHostError::InvalidHostId), "host id {bad:?}");
    }
    assert_eq!(RemoteHostId::new("local"), Err(RemoteHostError::ReservedHostId));
    assert_eq!(RemoteHostId::new("a".repeat(MAX_REMOTE_HOST_ID_CHARS + 1)), Err(RemoteHostError::InvalidHostId));
    assert!(RemoteHostId::new("node-1.prod").is_ok());

    let normalized = RemoteEndpoint::new("  Host-A.Example  ", 2222, Some("deploy_1")).expect("endpoint");
    assert_eq!((normalized.hostname(), normalized.port(), normalized.user_ref()), ("host-a.example", 2222, Some("deploy_1")));
    let v6 = RemoteEndpoint::new("2001:DB8::1", 22, None).expect("ipv6");
    assert_eq!((v6.hostname(), v6.user_ref()), ("2001:db8::1", None));
    let v4 = RemoteEndpoint::new("192.0.2.10", 22, None).expect("ipv4");
    assert_eq!(v4.hostname(), "192.0.2.10");
    for bad_host in ["", "host name", "user@host", "host;rm", "-bad.example", "bad-.example", "a..b", ".leading", "trailing."] {
        assert_eq!(RemoteEndpoint::new(bad_host, 22, None), Err(RemoteHostError::InvalidHostname), "host {bad_host:?}");
    }
    assert_eq!(RemoteEndpoint::new("host.example", 0, None), Err(RemoteHostError::InvalidPort));
    for bad_user in ["", "-root", "root;rm", "has space", "user@host", "slash/user"] {
        assert_eq!(RemoteEndpoint::new("host.example", 22, Some(bad_user)), Err(RemoteHostError::InvalidUserRef), "user {bad_user:?}");
    }
    let long_user = "u".repeat(MAX_REMOTE_USER_REF_CHARS + 1);
    assert_eq!(RemoteEndpoint::new("host.example", 22, Some(long_user.as_str())), Err(RemoteHostError::InvalidUserRef));

    let mut inventory = MultiHostInventory::new();
    let mut already_enabled = base;
    already_enabled.consent = RemoteConsentState::Granted { decided_at_ms: 1 };
    already_enabled.enabled = true;
    assert_eq!(inventory.register_host(already_enabled), Err(RemoteHostError::AutoStartForbidden));
    assert!(inventory.is_empty());
}

#[test]
#[rustfmt::skip]
fn stale_and_offline_rows_never_look_fresh() {
    let host = id("host-a");
    let mut inventory = MultiHostInventory::new();
    let mut config = RemoteHostConfig::new(host.clone(), endpoint());
    config.stale_after_ms = 5_000;
    inventory.register_host(config).expect("register");
    inventory.grant_consent(&host, 10).expect("consent");
    inventory.enable_host(&host, 20).expect("enable");
    inventory.record_host_key(&host, fingerprint(0x11), 30).expect("key");
    let key = fingerprint(0x11);
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &probe(&key, 1_000), None).expect("evaluate"), RemoteOutcome::Success);
    assert_eq!(inventory.rows(1_000)[1].state, HostRowState::Fresh);
    assert_eq!(inventory.rows(6_000)[1].state, HostRowState::Fresh, "boundary is inclusive");
    assert_eq!(inventory.rows(6_001)[1].state, HostRowState::Stale);
    let stale_rows = inventory.rows(6_001);
    assert!(!stale_rows[1].state.is_fresh());
    assert_eq!((stale_rows[1].last_success_ms, stale_rows[1].observed_version), (Some(1_000), Some(1)));

    let mut offline = probe(&key, 7_000);
    offline.online = false;
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &offline, None).expect("offline"), RemoteOutcome::Offline);
    let rows = inventory.rows(7_000);
    assert_eq!((rows[1].state, rows[1].state.is_fresh(), rows[1].last_success_ms), (HostRowState::Offline, false, Some(1_000)));

    let mut missing = probe(&key, 8_000);
    missing.response_bytes = None;
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &missing, None).expect("stale"), RemoteOutcome::Stale);
    assert_eq!(inventory.rows(8_000)[1].state, HostRowState::Stale);

    let mut timeout = probe(&key, 9_000);
    timeout.elapsed_ms = MAX_REMOTE_TIMEOUT_MS;
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &timeout, None).expect("timeout"), RemoteOutcome::Timeout);
    assert_eq!(inventory.rows(9_000)[1].state, HostRowState::Timeout);

    let mut auth_failed = probe(&key, 10_000);
    auth_failed.authenticated = false;
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &auth_failed, None).expect("auth"), RemoteOutcome::AuthFailed);
    assert_eq!(inventory.rows(10_000)[1].state, HostRowState::AuthFailed);

    let mut later_version = probe(&key, 11_000);
    later_version.remote_schema_version = Some(REMOTE_HOST_SCHEMA_VERSION + 1);
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &later_version, None).expect("version"), RemoteOutcome::VersionIncompatible);
    let rows = inventory.rows(11_000);
    assert_eq!((rows[1].state, rows[1].observed_version, rows[1].last_success_ms), (HostRowState::VersionIncompatible, Some(REMOTE_HOST_SCHEMA_VERSION + 1), Some(1_000)));
    assert!(!rows[1].state.is_fresh());
}

#[test]
#[rustfmt::skip]
fn schema_version_negotiation_rejects_incompatible_remote_peers() {
    assert_eq!(negotiate_remote_schema(1, 1), RemoteSchemaCompatibility::Current);
    assert!(RemoteSchemaCompatibility::Current.is_compatible());
    let older = RemoteSchemaCompatibility::OlderCompatible { found: 1, supported: 2 };
    assert_eq!(negotiate_remote_schema(1, 2), older);
    assert!(older.is_compatible());
    let newer = RemoteSchemaCompatibility::NewerIncompatible { found: 2, supported: 1 };
    assert_eq!(negotiate_remote_schema(2, 1), newer);
    assert!(!newer.is_compatible());
    let invalid = RemoteSchemaCompatibility::InvalidVersion { found: 0 };
    assert_eq!(negotiate_remote_schema(0, 1), invalid);
    assert!(!invalid.is_compatible());
    assert_eq!(negotiate_remote_schema(REMOTE_HOST_SCHEMA_VERSION + 1, REMOTE_HOST_SCHEMA_VERSION), RemoteSchemaCompatibility::NewerIncompatible { found: REMOTE_HOST_SCHEMA_VERSION + 1, supported: REMOTE_HOST_SCHEMA_VERSION });

    let host = id("host-a");
    let mut inventory = MultiHostInventory::new();
    inventory.register_host(RemoteHostConfig::new(host.clone(), endpoint())).expect("register");
    inventory.grant_consent(&host, 10).expect("consent");
    inventory.enable_host(&host, 20).expect("enable");
    inventory.record_host_key(&host, fingerprint(0x11), 30).expect("key");
    let key = fingerprint(0x11);
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &probe(&key, 1_000), None).expect("evaluate"), RemoteOutcome::Success);
    let mut incompatible = probe(&key, 2_000);
    incompatible.remote_schema_version = Some(2);
    assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &incompatible, None).expect("evaluate"), RemoteOutcome::VersionIncompatible);
    let rows = inventory.rows(2_000);
    assert_eq!(rows[1].state, HostRowState::VersionIncompatible);
    assert_ne!(rows[1].state, HostRowState::Stale);
    assert_ne!(rows[1].state, HostRowState::Offline);
}

#[test]
#[rustfmt::skip]
fn remote_process_identity_never_merges_with_local_same_pid() {
    let local = ProcessLiveKey::new(42, 7).expect("local key");
    let remote = RemoteProcessRef::new(id("host-a"), 42, 7).expect("remote ref");
    assert_eq!((remote.pid(), remote.start_token(), remote.host_id()), (42, 7, &id("host-a")));
    assert_eq!(remote.live_key(), local);
    assert_eq!(remote.stable_key(), "remote:host-a:pid:42:start:7");
    assert_eq!(local.stable_key(), "pid:42:start:7");
    assert_ne!(remote.stable_key(), local.stable_key());
    let other_host = RemoteProcessRef::new(id("host-b"), 42, 7).expect("other remote");
    assert_ne!(remote, other_host);
    assert_ne!(remote.stable_key(), other_host.stable_key());
    assert_eq!(RemoteProcessRef::new(id("host-a"), 0, 7), Err(RemoteHostError::InvalidProcessReference));
    assert_eq!(RemoteProcessRef::new(id("host-a"), 42, 0), Err(RemoteHostError::InvalidProcessReference));

    let encoded = serde_json::to_string(&remote).expect("encode ref");
    let decoded: RemoteProcessRef = serde_json::from_str(&encoded).expect("decode ref");
    assert_eq!(decoded, remote);
    assert!(encoded.contains("host-a"));

    let payload = 5_u32;
    let observed = RemoteObservation::observed(id("host-a"), 1_234, payload);
    assert!(observed.is_observed());
    assert_eq!((observed.outcome(), observed.payload(), observed.observed_at_ms(), observed.last_success_ms(), observed.host_id()), (RemoteOutcome::Success, Some(&payload), Some(1_234), None, &id("host-a")));
    let unavailable: RemoteObservation<u32> = RemoteObservation::unavailable(id("host-a"), RemoteOutcome::Offline, Some(900));
    assert!(!unavailable.is_observed());
    assert_eq!((unavailable.outcome(), unavailable.payload(), unavailable.observed_at_ms(), unavailable.last_success_ms()), (RemoteOutcome::Offline, None, None, Some(900)));
    let encoded = serde_json::to_string(&unavailable).expect("encode unavailable");
    assert!(!encoded.contains("\"payload\""));
    assert!(!encoded.contains("\"observed_at_ms\""));
    let decoded: RemoteObservation<u32> = serde_json::from_str(&encoded).expect("decode unavailable");
    assert_eq!(decoded, unavailable);
    let encoded = serde_json::to_string(&observed).expect("encode observed");
    let decoded: RemoteObservation<u32> = serde_json::from_str(&encoded).expect("decode observed");
    assert_eq!(decoded, observed);
}

#[test]
#[rustfmt::skip]
fn inventory_rows_are_separate_deterministic_and_bounded() {
    let mut inventory = MultiHostInventory::new();
    for name in ["zeta", "alpha", "middle"] {
        let mut config = RemoteHostConfig::new(id(name), RemoteEndpoint::new(&format!("{name}.example"), 22, None).expect("endpoint"));
        config.stale_after_ms = 1_000;
        inventory.register_host(config).expect("register");
    }
    let first = inventory.rows(500);
    assert_eq!(first, inventory.rows(500));
    assert_eq!(first.len(), 4);
    assert!(first[0].identity.is_local());
    assert_eq!((first[0].state, first[0].identity.host_id()), (HostRowState::Local, LOCAL_HOST_ROW_ID));
    assert!(first[0].identity.remote_host_id().is_none());
    let order: Vec<&str> = first[1..].iter().map(|row| row.identity.host_id()).collect();
    assert_eq!(order, vec!["alpha", "middle", "zeta"]);
    assert!(first[1..].iter().all(|row| row.identity.remote_host_id().is_some()));
    assert!(first[1..].iter().all(|row| row.state == HostRowState::Disabled && row.last_success_ms.is_none()));
    assert_eq!(inventory.register_host(RemoteHostConfig::new(id("alpha"), endpoint())), Err(RemoteHostError::DuplicateHostId));

    let mut full = MultiHostInventory::new();
    for index in 0..MAX_REMOTE_HOSTS {
        let host_id = RemoteHostId::new(format!("node-{index:02}")).expect("host id");
        full.register_host(RemoteHostConfig::new(host_id, endpoint())).expect("register within capacity");
    }
    assert_eq!(full.host_count(), MAX_REMOTE_HOSTS);
    assert_eq!(full.rows(0).len(), MAX_REMOTE_HOSTS + 1);
    assert_eq!(full.register_host(RemoteHostConfig::new(RemoteHostId::new("node-overflow").expect("host id"), endpoint())), Err(RemoteHostError::HostCapacityExceeded { maximum: MAX_REMOTE_HOSTS }));

    let summary = RemoteCapabilitySummary::new(REMOTE_HOST_SCHEMA_VERSION, [RemoteCommand::DiagnosticsHealth, RemoteCommand::Snapshot, RemoteCommand::Snapshot, RemoteCommand::ProcessList]);
    assert_eq!((summary.schema_version(), summary.command_count()), (Some(1), 3));
    assert_eq!(summary.commands().to_vec(), vec![RemoteCommand::Snapshot, RemoteCommand::ProcessList, RemoteCommand::DiagnosticsHealth]);
    assert!(summary.supports(RemoteCommand::ProcessList));
    assert!(!summary.supports(RemoteCommand::ServiceList));
    assert_eq!(round_trip(&summary), summary);
    assert_eq!(summary.normalized(), summary);
    let mut commands = vec!["snapshot"; 40];
    commands.push("diagnostics_health");
    let decoded: RemoteCapabilitySummary = serde_json::from_value(serde_json::json!({ "schema_version": 2, "commands": commands })).expect("bounded capabilities");
    assert_eq!(decoded.schema_version(), Some(2));
    assert!(decoded.command_count() <= RemoteCommand::ALL.len());
    assert_eq!(decoded.commands().to_vec(), vec![RemoteCommand::Snapshot]);
}

#[test]
#[rustfmt::skip]
fn credential_handle_never_serializes_and_audit_is_redacted_bounded() {
    let handle = CredentialHandle::new(SECRET_HANDLE).expect("valid handle");
    let debug = format!("{handle:?}");
    assert!(!debug.contains(SECRET_HANDLE));
    assert!(debug.contains("redacted"));
    assert_eq!(CredentialHandle::new(""), Err(RemoteHostError::InvalidCredentialHandle));
    assert_eq!(CredentialHandle::new("has space"), Err(RemoteHostError::InvalidCredentialHandle));
    assert_eq!(CredentialHandle::new("h".repeat(MAX_REMOTE_CREDENTIAL_HANDLE_CHARS + 1)), Err(RemoteHostError::InvalidCredentialHandle));

    let host = id("host-a");
    let key = fingerprint(0x11);
    let mut config = RemoteHostConfig::new(host.clone(), endpoint());
    config.credential = Some(handle.clone());
    config.record_host_key(key.clone(), 10);
    config.grant_consent(20);
    config.enable(30).expect("enable");
    assert!(!format!("{config:?}").contains(SECRET_HANDLE));
    let serialized = serde_json::to_string(&config).expect("serialize config");
    assert!(!serialized.contains(SECRET_HANDLE));
    assert!(!serialized.contains("credential"));
    let restored: RemoteHostConfig = serde_json::from_str(&serialized).expect("restore config");
    assert!(restored.credential.is_none());
    let mut expected = config;
    expected.credential = None;
    assert_eq!(restored, expected);

    let mut inventory = MultiHostInventory::new();
    inventory.register_host(RemoteHostConfig { credential: Some(handle), ..RemoteHostConfig::new(host.clone(), endpoint()) }).expect("register");
    inventory.grant_consent(&host, 10).expect("consent");
    inventory.enable_host(&host, 20).expect("enable");
    inventory.record_host_key(&host, key.clone(), 30).expect("key");
    let mut p = probe(&key, 1_000);
    for now in 1_000..=1_300 {
        p.now_ms = now;
        assert_eq!(inventory.evaluate_host(&host, RemoteCommand::Snapshot, &p, None).expect("evaluate"), RemoteOutcome::Success);
    }
    let rows_json = serde_json::to_string(&inventory.rows(1_300)).expect("rows json");
    let audit_json = serde_json::to_string(inventory.audit()).expect("audit json");
    assert!(!rows_json.contains(SECRET_HANDLE));
    assert!(!audit_json.contains(SECRET_HANDLE));
    assert!(!rows_json.contains("credential"));
    assert!(!audit_json.contains("credential"));

    let audit = inventory.audit();
    assert_eq!((audit.capacity(), audit.len()), (MAX_REMOTE_AUDIT_ENTRIES, MAX_REMOTE_AUDIT_ENTRIES));
    let entries = audit.entries();
    let oldest = entries.first().expect("oldest");
    let newest = entries.last().expect("newest");
    assert_eq!(oldest.recorded_at_ms, 1_000 + 301 - MAX_REMOTE_AUDIT_ENTRIES as u64);
    assert_eq!((newest.recorded_at_ms, newest.host_id.clone(), newest.command, newest.outcome, newest.result_size_bytes), (1_300, host.clone(), RemoteCommand::Snapshot, RemoteOutcome::Success, Some(64)));
    assert_eq!(&round_trip(audit), audit);

    assert_eq!(RemoteAuditLog::new(0).capacity(), 1);
    assert_eq!(RemoteAuditLog::new(usize::MAX).capacity(), MAX_REMOTE_AUDIT_ENTRIES);
    let mut small = RemoteAuditLog::new(2);
    for now in 0..5 {
        small.record(RemoteAuditEntry { recorded_at_ms: now, host_id: host.clone(), command: RemoteCommand::DiagnosticsHealth, outcome: RemoteOutcome::Offline, result_size_bytes: None });
    }
    assert_eq!(small.len(), 2);
    assert_eq!((small.entries()[0].recorded_at_ms, small.entries()[1].recorded_at_ms), (3, 4));
    let restored: RemoteAuditLog = serde_json::from_str(&serde_json::to_string(&small).expect("encode")).expect("decode");
    assert_eq!(restored, small);
    assert_eq!(restored.capacity(), 2);
}

#[test]
#[rustfmt::skip]
fn retry_policy_is_bounded_without_storm() {
    let default = RemoteRetryPolicy::default();
    assert_eq!(default.validate(), Ok(()));
    assert_eq!((default.max_retries, default.max_attempts()), (DEFAULT_REMOTE_RETRIES, DEFAULT_REMOTE_RETRIES + 1));
    assert_eq!(default.plan_retry(RemoteOutcome::Offline, 0), Some(RemoteRetryStep { retry_index: 0, delay_ms: DEFAULT_REMOTE_BACKOFF_MS }));
    assert_eq!(default.plan_retry(RemoteOutcome::Timeout, 1), Some(RemoteRetryStep { retry_index: 1, delay_ms: DEFAULT_REMOTE_BACKOFF_MS * 2 }));
    assert_eq!(default.plan_retry(RemoteOutcome::Offline, 2), None);
    assert_eq!(default.plan_retry(RemoteOutcome::Offline, u8::MAX), None);
    for outcome in RemoteOutcome::ALL {
        if !matches!(outcome, RemoteOutcome::Offline | RemoteOutcome::Timeout) {
            assert_eq!(default.plan_retry(outcome, 0), None, "{outcome:?}");
        }
    }
    let capped = RemoteRetryPolicy { max_retries: 3, base_backoff_ms: 1_000, max_backoff_ms: 1_500 };
    assert_eq!(capped.validate(), Ok(()));
    assert_eq!(capped.max_attempts(), 4);
    assert_eq!((capped.retry_delay_ms(0), capped.retry_delay_ms(1), capped.retry_delay_ms(2), capped.retry_delay_ms(3)), (Some(1_000), Some(1_500), Some(1_500), None));
    let ceiling = RemoteRetryPolicy { max_retries: MAX_REMOTE_RETRIES, base_backoff_ms: MAX_REMOTE_BACKOFF_MS, max_backoff_ms: MAX_REMOTE_BACKOFF_MS };
    assert_eq!(ceiling.validate(), Ok(()));
    for retries in 0..MAX_REMOTE_RETRIES {
        assert!(ceiling.retry_delay_ms(retries).expect("bounded delay") <= MAX_REMOTE_BACKOFF_MS);
    }
    let invalid = RemoteRetryPolicy { max_retries: MAX_REMOTE_RETRIES + 1, base_backoff_ms: DEFAULT_REMOTE_BACKOFF_MS, max_backoff_ms: DEFAULT_REMOTE_MAX_BACKOFF_MS };
    assert_eq!(invalid.validate(), Err(RemoteHostError::InvalidRetryPolicy));
    assert_eq!(invalid.retry_delay_ms(0), None);
    assert_eq!(invalid.plan_retry(RemoteOutcome::Timeout, 0), None);
}

#[test]
#[rustfmt::skip]
fn serde_round_trips_and_typed_errors_preserve_contract() {
    let host = id("host-a");
    assert_eq!(round_trip(&host), host);
    assert!(serde_json::from_str::<RemoteHostId>("\"local\"").is_err());
    assert!(serde_json::from_str::<RemoteHostId>("\"UPPER\"").is_err());
    let endpoint = endpoint();
    assert_eq!(round_trip(&endpoint), endpoint);
    let no_user = RemoteEndpoint::new("192.0.2.10", 2222, None).expect("endpoint");
    assert_eq!(round_trip(&no_user), no_user);
    assert!(serde_json::from_str::<RemoteEndpoint>(r#"{"hostname":"bad host","port":22}"#).is_err());
    assert_eq!(round_trip(&RemoteTransport::SshReadOnly), RemoteTransport::SshReadOnly);
    let key = fingerprint(0x11);
    assert_eq!(round_trip(&key), key);
    let recorded = RecordedHostKey::new(key, 55);
    assert_eq!(round_trip(&recorded), recorded);
    assert!(serde_json::from_str::<HostKeyFingerprint>(r#"{"algorithm":"ed25519","digest_hex":"abc"}"#).is_err());

    let config = RemoteHostConfig::new(host.clone(), endpoint.clone());
    assert_eq!(round_trip(&config), config);
    let consent = RemoteConsentState::Granted { decided_at_ms: 77 };
    assert_eq!(round_trip(&consent), consent);
    assert_eq!(round_trip(&RemoteConsentState::NotRequested), RemoteConsentState::NotRequested);
    let event = RemoteConfigEvent::Removed { at_ms: 88 };
    assert_eq!(round_trip(&event), event);
    assert_eq!((event.stable_code(), consent.stable_code(), consent.decided_at_ms()), ("removed", "granted", Some(77)));
    assert_eq!(RemoteConsentState::NotRequested.decided_at_ms(), None);
    assert!(consent.is_granted());
    assert!(RemoteConsentState::Declined { decided_at_ms: 1 }.is_declined());

    for outcome in RemoteOutcome::ALL {
        assert_eq!(round_trip(&outcome), outcome);
    }
    for outcome in HostKeyVerificationOutcome::ALL {
        assert_eq!(round_trip(&outcome), outcome);
    }
    let states = [HostRowState::Local, HostRowState::Disabled, HostRowState::Fresh, HostRowState::Stale, HostRowState::Offline, HostRowState::AuthFailed, HostRowState::HostKeyMismatch, HostRowState::HostKeyUnknown, HostRowState::VersionIncompatible, HostRowState::Timeout, HostRowState::OverLimit, HostRowState::Denied];
    for state in states {
        assert_eq!(round_trip(&state), state);
    }
    let local = HostInventoryRow { identity: HostInventoryIdentity::Local, state: HostRowState::Local, last_success_ms: None, observed_version: None, capabilities: RemoteCapabilitySummary::default() };
    assert_eq!(round_trip(&local), local);
    let remote = HostInventoryRow { identity: HostInventoryIdentity::Remote { host_id: host, endpoint }, state: HostRowState::VersionIncompatible, last_success_ms: Some(1_234), observed_version: Some(2), capabilities: RemoteCapabilitySummary::new(2, [RemoteCommand::Snapshot]) };
    assert_eq!(round_trip(&remote), remote);

    for error in [
        RemoteHostError::CommandNotAllowed,
        RemoteHostError::HostKeyMismatch,
        RemoteHostError::HostKeyUnknown,
        RemoteHostError::RequestTimeoutOutOfRange { value_ms: 0, minimum_ms: 1, maximum_ms: 120_000 },
        RemoteHostError::HostCapacityExceeded { maximum: MAX_REMOTE_HOSTS },
        RemoteHostError::ParameterPayloadTooLarge { max_bytes: MAX_REMOTE_PARAMS_BYTES },
    ] {
        assert_eq!(round_trip(&error), error);
        assert!(!error.to_string().is_empty());
        let _: &dyn std::error::Error = &error;
    }
}
