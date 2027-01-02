//! Behavioral tests for the OPS-0908 CLI machine-readable JSON contract.

use serde_json::{Value, json};
use taskforest_contract::PlatformAxis;

use super::*;

const ALL_ERROR_KINDS: [CliJsonErrorKind; 9] = [
    CliJsonErrorKind::PermissionDenied,
    CliJsonErrorKind::Unsupported,
    CliJsonErrorKind::Usage,
    CliJsonErrorKind::NotFound,
    CliJsonErrorKind::InvalidInput,
    CliJsonErrorKind::Conflict,
    CliJsonErrorKind::ProviderUnavailable,
    CliJsonErrorKind::Io,
    CliJsonErrorKind::Internal,
];

fn error_for(kind: CliJsonErrorKind) -> CliJsonError {
    CliJsonError::new(kind, "command failed")
}

fn failed_member(member: &str, kind: CliJsonErrorKind) -> CliJsonFailedMember {
    CliJsonFailedMember::new(member, error_for(kind))
}

#[test]
fn schema_identity_and_exit_codes_are_stable() {
    assert_eq!(CLI_JSON_SCHEMA_VERSION, 2);
    assert_eq!(CLI_JSON_MIN_COMPATIBLE_SCHEMA_VERSION, 1);
    assert_eq!(CLI_JSON_SCHEMA_ID, "taskforest.cli.v2");
    assert_eq!(CLI_EXIT_SUCCESS, 0);
    assert_eq!(CLI_EXIT_PARTIAL, 1);
    assert_eq!(CLI_EXIT_FAILURE, 2);
    assert_eq!(CLI_EXIT_PERMISSION, 3);
    assert_eq!(CLI_EXIT_UNSUPPORTED, 4);
    assert_eq!(CLI_EXIT_USAGE, 5);
    assert_eq!(CliJsonStatus::Success.stable_code(), "success");
    assert_eq!(CliJsonStatus::Partial.stable_code(), "partial");
    assert_eq!(CliJsonStatus::Failure.stable_code(), "failure");
    assert_eq!(
        CliJsonErrorKind::PermissionDenied.exit_code(),
        CLI_EXIT_PERMISSION
    );
    assert_eq!(
        CliJsonErrorKind::Unsupported.exit_code(),
        CLI_EXIT_UNSUPPORTED
    );
    assert_eq!(CliJsonErrorKind::Usage.exit_code(), CLI_EXIT_USAGE);
    for kind in [
        CliJsonErrorKind::NotFound,
        CliJsonErrorKind::InvalidInput,
        CliJsonErrorKind::Conflict,
        CliJsonErrorKind::ProviderUnavailable,
        CliJsonErrorKind::Io,
        CliJsonErrorKind::Internal,
    ] {
        assert_eq!(kind.exit_code(), CLI_EXIT_FAILURE, "{}", kind.stable_code());
        assert_eq!(error_for(kind).code(), kind.stable_code());
    }
}

#[test]
fn success_envelope_serializes_golden_shape_and_field_order() {
    let envelope = CliJsonEnvelope::success("status", json!({"cpu": 12.5}));
    assert_eq!(
        envelope.redaction_policy,
        CliJsonRedactionMarker::DefaultExcludesSensitive
    );
    assert!(envelope.validate().is_ok());
    assert_eq!(envelope.exit_code(), CLI_EXIT_SUCCESS);
    let encoded = envelope.to_json_string().expect("encode success envelope");
    assert_eq!(
        encoded,
        r#"{"schema_version":2,"command":"status","status":"success","payload":{"cpu":12.5},"redaction_policy":"default_excludes_sensitive"}"#
    );
    let pretty = envelope
        .to_json_string_pretty()
        .expect("encode pretty success envelope");
    assert!(pretty.contains("\n  \"schema_version\": 2,"));
}

#[test]
fn failure_envelope_golden_shape_and_exit_code_mapping() {
    let envelope = CliJsonEnvelope::<Value>::failure("run", error_for(CliJsonErrorKind::Usage));
    assert!(envelope.validate().is_ok());
    assert_eq!(envelope.exit_code(), CLI_EXIT_USAGE);
    let encoded = envelope.to_json_string().expect("encode failure envelope");
    assert_eq!(
        encoded,
        r#"{"schema_version":2,"command":"run","status":"failure","error":{"code":"usage","kind":"usage","message":"command failed","retryable":false},"redaction_policy":"default_excludes_sensitive"}"#
    );
    assert!(!encoded.contains("\"details\""));

    let expected_codes = [
        (CliJsonErrorKind::PermissionDenied, CLI_EXIT_PERMISSION),
        (CliJsonErrorKind::Unsupported, CLI_EXIT_UNSUPPORTED),
        (CliJsonErrorKind::Usage, CLI_EXIT_USAGE),
        (CliJsonErrorKind::NotFound, CLI_EXIT_FAILURE),
        (CliJsonErrorKind::InvalidInput, CLI_EXIT_FAILURE),
        (CliJsonErrorKind::Conflict, CLI_EXIT_FAILURE),
        (CliJsonErrorKind::ProviderUnavailable, CLI_EXIT_FAILURE),
        (CliJsonErrorKind::Io, CLI_EXIT_FAILURE),
        (CliJsonErrorKind::Internal, CLI_EXIT_FAILURE),
    ];
    assert_eq!(expected_codes.len(), ALL_ERROR_KINDS.len());
    for (kind, expected_exit) in expected_codes {
        assert!(ALL_ERROR_KINDS.contains(&kind));
        let failure = CliJsonEnvelope::<Value>::failure("run", error_for(kind));
        assert_eq!(failure.exit_code(), expected_exit, "{}", kind.stable_code());
    }

    let mut untyped = CliJsonEnvelope::<Value>::new("run", CliJsonStatus::Failure);
    assert_eq!(untyped.exit_code(), CLI_EXIT_FAILURE);
    untyped.command = "retry".to_owned();
    assert_eq!(untyped.command, "retry");
}

#[test]
fn partial_envelope_requires_member_ledger() {
    let partial = CliJsonPartial::from_failed_members(
        3,
        vec![
            failed_member("disk_1", CliJsonErrorKind::Io),
            failed_member("disk_2", CliJsonErrorKind::PermissionDenied),
        ],
    );
    assert_eq!(partial.total_members, 3);
    assert_eq!(partial.succeeded_members, 1);
    assert_eq!(partial.failed_members.len(), 2);

    let envelope = CliJsonEnvelope::partial("scan", json!({"ok": true}), partial);
    assert!(envelope.validate().is_ok());
    assert_eq!(envelope.exit_code(), CLI_EXIT_PARTIAL);
    let encoded = envelope.to_json_string().expect("encode partial envelope");
    assert_eq!(
        encoded,
        r#"{"schema_version":2,"command":"scan","status":"partial","payload":{"ok":true},"partial":{"total_members":3,"succeeded_members":1,"failed_members":[{"member":"disk_1","reason":{"code":"io","kind":"io","message":"command failed","retryable":false}},{"member":"disk_2","reason":{"code":"permission_denied","kind":"permission_denied","message":"command failed","retryable":false}}]},"redaction_policy":"default_excludes_sensitive"}"#
    );

    let explicit = CliJsonPartial::new(2, 1, vec![failed_member("disk_0", CliJsonErrorKind::Io)]);
    assert!(
        CliJsonEnvelope::partial("scan", json!({}), explicit)
            .validate()
            .is_ok()
    );
}

#[test]
fn envelope_validation_rejects_inconsistent_states() {
    let empty_command = CliJsonEnvelope::<Value>::new("   ", CliJsonStatus::Success);
    assert_eq!(
        empty_command.validate(),
        Err(CliJsonValidationError::EmptyCommand)
    );

    let missing_payload = CliJsonEnvelope::<Value>::new("status", CliJsonStatus::Success);
    assert_eq!(
        missing_payload.validate(),
        Err(CliJsonValidationError::MissingPayload)
    );
    assert_eq!(
        missing_payload.to_json_string(),
        Err(CliJsonContractError::InvalidEnvelope(
            CliJsonValidationError::MissingPayload
        ))
    );
    assert_eq!(
        missing_payload.to_json_string_pretty(),
        Err(CliJsonContractError::InvalidEnvelope(
            CliJsonValidationError::MissingPayload
        ))
    );

    let mut unexpected_error = CliJsonEnvelope::success("status", json!({"ok": true}));
    unexpected_error.error = Some(error_for(CliJsonErrorKind::Internal));
    assert_eq!(
        unexpected_error.validate(),
        Err(CliJsonValidationError::UnexpectedError)
    );

    let mut unexpected_partial = CliJsonEnvelope::success("status", json!({"ok": true}));
    unexpected_partial.partial = Some(CliJsonPartial::new(
        1,
        0,
        vec![failed_member("x", CliJsonErrorKind::Io)],
    ));
    assert_eq!(
        unexpected_partial.validate(),
        Err(CliJsonValidationError::UnexpectedPartial)
    );

    let mut failure_with_payload =
        CliJsonEnvelope::<Value>::failure("run", error_for(CliJsonErrorKind::Usage));
    failure_with_payload.payload = Some(json!({"must": "not exist"}));
    assert_eq!(
        failure_with_payload.validate(),
        Err(CliJsonValidationError::UnexpectedPayload)
    );

    let mut failure_with_partial =
        CliJsonEnvelope::<Value>::failure("run", error_for(CliJsonErrorKind::Usage));
    failure_with_partial.partial = Some(CliJsonPartial::new(
        1,
        0,
        vec![failed_member("x", CliJsonErrorKind::Io)],
    ));
    assert_eq!(
        failure_with_partial.validate(),
        Err(CliJsonValidationError::UnexpectedPartial)
    );

    let mut missing_error = CliJsonEnvelope::<Value>::new("run", CliJsonStatus::Failure);
    assert_eq!(
        missing_error.validate(),
        Err(CliJsonValidationError::MissingError)
    );
    missing_error.payload = Some(json!({}));
    assert_eq!(
        missing_error.validate(),
        Err(CliJsonValidationError::UnexpectedPayload)
    );

    let mismatched_error: CliJsonError = serde_json::from_value(json!({
        "code": "wrong_code",
        "kind": "usage",
        "message": "bad",
        "retryable": false
    }))
    .expect("deserialize mismatched error");
    let bad_code_envelope = CliJsonEnvelope::<Value>::failure("run", mismatched_error);
    assert_eq!(
        bad_code_envelope.validate(),
        Err(CliJsonValidationError::InvalidErrorCode {
            expected: "usage".to_owned(),
            found: "wrong_code".to_owned(),
        })
    );

    let mut partial_without_ledger = CliJsonEnvelope::success("scan", json!({}));
    partial_without_ledger.status = CliJsonStatus::Partial;
    assert_eq!(
        partial_without_ledger.validate(),
        Err(CliJsonValidationError::InvalidPartial)
    );

    let mut partial_without_payload = CliJsonEnvelope::<Value>::new("scan", CliJsonStatus::Partial);
    partial_without_payload.partial = Some(CliJsonPartial::new(
        2,
        1,
        vec![failed_member("disk_0", CliJsonErrorKind::Io)],
    ));
    assert_eq!(
        partial_without_payload.validate(),
        Err(CliJsonValidationError::MissingPayload)
    );

    let invalid_partials = [
        CliJsonPartial::new(2, 2, Vec::new()),
        CliJsonPartial::new(0, 0, Vec::new()),
        CliJsonPartial::from_failed_members(0, vec![failed_member("x", CliJsonErrorKind::Io)]),
        CliJsonPartial::new(3, 1, vec![failed_member("x", CliJsonErrorKind::Io)]),
        CliJsonPartial::new(2, 1, Vec::new()),
    ];
    for partial in invalid_partials {
        let envelope = CliJsonEnvelope::partial("scan", json!({}), partial);
        assert_eq!(
            envelope.validate(),
            Err(CliJsonValidationError::InvalidPartial)
        );
    }

    assert_eq!(
        CliJsonValidationError::MissingPayload.to_string(),
        "success or partial status requires payload"
    );
    assert!(
        CliJsonValidationError::EmptyCommand
            .to_string()
            .contains("empty")
    );
}

#[test]
fn unknown_future_fields_are_ignored_and_round_trip() {
    let json_text = r#"{"schema_version":2,"command":"status","status":"success","payload":{"ok":true},"future_object":{"unknown":true},"future_list":[1,2,3],"redaction_policy":"default_excludes_sensitive"}"#;
    let parsed: CliJsonParseResult<Value> =
        parse_cli_json(json_text).expect("future fields are ignored");
    assert_eq!(parsed.compatibility, CliJsonSchemaCompatibility::Current);
    assert!(parsed.compatibility.is_compatible());
    assert_eq!(parsed.compatibility.warning(), None);
    assert!(parsed.envelope.warnings.is_empty());
    assert_eq!(
        parsed.envelope,
        CliJsonEnvelope::success("status", json!({"ok": true}))
    );

    let encoded = parsed.envelope.to_json_string().expect("encode envelope");
    let reencoded: CliJsonParseResult<Value> = parse_cli_json(&encoded).expect("round trip parses");
    assert_eq!(reencoded.envelope, parsed.envelope);
    let pretty = parsed
        .envelope
        .to_json_string_pretty()
        .expect("encode pretty envelope");
    let reparsed: CliJsonParseResult<Value> =
        parse_cli_json(&pretty).expect("pretty round trip parses");
    assert_eq!(reparsed.envelope, parsed.envelope);
}

#[test]
fn older_compatible_schema_gets_warning_and_newer_is_rejected() {
    let older_json = r#"{"schema_version":1,"command":"status","status":"success","payload":{"ok":true},"warnings":[{"code":"existing","message":"kept"}]}"#;
    let parsed: CliJsonParseResult<Value> =
        parse_cli_json(older_json).expect("older schema parses");
    assert_eq!(
        parsed.compatibility,
        CliJsonSchemaCompatibility::OlderCompatible {
            found: 1,
            supported: 2
        }
    );
    assert!(parsed.compatibility.is_compatible());
    assert_eq!(parsed.envelope.schema_version, 1);
    assert_eq!(parsed.envelope.warnings.len(), 2);
    assert_eq!(parsed.envelope.warnings[0].code, "existing");
    assert_eq!(parsed.envelope.warnings[1].code, "schema_older_compatible");
    assert!(
        parsed.envelope.warnings[1]
            .message
            .contains("schema version 1 is older than 2")
    );
    assert_eq!(
        parsed.envelope.redaction_policy,
        CliJsonRedactionMarker::DefaultExcludesSensitive
    );

    let newer_json =
        r#"{"schema_version":3,"command":"status","status":"success","payload":{"ok":true}}"#;
    assert_eq!(
        parse_cli_json::<Value>(newer_json),
        Err(CliJsonContractError::IncompatibleSchema {
            found: 3,
            supported: 2
        })
    );
    assert!(
        CliJsonContractError::IncompatibleSchema {
            found: 3,
            supported: 2
        }
        .to_string()
        .contains("newer than supported version 2")
    );

    assert_eq!(
        negotiate_cli_json_schema(2, 2),
        CliJsonSchemaCompatibility::Current
    );
    assert_eq!(
        negotiate_cli_json_schema(1, 2),
        CliJsonSchemaCompatibility::OlderCompatible {
            found: 1,
            supported: 2
        }
    );
    assert_eq!(
        negotiate_cli_json_schema(4, 2),
        CliJsonSchemaCompatibility::NewerIncompatible {
            found: 4,
            supported: 2
        }
    );
    assert_eq!(
        negotiate_cli_json_schema(0, 2),
        CliJsonSchemaCompatibility::InvalidVersion { found: 0 }
    );
    assert!(!negotiate_cli_json_schema(4, 2).is_compatible());
    assert!(!negotiate_cli_json_schema(0, 2).is_compatible());
}

#[test]
fn parse_rejects_missing_malformed_or_invalid_envelopes() {
    for malformed in [
        "{}",
        r#"{"schema_version":0,"command":"x","status":"success"}"#,
        r#"{"schema_version":"2","command":"x","status":"success"}"#,
        r#"{"schema_version":2.5,"command":"x","status":"success"}"#,
    ] {
        assert_eq!(
            parse_cli_json::<Value>(malformed),
            Err(CliJsonContractError::InvalidSchemaVersion(0)),
            "{malformed}"
        );
    }

    assert!(matches!(
        parse_cli_json::<Value>("not json"),
        Err(CliJsonContractError::Decode(_))
    ));
    assert!(matches!(
        parse_cli_json::<Value>(r#"{"schema_version":2}"#),
        Err(CliJsonContractError::Decode(_))
    ));

    let missing_payload = r#"{"schema_version":2,"command":"status","status":"success","redaction_policy":"default_excludes_sensitive"}"#;
    assert_eq!(
        parse_cli_json::<Value>(missing_payload),
        Err(CliJsonContractError::InvalidEnvelope(
            CliJsonValidationError::MissingPayload
        ))
    );

    let empty_command = r#"{"schema_version":2,"command":" ","status":"success","payload":{}}"#;
    assert_eq!(
        parse_cli_json::<Value>(empty_command),
        Err(CliJsonContractError::InvalidEnvelope(
            CliJsonValidationError::EmptyCommand
        ))
    );

    let typed_error: CliJsonError = serde_json::from_value(json!({
        "code": "io",
        "kind": "io",
        "message": "disk error",
        "retryable": true,
        "details": {"exit_code": "5"}
    }))
    .expect("deserialize error");
    assert!(typed_error.retryable());
    assert_eq!(typed_error.kind(), CliJsonErrorKind::Io);
    assert_eq!(typed_error.code(), "io");
    assert_eq!(
        typed_error.details().get("exit_code").map(String::as_str),
        Some("5")
    );
}

#[test]
fn error_detail_drops_sensitive_keys_and_redacts_values() {
    let error = CliJsonError::new(CliJsonErrorKind::Io, "read failed")
        .with_retryable(true)
        .with_detail("exit_code", "5")
        .with_detail("target", "/var/lib/private.db")
        .with_detail("path", "/etc/shadow")
        .with_detail("access_token", "top-secret-token")
        .with_detail("user", "alice")
        .with_detail("hostname", "workstation")
        .with_detail("mac", "aa:bb:cc:dd:ee:ff")
        .with_detail("ssid", "home-wifi")
        .with_detail("argv", "--secret");
    assert!(error.retryable());
    assert_eq!(error.kind(), CliJsonErrorKind::Io);
    assert_eq!(error.details().len(), 2);
    assert_eq!(
        error.details().get("exit_code").map(String::as_str),
        Some("5")
    );
    assert_eq!(
        error.details().get("target").map(String::as_str),
        Some("<redacted-path>")
    );
    for forbidden in [
        "path",
        "access_token",
        "user",
        "hostname",
        "mac",
        "ssid",
        "argv",
    ] {
        assert!(!error.details().contains_key(forbidden), "kept {forbidden}");
    }

    let envelope = CliJsonEnvelope::<Value>::failure("read", error);
    let encoded = envelope.to_json_string().expect("encode envelope");
    for secret in [
        "/var/lib/private.db",
        "/etc/shadow",
        "top-secret-token",
        "alice",
        "workstation",
        "aa:bb:cc:dd:ee:ff",
        "home-wifi",
        "--secret",
    ] {
        assert!(!encoded.contains(secret), "leaked {secret}");
    }
    assert!(encoded.contains(r#""details":{"exit_code":"5","target":"<redacted-path>"}"#));
    assert!(encoded.contains(r#""retryable":true"#));
}

#[test]
fn error_message_sanitizes_paths_ips_mac_and_secrets() {
    let error = CliJsonError::new(
        CliJsonErrorKind::Io,
        "cannot open /home/<user>/secret.txt from 192.168.1.50 via aa:bb:cc:dd:ee:ff",
    );
    assert!(!error.message().contains("/home/<user>"));
    assert!(!error.message().contains("alice"));
    assert!(!error.message().contains("192.168.1.50"));
    assert!(!error.message().contains("aa:bb:cc:dd:ee:ff"));
    assert!(error.message().contains("<redacted-path>"));
    assert!(error.message().contains("<redacted-ipv4>"));
    assert!(error.message().contains("<redacted-mac>"));

    let bearer_secret = ["top", "secret", "123"].concat();
    let bearer = CliJsonError::new(
        CliJsonErrorKind::PermissionDenied,
        format!("Authorization: Bearer {bearer_secret}"),
    );
    assert!(!bearer.message().contains(&bearer_secret));
    assert!(bearer.message().contains("<redacted-secret>"));

    let labelled = CliJsonError::new(
        CliJsonErrorKind::InvalidInput,
        "token=abc123 password:hunter2 user=alice host=workstation",
    );
    for secret in ["abc123", "hunter2", "alice", "workstation"] {
        assert!(!labelled.message().contains(secret), "leaked {secret}");
    }
    assert!(labelled.message().contains("<redacted>"));

    let plain = CliJsonError::new(CliJsonErrorKind::Usage, "status=ok plain text");
    assert_eq!(plain.message(), "status=ok plain text");
}

#[test]
fn warnings_are_sanitized_and_redaction_policy_defaults_exclude_sensitive() {
    let warning = CliJsonWarning::new("note", "config at /home/<user>/config.toml ignored");
    assert_eq!(warning.code, "note");
    assert!(!warning.message.contains("alice"));
    assert!(warning.message.contains("<redacted-path>"));

    let envelope = CliJsonEnvelope::success("status", json!({"ok": true})).with_warning(warning);
    let encoded = envelope.to_json_string().expect("encode envelope");
    assert_eq!(
        encoded,
        r#"{"schema_version":2,"command":"status","status":"success","payload":{"ok":true},"warnings":[{"code":"note","message":"config at <redacted-path> ignored"}],"redaction_policy":"default_excludes_sensitive"}"#
    );

    let policy = CliJsonRedactionPolicy::default();
    assert_eq!(policy, CliJsonRedactionPolicy::default_excludes_sensitive());
    assert_eq!(
        policy.marker(),
        CliJsonRedactionMarker::DefaultExcludesSensitive
    );
    assert_eq!(policy.marker().stable_code(), CLI_JSON_REDACTION_POLICY_ID);
    assert_eq!(CLI_JSON_REDACTION_POLICY_ID, "default_excludes_sensitive");
    assert!(policy.is_sensitive_detail_key("Authorization"));
    assert!(policy.is_sensitive_detail_key("access-token"));
    assert!(policy.is_sensitive_detail_key("user_path"));
    assert!(!policy.is_sensitive_detail_key("exit_code"));
    assert!(!policy.is_sensitive_detail_key("target"));
    assert_eq!(policy.sanitize_text("plain text"), "plain text");
}

#[test]
fn capability_discovery_is_versioned_and_lists_commands() {
    let discovery = CliCapabilityDiscovery::built_in();
    assert_eq!(discovery.schema_id, CLI_JSON_SCHEMA_ID);
    assert_eq!(discovery.schema_version, CLI_JSON_SCHEMA_VERSION);
    assert_eq!(
        discovery.schema_versions,
        vec![
            CLI_JSON_MIN_COMPATIBLE_SCHEMA_VERSION,
            CLI_JSON_SCHEMA_VERSION
        ]
    );
    let commands = discovery
        .commands
        .iter()
        .map(|command| command.command.as_str())
        .collect::<Vec<_>>();
    assert_eq!(commands, vec!["capabilities", "diagnostics", "export"]);
    assert_eq!(
        discovery.commands[0].capabilities,
        vec!["capability_discovery"]
    );
    assert_eq!(discovery.commands[0].schema_versions, vec![2]);
    assert_eq!(discovery.commands[1].schema_versions, vec![1]);
    assert_eq!(discovery.commands[2].schema_versions, vec![1]);
    for command in &discovery.commands {
        assert!(!command.capabilities.is_empty());
        assert_eq!(command.platform_support.len(), PlatformAxis::ALL.len());
        for support in &command.platform_support {
            assert_eq!(support.availability, CliPlatformAvailability::Available);
            assert!(support.platform_axis().is_some());
        }
    }

    let envelope = CliJsonEnvelope::success("capabilities", discovery);
    assert!(envelope.validate().is_ok());
    let encoded = envelope
        .to_json_string()
        .expect("encode capability discovery");
    assert!(encoded.contains(r#""schema_id":"taskforest.cli.v2""#));
    assert!(encoded.contains(r#""schema_versions":[1,2]"#));
    assert!(encoded.contains(r#""availability":"available""#));
    assert!(encoded.contains(r#""platform":"linux""#));
    let parsed: CliJsonParseResult<CliCapabilityDiscovery> =
        parse_cli_json(&encoded).expect("parse capability discovery");
    assert_eq!(
        parsed.envelope.payload,
        Some(CliCapabilityDiscovery::built_in())
    );
}

#[test]
fn platform_support_carries_each_availability_state() {
    let states = [
        (CliPlatformAvailability::Available, "available"),
        (CliPlatformAvailability::Partial, "partial"),
        (CliPlatformAvailability::Unsupported, "unsupported"),
        (
            CliPlatformAvailability::RequiresPermission,
            "requires_permission",
        ),
        (CliPlatformAvailability::ExternalBlocked, "external_blocked"),
    ];
    for (state, code) in states {
        assert_eq!(state.stable_code(), code);
        let support = CliPlatformSupport::new(PlatformAxis::Linux, state);
        assert_eq!(support.platform, "linux");
        assert_eq!(support.platform_axis(), Some(PlatformAxis::Linux));
    }

    let custom = CliCommandCapability::new(
        "probe",
        vec![2],
        vec![
            CliPlatformSupport::new(PlatformAxis::Windows, CliPlatformAvailability::Partial),
            CliPlatformSupport::new(
                PlatformAxis::Macos,
                CliPlatformAvailability::ExternalBlocked,
            ),
        ],
    )
    .with_capability("one")
    .with_capability("two");
    assert_eq!(custom.capabilities, vec!["one", "two"]);
    assert_eq!(custom.platform_support.len(), 2);
    assert_eq!(custom.schema_versions, vec![2]);

    let unknown = CliPlatformSupport {
        platform: "plan9".to_owned(),
        availability: CliPlatformAvailability::Unsupported,
    };
    assert_eq!(unknown.platform_axis(), None);
}

#[test]
fn machine_output_requires_explicit_json_opt_in() {
    let default = CliJsonOptIn::default();
    assert!(!default.is_json());
    assert_eq!(default.output_mode(), CliOutputMode::Human);
    assert_eq!(CliJsonOptIn::new(false).output_mode(), CliOutputMode::Human);
    let json = CliJsonOptIn::new(true);
    assert!(json.is_json());
    assert_eq!(json.output_mode(), CliOutputMode::Json);
}
