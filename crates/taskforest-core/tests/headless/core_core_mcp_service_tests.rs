//! test-intent: behavior
//!
//! Behavior tests for the local read-only MCP service contract (OPS-0910):
//! default-off consent, loopback/token lifecycle, read-only whitelist,
//! argument validation, typed failures, bounds, redaction, bounded audit,
//! stdio framing and schema versioning.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::*;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::history::HistoryMetric;
use crate::core::process::ProcessLiveKey;
use LoopbackEndpoint;
use LoopbackRequestHeaders;
use McpAuditOutcome;
use McpConfigError;
use McpConfigEvent;
use McpError;
use McpErrorDetail;
use McpFailureKind;
use McpMethod;
use McpRedactionPolicy;
use McpRequest;
use McpRequestContext;
use McpResponse;
use McpServiceConfig;
use McpTool;
use McpToolArguments;

const TOKEN: &str = "unit-test-session-token-0123456789abcdef";
const OTHER: &str = "unit-test-session-token-fedcba9876543210";
const PORT: u16 = 47_231;
const PW: &str = "hunter2";
const SECRET: &str = "supersecretvalue";
const IP: &str = "10.1.2.3";
const MAC: &str = "00:1A:2B:3C:4D:5E";
const HOST: &str = "host-alice-private";
const SK: &str = "sk-live-999";
const SENSITIVE: [&str; 8] = ["alice", PW, SECRET, IP, MAC, HOST, "secret-arg-value", SK];

const FIXTURES: &str = r#"snapshot|{}|"host_label":"<redacted-host>"|<redacted-secret>|<redacted-mac>|"memory_total_bytes":null|"cpu_usage_pct":42.5
process_list|{"limit":4,"name_filter":"secret-arg-value"}|"executable":"<redacted-path>"|"command_line":"<redacted-args>"|"owner":"<redacted-user>"
process_detail|{"pid":42,"start_token":7}|<redacted-path>|<redacted-args>|<redacted-user>|<redacted-ipv4>
history_query|{"metric":"cpu-usage-pct","limit":4}|"value":null|"value":12.5
service_list|{"limit":4}|"name":"nginx"|<redacted-secret>|<redacted-ipv4>
startup_list|{"limit":4}|"location":"<redacted-path>"
diagnostics_health|{}|<redacted-path>|<redacted-mac>
rule_status|{}|"status":"ok"|"rule_id":"rule-1""#;

type Obs = dyn McpObservationProvider;

fn tp(value: Value) -> ToolPayload {
    serde_json::from_value(value).expect("payload fixture")
}

fn req(method: &str, params: Value) -> McpRequest {
    let doc = json!({"jsonrpc": "2.0", "id": "req-1", "method": method, "params": params});
    McpRequest::decode_value(doc).expect("request fixture")
}

fn call(name: &str, args: Value) -> McpRequest {
    req("tools/call", json!({"name": name, "arguments": args}))
}

fn stdio() -> McpService {
    let mut s = McpService::new(McpServiceConfig::default()).expect("valid");
    s.grant_consent(10);
    assert_eq!(
        s.enable(20, None),
        Ok(McpConfigEvent::Enabled { at_ms: 20 })
    );
    s
}

fn loopback_config() -> McpServiceConfig {
    McpServiceConfig {
        transport: McpTransport::Loopback,
        loopback: Some(LoopbackEndpoint::new("127.0.0.1", PORT).expect("loopback")),
        ..McpServiceConfig::default()
    }
}

fn loopback() -> McpService {
    let mut s = McpService::new(loopback_config()).expect("valid");
    s.grant_consent(10);
    let t = SessionToken::new(TOKEN).expect("token");
    assert!(s.enable(20, Some(t)).is_ok());
    s
}

fn bearer(v: &str) -> String {
    format!("Bearer {v}")
}

fn hdrs<'a>(
    host: &'a str,
    origin: Option<&'a str>,
    auth: Option<&'a str>,
) -> LoopbackRequestHeaders<'a> {
    LoopbackRequestHeaders {
        host: Some(host),
        origin,
        authorization: auth,
    }
}

fn ctx(headers: LoopbackRequestHeaders<'_>) -> McpRequestContext<'_> {
    McpRequestContext {
        headers: Some(headers),
        ..McpRequestContext::default()
    }
}

fn at(elapsed_ms: u64, cancel_after_ms: Option<u64>) -> McpRequestContext<'static> {
    McpRequestContext {
        elapsed_ms,
        cancel_after_ms,
        ..McpRequestContext::default()
    }
}

fn handle(s: &mut McpService, r: &McpRequest, p: &Obs, now: u64) -> McpResponse {
    s.handle_request(r, &McpRequestContext::default(), p, now)
}

fn expect_error(resp: &McpResponse, kind: McpFailureKind, detail: Option<McpErrorDetail>) {
    assert!(resp.result.is_none());
    let e = resp.error.clone().expect("error");
    assert_eq!(
        (e.kind(), e.detail(), e.code),
        (kind, detail, kind.json_rpc_code())
    );
    assert_eq!(e.message, kind.message());
}

fn with(mut f: impl FnMut(&mut McpServiceConfig)) -> McpServiceConfig {
    let mut c = McpServiceConfig::default();
    f(&mut c);
    c
}

fn round<McpTool>(v: McpTool) -> McpTool
where
    McpTool: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let text = serde_json::to_string(&v).expect("encode");
    let back: McpTool = serde_json::from_str(&text).expect("decode");
    assert_eq!(back, v);
    back
}

fn tools_call(resp: McpResponse) -> ToolsCallResult {
    if let McpResult::ToolsCall(call) = resp.result.expect("result") {
        call
    } else {
        panic!("tools/call")
    }
}

fn observed(call: &ToolsCallResult) -> &ToolPayload {
    if let McpToolOutcome::Observed { payload } = &call.outcome {
        payload
    } else {
        panic!("observed")
    }
}

struct Sensitive;

impl McpObservationProvider for Sensitive {
    fn observe(&self, tool: McpTool, _: &McpToolArguments) -> McpProviderOutcome {
        let value = match tool {
            McpTool::Snapshot => {
                json!({"kind": "snapshot", "captured_at_ms": 1000, "cpu_usage_pct": 42.5, "memory_used_bytes": 1024, "load_average_1m": 0.75, "host_label": HOST, "note": format!("owner=alice key={SECRET} ip={IP} mac {MAC}")})
            }
            McpTool::ProcessList => {
                json!({"kind": "process_list", "captured_at_ms": 1000, "processes": [{"pid": 42, "start_token": 7, "name": "worker", "executable": "/home/<user>/bin/worker", "command_line": format!("worker --key={SECRET} --password={PW}"), "owner": "alice", "cpu_usage_pct": 12.5, "memory_bytes": 2048}], "truncated": false})
            }
            McpTool::ProcessDetail => {
                json!({"kind": "process_detail", "pid": 42, "start_token": 7, "name": "worker", "executable": "/home/<user>/bin/secret-arg-value", "command_line": format!("worker --password={PW} --token={SK}"), "owner": "alice", "cpu_usage_pct": 3.5, "note": format!("peer {IP}")})
            }
            McpTool::HistoryQuery => {
                json!({"kind": "history", "metric": "cpu-usage-pct", "points": [{"observed_at_ms": 1000, "value": 12.5}, {"observed_at_ms": 2000, "value": null}], "truncated": false})
            }
            McpTool::ServiceList => {
                json!({"kind": "service_list", "services": [{"name": "nginx", "state": "running", "load_state": "loaded", "pid": 101, "summary": format!("user=alice path=/home/<user>/conf peer {IP}")}], "truncated": false})
            }
            McpTool::StartupList => {
                json!({"kind": "startup_list", "entries": [{"name": "sync", "scope": "user", "source": "autostart", "location": "/home/<user>/autostart/sync.desktop", "enabled": true}], "truncated": false})
            }
            McpTool::DiagnosticsHealth => {
                json!({"kind": "diagnostics_health", "captured_at_ms": 1000, "score": 91, "grade": "good", "findings": [{"code": "thermal", "summary": format!("at /home/<user>/log mac {MAC}")}], "truncated": false})
            }
            McpTool::RuleStatus => {
                json!({"kind": "rule_status", "rules": [{"rule_id": "rule-1", "label": "cpu rule", "enabled": true, "status": "ok", "last_fired_at_ms": 500}], "truncated": false})
            }
        };
        McpProviderOutcome::Observed { payload: tp(value) }
    }
}

struct Unavailable;

impl McpObservationProvider for Unavailable {
    fn observe(&self, _: McpTool, _: &McpToolArguments) -> McpProviderOutcome {
        McpProviderOutcome::Unavailable {
            state: DiagnosticEvidenceState::PermissionDenied,
            reason: McpUnavailableReason::PermissionRequired,
        }
    }
}

struct Mismatch;

impl McpObservationProvider for Mismatch {
    fn observe(&self, _: McpTool, _: &McpToolArguments) -> McpProviderOutcome {
        McpProviderOutcome::Observed {
            payload: tp(json!({"kind": "snapshot"})),
        }
    }
}

struct Large;

impl McpObservationProvider for Large {
    fn observe(&self, _: McpTool, _: &McpToolArguments) -> McpProviderOutcome {
        let rows: Vec<Value> = (0..MAX_MCP_RESULT_ROWS)
            .map(|i| json!({"pid": 1000 + i as u32, "start_token": i + 1, "name": "worker"}))
            .collect();
        let v = json!({"kind": "process_list", "processes": rows, "truncated": false});
        McpProviderOutcome::Observed { payload: tp(v) }
    }
}

#[rustfmt::skip]
#[test]
fn default_off_requires_consent_and_disables_cleanly() {
    let config = McpServiceConfig::default();
    assert!(!config.enabled);
    assert_eq!(config.consent, McpConsentState::NotRequested);
    assert_eq!(config.transport, McpTransport::Stdio);
    assert_eq!(config.transport.stable_code(), "stdio");
    assert_eq!(config.loopback, None);
    assert_eq!(config.validate(), Ok(()));

    let mut s = McpService::new(config).expect("valid");
    assert!(!s.is_enabled());
    let st = s.status();
    assert_eq!((st.enabled, st.session_active, st.started_at_ms), (false, false, None));
    assert_eq!(st.active_requests, 0);
    assert_eq!(st.max_concurrent_requests, DEFAULT_MCP_CONCURRENT_REQUESTS);

    let r = call("snapshot", json!({}));
    expect_error(&handle(&mut s, &r, &Sensitive, 500), McpFailureKind::Disabled, None);
    let e = s.audit().entries().last().expect("audit");
    assert_eq!((e.recorded_at_ms, e.method, e.tool), (500, McpMethod::ToolsCall, Some(McpTool::Snapshot)));
    assert_eq!((e.outcome, e.result_size_bytes), (McpAuditOutcome::Disabled, 0));
    assert_eq!(e.argument_digest_sha256.len(), 64);

    assert_eq!(s.enable(100, None), Err(McpConfigError::ConsentRequired));
    assert!(!s.is_enabled());
    assert_eq!(s.grant_consent(110), McpConfigEvent::ConsentGranted { decided_at_ms: 110 });
    assert!(s.config().consent.is_granted());
    assert_eq!(s.config().consent.decided_at_ms(), Some(110));
    assert!(!s.is_enabled(), "consent alone must not enable");

    assert_eq!(s.enable(120, None), Ok(McpConfigEvent::Enabled { at_ms: 120 }));
    let st = s.status();
    assert!(s.is_enabled() && st.enabled && st.session_active);
    assert_eq!(st.started_at_ms, Some(120));
    let init = req("initialize", json!({}));
    assert_eq!(handle(&mut s, &init, &Sensitive, 130).error, None);

    assert_eq!(s.disable(140), McpConfigEvent::Disabled { at_ms: 140 });
    assert!(!s.is_enabled() && !s.status().session_active);
    assert_eq!(s.status().started_at_ms, None);
    expect_error(&handle(&mut s, &init, &Sensitive, 150), McpFailureKind::Disabled, None);

    assert_eq!(s.decline_consent(160), McpConfigEvent::ConsentDeclined { decided_at_ms: 160 });
    assert!(s.config().consent.is_declined());
    assert_eq!(s.enable(170, None), Err(McpConfigError::ConsentDeclined));
    s.grant_consent(180);
    assert!(s.enable(190, None).is_ok());
    s.decline_consent(200);
    assert!(!s.is_enabled());
}

#[rustfmt::skip]
#[test]
fn loopback_only_config_and_token_lifecycle() {
    let v4 = LoopbackEndpoint::new("127.0.0.1", 8080).expect("v4");
    assert_eq!((v4.host(), v4.port(), v4.is_ipv6()), ("127.0.0.1", 8080, false));
    let v6 = LoopbackEndpoint::new("  ::1 ", 8080).expect("v6");
    assert_eq!((v6.host(), v6.is_ipv6()), ("::1", true));
    for bad in ["0.0.0.0", "192.168.1.5", "127.0.0.2", "::", "fe80::1"] {
        assert_eq!(LoopbackEndpoint::new(bad, 8080), Err(McpConfigError::NonLoopbackAddress));
    }
    for bad in ["", "localhost", "127.0.0.1:8080"] {
        assert_eq!(LoopbackEndpoint::new(bad, 8080), Err(McpConfigError::InvalidLoopbackAddress));
    }
    assert_eq!(LoopbackEndpoint::new("127.0.0.1", 0), Err(McpConfigError::InvalidLoopbackPort));

    let mut cfg = loopback_config();
    cfg.loopback = None;
    assert_eq!(cfg.validate(), Err(McpConfigError::MissingLoopbackEndpoint));
    cfg.loopback = Some(LoopbackEndpoint::new("::1", PORT).expect("ep"));
    assert_eq!(cfg.validate(), Ok(()));
    let stdio_ep = McpServiceConfig { loopback: cfg.loopback.clone(), ..McpServiceConfig::default() };
    assert_eq!(stdio_ep.validate(), Err(McpConfigError::UnexpectedLoopbackEndpoint));

    for v in [0, MAX_MCP_REQUEST_TIMEOUT_MS + 1] {
        let e = with(|c| c.request_timeout_ms = v).validate().expect_err("timeout");
        assert!(matches!(e, McpConfigError::RequestTimeoutOutOfRange { .. }));
    }
    for v in [0, MAX_MCP_CONCURRENT_REQUESTS + 1] {
        let e = with(|c| c.max_concurrent_requests = v).validate().expect_err("conc");
        assert!(matches!(e, McpConfigError::ConcurrencyOutOfRange { .. }));
    }
    for v in [MIN_MCP_OUTPUT_BYTES - 1, MAX_MCP_OUTPUT_BYTES + 1] {
        let e = with(|c| c.max_output_bytes = v).validate().expect_err("output");
        assert!(matches!(e, McpConfigError::OutputLimitOutOfRange { .. }));
    }
    let mut c = with(|c| c.enabled = true);
    assert_eq!(c.validate(), Err(McpConfigError::ConsentRequired));
    c.consent = McpConsentState::Declined { decided_at_ms: 1 };
    assert_eq!(c.validate(), Err(McpConfigError::ConsentDeclined));
    c.consent = McpConsentState::Granted { decided_at_ms: 1 };
    assert_eq!(c.validate(), Ok(()));

    let mut svc = McpService::new(loopback_config()).expect("valid");
    svc.grant_consent(10);
    assert_eq!(svc.enable(20, None), Err(McpConfigError::TokenRequired));
    assert!(!svc.is_enabled());
    let mut plain = McpService::new(McpServiceConfig::default()).expect("valid");
    plain.grant_consent(10);
    let tok = SessionToken::new(TOKEN).expect("token");
    assert_eq!(plain.enable(20, Some(tok)), Err(McpConfigError::UnexpectedSessionToken));
    assert!(!plain.is_enabled());

    assert_eq!(SessionToken::new(""), Err(McpConfigError::TokenRequired));
    assert_eq!(SessionToken::new("short"), Err(McpConfigError::WeakToken));
    assert_eq!(SessionToken::new("has space inside token"), Err(McpConfigError::TokenInvalidCharacters));
    assert_eq!(SessionToken::new("x".repeat(MAX_MCP_TOKEN_BYTES + 1)), Err(McpConfigError::TokenTooLong));
    let token = SessionToken::new(TOKEN).expect("token");
    let debug = format!("{token:?}");
    assert_eq!(debug, "SessionToken(<redacted>)");
    assert!(!debug.contains(TOKEN));

    let mut s = loopback();
    assert_eq!(s.status().transport, McpTransport::Loopback);
    assert!(!format!("{s:?}").contains(TOKEN), "debug leaks token");
    let ep = LoopbackEndpoint::new("127.0.0.1", PORT).expect("ep");
    let active = Some(&token);
    let auth = bearer(TOKEN);
    let check = |h: &str, o: Option<&str>, a: Option<&str>| {
        validate_loopback_headers(&ep, active, &hdrs(h, o, a))
    };
    let host = format!("127.0.0.1:{PORT}");
    let origin = format!("http://127.0.0.1:{PORT}");
    assert!(check(&host, Some(&origin), Some(&auth)).is_ok());
    for h in ["localhost", "[::1]"] {
        let o = format!("http://{h}:{PORT}");
        let host = format!("{h}:{PORT}");
        assert!(check(&host, Some(&o), Some(&auth)).is_ok());
    }
    let err = |h: &str, o: Option<&str>, a: Option<&str>| {
        validate_loopback_headers(&ep, active, &hdrs(h, o, a)).unwrap_err()
    };
    let host_err = McpError::unauthorized(McpErrorDetail::HostNotAllowed);
    let other_port = format!("127.0.0.1:{}", PORT + 1);
    let evil_host = format!("evil.example:{PORT}");
    for h in ["127.0.0.1", other_port.as_str(), evil_host.as_str()] {
        assert_eq!(err(h, Some(&origin), Some(&auth)), host_err);
    }
    let no_host = LoopbackRequestHeaders::default();
    assert_eq!(validate_loopback_headers(&ep, active, &no_host).unwrap_err(), host_err);
    let origin_err = McpError::unauthorized(McpErrorDetail::OriginNotAllowed);
    let https = format!("https://127.0.0.1:{PORT}");
    let cross = format!("http://127.0.0.1:{}", PORT + 1);
    for o in [https.as_str(), "http://evil.example", cross.as_str()] {
        assert_eq!(err(&host, Some(o), Some(&auth)), origin_err);
    }
    let missing_err = McpError::unauthorized(McpErrorDetail::TokenMissing);
    assert_eq!(err(&host, None, None), missing_err);
    let invalid_err = McpError::unauthorized(McpErrorDetail::TokenInvalid);
    let wrong = bearer(OTHER);
    let lower = format!("bearer {TOKEN}");
    let empty = "Bearer ".to_owned();
    for a in ["Basic", wrong.as_str(), lower.as_str(), empty.as_str()] {
        assert_eq!(err(&host, None, Some(a)), invalid_err);
    }
    let retired_err = McpError::unauthorized(McpErrorDetail::TokenRetired);
    let hdrs_auth = hdrs(&host, None, Some(&auth));
    assert_eq!(validate_loopback_headers(&ep, None, &hdrs_auth).unwrap_err(), retired_err);

    let init = req("initialize", json!({}));
    let ok_c = ctx(hdrs(&host, Some(&origin), Some(&auth)));
    assert!(s.handle_request(&init, &ok_c, &Sensitive, 30).error.is_none());
    let resp = s.handle_request(&init, &McpRequestContext::default(), &Sensitive, 40);
    expect_error(&resp, McpFailureKind::Unauthorized, Some(McpErrorDetail::TokenMissing));
    let c = ctx(hdrs(&evil_host, Some(&origin), Some(&auth)));
    let resp = s.handle_request(&init, &c, &Sensitive, 50);
    expect_error(&resp, McpFailureKind::Unauthorized, Some(McpErrorDetail::HostNotAllowed));
    let c = ctx(hdrs(&host, Some("http://evil.example"), Some(&auth)));
    let resp = s.handle_request(&init, &c, &Sensitive, 60);
    expect_error(&resp, McpFailureKind::Unauthorized, Some(McpErrorDetail::OriginNotAllowed));
    let c = ctx(hdrs(&host, None, Some(&wrong)));
    let resp = s.handle_request(&init, &c, &Sensitive, 70);
    expect_error(&resp, McpFailureKind::Unauthorized, Some(McpErrorDetail::TokenInvalid));
    let audit = serde_json::to_string(s.audit()).expect("audit");
    assert!(!audit.contains(TOKEN) && !audit.contains(OTHER));
    let e = s.audit().entries().last().expect("audit");
    assert_eq!((e.outcome, e.detail, e.result_size_bytes), (McpAuditOutcome::Unauthorized, Some(McpErrorDetail::TokenInvalid), 0));

    s.disable(90);
    assert!(!s.is_enabled());
    expect_error(&s.handle_request(&init, &ok_c, &Sensitive, 100), McpFailureKind::Disabled, None);
    let fresh = SessionToken::new(OTHER).expect("fresh");
    assert!(s.enable(110, Some(fresh)).is_ok());
    let resp = s.handle_request(&init, &ok_c, &Sensitive, 120);
    expect_error(&resp, McpFailureKind::Unauthorized, Some(McpErrorDetail::TokenInvalid));
    let new_auth = bearer(OTHER);
    let c = ctx(hdrs(&host, None, Some(&new_auth)));
    assert_eq!(s.handle_request(&init, &c, &Sensitive, 130).error, None);
}

#[rustfmt::skip]
#[test]
fn whitelist_dispatch_and_redaction() {
    let mut s = stdio();
    let resp = handle(&mut s, &req("initialize", json!({})), &Sensitive, 10);
    let McpResult::Initialize(init) = resp.result.expect("init") else {
        panic!("initialize")
    };
    assert_eq!(init.protocol_version, MCP_PROTOCOL_VERSION);
    assert_eq!(init.server_name, MCP_SERVER_NAME);
    assert_eq!(init.schema_id, MCP_SERVICE_SCHEMA_ID);
    assert_eq!(init.schema_version, MCP_SERVICE_SCHEMA_VERSION);
    assert!(!init.capabilities.tools.list_changed);

    let resp = handle(&mut s, &req("tools/list", json!({})), &Sensitive, 20);
    let McpResult::ToolsList(list) = resp.result.expect("list") else {
        panic!("tools/list")
    };
    assert_eq!(list.schema_id, MCP_TOOLS_SCHEMA_ID);
    assert_eq!(list.schema_version, MCP_TOOL_SCHEMA_VERSION);
    let names: Vec<&str> = list.tools.iter().map(|d| d.name.name()).collect();
    let expected = "snapshot,process_list,process_detail,history_query,service_list,startup_list,diagnostics_health,rule_status";
    assert_eq!(names.join(","), expected);
    assert_eq!(names.len(), McpTool::ALL.len());
    for d in &list.tools {
        assert!(d.read_only);
        assert_eq!(d.schema_version, MCP_TOOL_SCHEMA_VERSION);
        assert!(d.schema_id.starts_with("taskforest.mcp.tool."));
        assert!(d.schema_id.ends_with(".v1"));
        assert_eq!(McpTool::parse(d.name.name()), Some(d.name));
        assert_eq!(d.name.descriptor(), *d);
    }
    let forbidden = "write kill terminate delete exec shell remote credential secret token stop restart";
    for marker in forbidden.split(' ') {
        assert!(names.iter().all(|n| !n.contains(marker)), "{marker}");
    }
    let forbidden = "write_file kill_process shell_exec remote_exec set_service_state delete_startup_entry credential_read raw_shell";
    for name in forbidden.split(' ') {
        assert_eq!(McpTool::parse(name), None);
        let p = json!({"name": name});
        let err = validate_tool_call(&p).expect_err("unknown");
        assert_eq!((err.kind(), err.detail()), (McpFailureKind::ToolNotFound, None));
    }
    let detail = list.tools.iter().find(|d| d.name == McpTool::ProcessDetail).expect("detail");
    for arg in ["pid", "start_token"] {
        assert!(detail.arguments.iter().any(|a| a.name == arg && a.required));
    }
    let snap = list.tools.iter().find(|d| d.name == McpTool::Snapshot).expect("snap");
    assert!(snap.arguments.is_empty());

    for line in FIXTURES.lines() {
        let mut parts = line.splitn(3, '|');
        let name = parts.next().expect("name");
        let args: Value = serde_json::from_str(parts.next().expect("args")).expect("args json");
        let markers = parts.next().expect("markers");
        let resp = handle(&mut s, &call(name, args), &Sensitive, 1_000);
        assert_eq!(resp.error, None, "{name}");
        let out = serde_json::to_string(&resp).expect("response");
        let result = resp.result.clone().expect("result");
        let size = serde_json::to_vec(&result).expect("bytes").len();
        let typed = tools_call(resp);
        assert_eq!(typed.tool.name(), name);
        assert_eq!(typed.schema_id, typed.tool.schema_id());
        assert_eq!(typed.schema_version, MCP_TOOL_SCHEMA_VERSION);
        assert_eq!(typed.redaction, McpRedactionPolicy::DefaultExcludesSensitive);
        assert_eq!(observed(&typed).tool(), typed.tool);
        assert!(out.contains("default_excludes_sensitive"));
        for m in markers.split('|') {
            assert!(out.contains(m), "{name} missing {m}");
        }
        for secret in SENSITIVE {
            assert!(!out.contains(secret), "{name} leaked {secret}");
        }
        assert!(!out.contains(TOKEN));
        let e = s.audit().entries().last().expect("audit");
        assert_eq!((e.method, e.tool), (McpMethod::ToolsCall, Some(typed.tool)));
        assert_eq!((e.outcome, e.detail, e.recorded_at_ms), (McpAuditOutcome::Success, None, 1_000));
        assert_eq!(e.result_size_bytes, size);
        assert!(size > 0 && e.argument_digest_sha256.len() == 64);
        assert!(e.argument_digest_sha256.chars().all(|c| c.is_ascii_hexdigit()));
    }
    let audit = serde_json::to_string(s.audit()).expect("audit");
    for secret in SENSITIVE {
        assert!(!audit.contains(secret), "audit leaked {secret}");
    }
    assert!(!audit.contains(TOKEN));
}

#[rustfmt::skip]
#[test]
fn argument_validation_rejects_malformed_unknown_and_oversized() {
    fn bad(params: Value, detail: McpErrorDetail) {
        let e = validate_tool_call(&params).expect_err("invalid");
        assert_eq!((e.kind(), e.detail()), (McpFailureKind::InvalidSchema, Some(detail)), "{params}");
    }
    bad(json!([]), McpErrorDetail::MalformedEnvelope);
    for p in [
        json!({}),
        json!({"name": "process_detail", "arguments": {"pid": 42}}),
        json!({"name": "history_query", "arguments": {}}),
    ] {
        bad(p, McpErrorDetail::MissingArgument);
    }
    for p in [
        json!({"name": 42}),
        json!({"name": "snapshot", "arguments": []}),
        json!({"name": "process_detail", "arguments": {"pid": 0, "start_token": 7}}),
        json!({"name": "process_detail", "arguments": {"pid": 42, "start_token": 0}}),
        json!({"name": "process_detail", "arguments": {"pid": "42", "start_token": 7}}),
        json!({"name": "process_list", "arguments": {"limit": 0}}),
        json!({"name": "process_list", "arguments": {"limit": 1.5}}),
        json!({"name": "process_list", "arguments": {"limit": "5"}}),
        json!({"name": "process_list", "arguments": {"limit": MAX_MCP_PROCESS_LIMIT + 1}}),
        json!({"name": "process_list", "arguments": {"name_filter": "   "}}),
        json!({"name": "process_list", "arguments": {"name_filter": "a\nb"}}),
        json!({"name": "history_query", "arguments": {"metric": "bad"}}),
        json!({"name": "history_query", "arguments": {"metric": 7}}),
        json!({"name": "history_query", "arguments": {"metric": "cpu-usage-pct", "since_ms": 300, "until_ms": 200}}),
        json!({"name": "history_query", "arguments": {"metric": "cpu-usage-pct", "limit": MAX_MCP_HISTORY_LIMIT + 1}}),
        json!({"name": "service_list", "arguments": {"limit": MAX_MCP_RESULT_ROWS + 1}}),
    ] {
        bad(p, McpErrorDetail::InvalidArgument);
    }
    for p in [
        json!({"name": "snapshot", "extra": 1}),
        json!({"name": "snapshot", "arguments": {"limit": 1}}),
        json!({"name": "process_detail", "arguments": {"pid": 42, "start_token": 7, "x": 1}}),
        json!({"name": "diagnostics_health", "arguments": {"limit": 1}}),
    ] {
        bad(p, McpErrorDetail::UnknownArgument);
    }
    for p in [
        json!({"name": "snapshot", "arguments": {"blob": "x".repeat(MAX_MCP_PARAMS_BYTES + 1)}}),
        json!({"name": "process_list", "arguments": {"name_filter": "x".repeat(MAX_MCP_FILTER_CHARS + 1)}}),
        json!({"name": "x".repeat(MAX_MCP_TOOL_NAME_CHARS + 1)}),
    ] {
        bad(p, McpErrorDetail::OversizedArgument);
    }
    let p = json!({"name": "unknown_tool", "arguments": {}});
    let err = validate_tool_call(&p).expect_err("unknown");
    assert_eq!((err.kind(), err.detail()), (McpFailureKind::ToolNotFound, None));

    let key = ProcessLiveKey::new(42, 7).expect("key");
    let args = McpToolArguments::ProcessDetail { target: key };
    let p = json!({"name": "process_detail", "arguments": {"pid": 42, "start_token": 7}});
    assert_eq!(validate_tool_call(&p).expect("detail"), (McpTool::ProcessDetail, args));
    let args = McpToolArguments::ProcessList { limit: 5, name_filter: Some("rust".to_owned()) };
    let p = json!({"name": "process_list", "arguments": {"limit": 5, "name_filter": " rust "}});
    assert_eq!(validate_tool_call(&p).expect("list"), (McpTool::ProcessList, args));
    let args = McpToolArguments::ProcessList { limit: DEFAULT_MCP_LIMIT, name_filter: None };
    let p = json!({"name": "process_list"});
    assert_eq!(validate_tool_call(&p).expect("default"), (McpTool::ProcessList, args));
    let args = McpToolArguments::HistoryQuery { metric: HistoryMetric::CpuUsagePct, limit: 10, since_ms: Some(100), until_ms: Some(200) };
    let p = json!({"name": "history_query", "arguments": {"metric": "cpu-usage-pct", "limit": 10, "since_ms": 100, "until_ms": 200}});
    assert_eq!(validate_tool_call(&p).expect("history"), (McpTool::HistoryQuery, args));
    let p = json!({"name": "snapshot", "arguments": null});
    assert_eq!(validate_tool_call(&p).expect("snap"), (McpTool::Snapshot, McpToolArguments::Snapshot));
    let p = json!({"name": "service_list"});
    let args = McpToolArguments::ServiceList { limit: DEFAULT_MCP_LIMIT };
    assert_eq!(validate_tool_call(&p).expect("service"), (McpTool::ServiceList, args));
    let p = json!({"name": "startup_list", "arguments": {"limit": 128}});
    let args = McpToolArguments::StartupList { limit: 128 };
    assert_eq!(validate_tool_call(&p).expect("startup"), (McpTool::StartupList, args));
}

#[rustfmt::skip]
#[test]
fn envelope_failures_schema_and_response_validation() {
    let mut codes = HashSet::new();
    let mut tokens = HashSet::new();
    for kind in McpFailureKind::ALL {
        assert!(codes.insert(kind.json_rpc_code()));
        assert!(tokens.insert(kind.stable_code()));
        assert!(!kind.message().is_empty());
    }
    assert_eq!(McpFailureKind::ALL.len(), 10);
    let table = "disabled=-32001|unauthorized=-32002|invalid_schema=-32003|tool_not_found=-32004|method_not_found=-32601|timeout=-32005|over_limit=-32006|denied=-32007|transport=-32008|canceled=-32009";
    for (kind, row) in McpFailureKind::ALL.into_iter().zip(table.split('|')) {
        let (token, code) = row.split_once('=').expect("row");
        assert_eq!(kind.stable_code(), token);
        assert_eq!(kind.json_rpc_code(), code.parse::<i32>().expect("code"));
    }

    let raw = r#"{"jsonrpc":"2.0","id":"req-1","method":"tools/list","params":{},"schema_version":1}"#;
    let decoded = McpRequest::decode_json(raw).expect("valid request");
    assert_eq!(decoded.id, JsonRpcId::String("req-1".to_owned()));
    assert_eq!((decoded.method, decoded.schema_version), (McpMethod::ToolsList, Some(1)));
    assert_eq!(decoded.method.as_str(), "tools/list");
    assert_eq!(decoded.tool_hint(), None);
    let raw = r#"{"jsonrpc":"2.0","id":7,"method":"initialize"}"#;
    let numeric = McpRequest::decode_json(raw).expect("numeric id");
    assert_eq!((numeric.id, numeric.params), (JsonRpcId::Number(7), Value::Null));
    let raw = r#"{"jsonrpc":"2.0","id":null,"method":"initialize","params":{}}"#;
    let null_id = McpRequest::decode_json(raw).expect("null id");
    assert_eq!(null_id.id, JsonRpcId::Null);
    let doc = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"snapshot","arguments":{}}});
    let hint = McpRequest::decode_value(doc).expect("tool call");
    assert_eq!(hint.tool_hint(), Some(McpTool::Snapshot));

    let err = McpRequest::decode_json("not json").expect_err("invalid json");
    assert_eq!((err.kind(), err.detail()), (McpFailureKind::Transport, Some(McpErrorDetail::MalformedFrame)));
    let too_long = json!({"jsonrpc": "2.0", "id": "x".repeat(MAX_MCP_ID_CHARS + 1), "method": "initialize"});
    let err = McpRequest::decode_value(too_long).expect_err("too long id");
    assert_eq!(err.kind(), McpFailureKind::InvalidSchema);
    for doc in [
        json!([1, 2]),
        json!("text"),
        json!({"id":1,"method":"initialize"}),
        json!({"jsonrpc":"1.0","id":1,"method":"initialize"}),
        json!({"jsonrpc":2.0,"id":1,"method":"initialize"}),
        json!({"jsonrpc":"2.0","method":"initialize"}),
        json!({"jsonrpc":"2.0","id":true,"method":"initialize"}),
        json!({"jsonrpc":"2.0","id":1.5,"method":"initialize"}),
        json!({"jsonrpc":"2.0","id":"","method":"initialize"}),
        json!({"jsonrpc":"2.0","id":1}),
        json!({"jsonrpc":"2.0","id":1,"method":42}),
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","extra":true}),
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","schema_version":"1"}),
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","schema_version":1.5}),
    ] {
        let err = McpRequest::decode_value(doc).expect_err("malformed");
        assert_eq!(err.kind(), McpFailureKind::InvalidSchema, "{err:?}");
        assert!(err.detail().is_some());
    }
    for version in [2_u32, 0] {
        let doc = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "schema_version": version});
        let err = McpRequest::decode_value(doc).expect_err("schema version");
        assert_eq!(err.detail(), Some(McpErrorDetail::SchemaVersionUnsupported));
    }
    let doc = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"snapshot","arguments":{"blob":"x".repeat(MAX_MCP_PARAMS_BYTES + 8)}}});
    let err = McpRequest::decode_value(doc).expect_err("oversized");
    assert_eq!(err.detail(), Some(McpErrorDetail::OversizedArgument));
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"resources/read","params":{}}"#;
    let err = McpRequest::decode_json(raw).expect_err("unknown method");
    assert_eq!((err.kind(), err.detail()), (McpFailureKind::MethodNotFound, None));
    let wire = err.to_error_object();
    assert_eq!(wire.code, -32601);
    assert_eq!(wire.message, "MCP method was not found");
    assert!(!serde_json::to_string(&wire).expect("wire").contains("resources/read"));

    let mut s = stdio();
    let r = call("delete_everything", json!({"token": TOKEN}));
    let resp = handle(&mut s, &r, &Sensitive, 900);
    expect_error(&resp, McpFailureKind::ToolNotFound, None);
    let out = serde_json::to_string(&resp).expect("response");
    assert!(!out.contains("delete_everything") && !out.contains(TOKEN));
    let audit = s.audit().entries().last().expect("audit");
    assert_eq!((audit.tool, audit.outcome), (None, McpAuditOutcome::ToolNotFound));
    assert!(!serde_json::to_string(audit).expect("audit").contains(TOKEN));

    let ok = McpResponse::success(JsonRpcId::Number(1), McpResult::Initialize(initialize_result()));
    assert_eq!(ok.validate(), Ok(()));
    let ok_json = serde_json::to_string(&ok).expect("ok");
    assert!(ok_json.contains("\"result\"") && !ok_json.contains("\"error\""));
    let failed = McpResponse::failure(JsonRpcId::Number(1), McpError::timeout(McpErrorDetail::RequestTimeout));
    assert_eq!(failed.validate(), Ok(()));
    let fail_json = serde_json::to_string(&failed).expect("fail");
    assert!(fail_json.contains("\"error\"") && !fail_json.contains("\"result\""));
    let invalid = McpError::invalid(McpErrorDetail::MalformedEnvelope);
    let mut both = ok.clone();
    both.error = failed.error.clone();
    assert_eq!(both.validate(), Err(invalid));
    let mut neither = ok.clone();
    neither.result = None;
    assert_eq!(neither.validate(), Err(invalid));
    let mut wrong = ok;
    wrong.jsonrpc = "1.0".to_owned();
    assert_eq!(wrong.validate(), Err(McpError::invalid(McpErrorDetail::UnsupportedProtocolVersion)));
    let mut mismatched = failed;
    mismatched.error.as_mut().expect("error").code = -1;
    assert_eq!(mismatched.validate(), Err(invalid));

    assert_eq!(negotiate_mcp_schema(1, 1), McpSchemaCompatibility::Current);
    let newer = negotiate_mcp_schema(2, 1);
    let older = negotiate_mcp_schema(1, 3);
    let bad = negotiate_mcp_schema(0, 1);
    assert_eq!(newer, McpSchemaCompatibility::NewerIncompatible { found: 2, supported: 1 });
    assert_eq!(older, McpSchemaCompatibility::OlderCompatible { found: 1, supported: 3 });
    assert_eq!(bad, McpSchemaCompatibility::InvalidVersion { found: 0 });
    assert!(older.is_compatible() && !newer.is_compatible() && !bad.is_compatible());
}

#[rustfmt::skip]
#[test]
fn serde_round_trips_and_persisted_config() {
    assert_eq!(MCP_SERVICE_SCHEMA_ID, "taskforest.mcp-service.v1");
    assert_eq!(MCP_CONFIG_SCHEMA_ID, "taskforest.mcp-config.v1");
    assert_eq!(MCP_TOOLS_SCHEMA_ID, "taskforest.mcp-tools.v1");
    assert_eq!(MCP_SERVICE_SCHEMA_VERSION, 1);
    assert_eq!(MCP_CONFIG_SCHEMA_VERSION, 1);
    assert_eq!(MCP_TOOL_SCHEMA_VERSION, 1);
    assert_eq!(MCP_MIN_COMPATIBLE_SCHEMA_VERSION, 1);

    let doc = json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"history_query","arguments":{"metric":"cpu-usage-pct","limit":3}},"schema_version":1});
    let request = McpRequest::decode_value(doc).expect("request");
    let encoded = serde_json::to_string(&request).expect("encode");
    assert!(encoded.contains("\"jsonrpc\":\"2.0\""));
    assert_eq!(McpRequest::decode_json(&encoded).expect("decode"), request);
    let back = round(req("tools/list", json!({})));
    assert_eq!(back.id, JsonRpcId::String("req-1".to_owned()));

    let mut s = stdio();
    let resp = handle(&mut s, &request, &Sensitive, 1_000);
    let back = round(resp);
    assert_eq!(back.validate(), Ok(()));
    let failed = McpResponse::failure(JsonRpcId::Null, McpError::denied(McpErrorDetail::HostNotAllowed));
    let back = round(failed);
    assert_eq!(back.id, JsonRpcId::Null);
    assert_eq!(back.validate(), Ok(()));
    let back = round(tools_list_result());
    assert_eq!(back.schema_id, MCP_TOOLS_SCHEMA_ID);
    let back = round(tp(json!({"kind": "snapshot", "note": "note"})));
    assert_eq!(back.tool(), McpTool::Snapshot);
    let entry = s.audit().entries().last().expect("audit").clone();
    let back = round(entry);
    assert_eq!(back.tool, Some(McpTool::HistoryQuery));
    let err = McpError::over_limit(McpErrorDetail::OutputLimit);
    let back = round(err.to_error_object());
    assert_eq!(back.to_error(), err);

    let default_config = McpServiceConfig::default();
    let json = default_config.to_persisted_json().expect("persist");
    assert!(json.contains("\"enabled\": false"));
    assert_eq!(McpServiceConfig::from_persisted_json(&json).expect("restore"), default_config);
    let mut loopback_cfg = loopback_config();
    loopback_cfg.consent = McpConsentState::Granted { decided_at_ms: 5 };
    let loopback_json = loopback_cfg.to_persisted_json().expect("persist");
    assert_eq!(McpServiceConfig::from_persisted_json(&loopback_json).expect("restore"), loopback_cfg);
    let mut doc: Value = serde_json::from_str(&loopback_json).expect("doc");
    doc["schema_version"] = json!(MCP_CONFIG_SCHEMA_VERSION + 1);
    let expected = McpConfigError::UnsupportedSchemaVersion { found: MCP_CONFIG_SCHEMA_VERSION + 1, supported: MCP_CONFIG_SCHEMA_VERSION };
    assert_eq!(McpServiceConfig::from_persisted_json(&doc.to_string()), Err(expected));
    doc["schema_version"] = json!(MCP_CONFIG_SCHEMA_VERSION);
    doc["config"]["loopback"]["host"] = json!("0.0.0.0");
    assert_eq!(McpServiceConfig::from_persisted_json(&doc.to_string()), Err(McpConfigError::NonLoopbackAddress));
    let mut unknown: Value = serde_json::from_str(&json).expect("doc");
    unknown["unexpected"] = json!(true);
    assert_eq!(McpServiceConfig::from_persisted_json(&unknown.to_string()), Err(McpConfigError::MalformedDocument));
    for bad in ["{not json", "[]"] {
        assert_eq!(McpServiceConfig::from_persisted_json(bad), Err(McpConfigError::MalformedDocument));
    }
    let enabled = McpServiceConfig { enabled: true, consent: McpConsentState::Granted { decided_at_ms: 1 }, ..McpServiceConfig::default() };
    assert_eq!(enabled.validate(), Ok(()));
    assert_eq!(McpService::new(enabled.clone()).expect_err("autostart"), McpConfigError::AutoStartForbidden);
    assert_eq!(enabled.to_persisted_json(), Err(McpConfigError::AutoStartForbidden));
    let mut autostart: Value = serde_json::from_str(&json).expect("doc");
    autostart["config"]["enabled"] = json!(true);
    autostart["config"]["consent"] = json!({"state": "granted", "decided_at_ms": 1});
    assert_eq!(McpServiceConfig::from_persisted_json(&autostart.to_string()).expect_err("autostart"), McpConfigError::AutoStartForbidden);
}

#[rustfmt::skip]
#[test]
fn request_budget_concurrency_timeout_and_limits() {
    let b = McpRequestBudget::new(0, None);
    assert_eq!(b.timeout_ms, MIN_MCP_REQUEST_TIMEOUT_MS);
    assert_eq!(b.check_at(0), Ok(()));
    assert_eq!(b.check_at(1), Err(McpError::timeout(McpErrorDetail::RequestTimeout)));
    let timeout_err = McpError::timeout(McpErrorDetail::RequestTimeout);
    let b = McpRequestBudget::new(100, Some(40));
    assert_eq!(b.check_at(39), Ok(()));
    let cancel_err = McpError::canceled(McpErrorDetail::CancellationRequested);
    assert_eq!(b.check_at(40), Err(cancel_err));
    assert_eq!(b.check_at(150), Err(cancel_err));
    let b = McpRequestBudget::new(100, Some(500));
    assert_eq!(b.check_at(99), Ok(()));
    assert_eq!(b.check_at(100), Err(timeout_err));
    let clamped = McpRequestBudget::new(u64::MAX, Some(u64::MAX));
    assert_eq!(clamped.timeout_ms, MAX_MCP_REQUEST_TIMEOUT_MS);
    assert_eq!(clamped.cancel_after_ms, Some(MAX_MCP_CANCEL_AFTER_MS));

    assert_eq!(McpConcurrencyBudget::new(0).limit(), MIN_MCP_CONCURRENT_REQUESTS);
    assert_eq!(McpConcurrencyBudget::new(usize::MAX).limit(), MAX_MCP_CONCURRENT_REQUESTS);
    let mut budget = McpConcurrencyBudget::new(2);
    let first = budget.try_acquire().expect("slot1");
    let second = budget.try_acquire().expect("slot2");
    assert_eq!(budget.active(), 2);
    assert_eq!(budget.try_acquire(), Err(McpError::over_limit(McpErrorDetail::ConcurrencyLimit)));
    assert_eq!(budget.release(first), Ok(()));
    assert_eq!(budget.active(), 1);
    assert_eq!(budget.invalidate_all(), 1);
    assert_eq!((budget.active(), budget.generation()), (0, 1));
    assert_eq!(budget.release(second), Err(McpError::canceled(McpErrorDetail::DisabledDuringCall)));
    let fresh = budget.try_acquire().expect("fresh");
    assert_eq!(budget.release(fresh), Ok(()));
    budget.set_limit(0);
    assert_eq!(budget.limit(), MIN_MCP_CONCURRENT_REQUESTS);

    let cfg = McpServiceConfig { request_timeout_ms: 500, max_concurrent_requests: 3, ..McpServiceConfig::default() };
    let mut s = McpService::new(cfg).expect("valid");
    assert_eq!(s.status().max_concurrent_requests, 3);
    s.grant_consent(1);
    s.enable(2, None).expect("enabled");
    let init = req("initialize", json!({}));
    let resp = s.handle_request(&init, &at(500, None), &Sensitive, 600);
    expect_error(&resp, McpFailureKind::Timeout, Some(McpErrorDetail::RequestTimeout));
    let e = s.audit().entries().last().expect("audit");
    assert_eq!((e.outcome, e.detail), (McpAuditOutcome::Timeout, Some(McpErrorDetail::RequestTimeout)));
    assert_eq!(e.result_size_bytes, 0);
    let resp = s.handle_request(&init, &at(100, Some(100)), &Sensitive, 700);
    expect_error(&resp, McpFailureKind::Canceled, Some(McpErrorDetail::CancellationRequested));
    let resp = s.handle_request(&init, &at(499, None), &Sensitive, 800);
    assert_eq!(resp.error, None);
    assert_eq!(s.status().active_requests, 0);

    let mut capped = McpService::new(with(|c| c.max_output_bytes = 1_024)).expect("valid");
    capped.grant_consent(1);
    capped.enable(2, None).expect("enabled");
    let resp = handle(&mut capped, &call("process_list", json!({"limit": 128})), &Large, 100);
    assert_eq!(resp.error, None);
    let result = resp.result.clone().expect("result");
    let size = serde_json::to_vec(&result).expect("bytes").len();
    let typed = tools_call(resp);
    let ToolPayload::ProcessList(list) = observed(&typed) else {
        panic!("process list")
    };
    assert!(list.truncated);
    assert!(list.processes.len() < MAX_MCP_RESULT_ROWS);
    assert!(size <= 1_024);
    let e = capped.audit().entries().last().expect("audit");
    assert_eq!(e.outcome, McpAuditOutcome::Success);
    assert_eq!(e.result_size_bytes, size);

    let tiny_cfg = with(|c| c.max_output_bytes = MIN_MCP_OUTPUT_BYTES);
    let mut tiny = McpService::new(tiny_cfg).expect("valid");
    tiny.grant_consent(1);
    tiny.enable(2, None).expect("enabled");
    let resp = handle(&mut tiny, &call("snapshot", json!({})), &Sensitive, 200);
    expect_error(&resp, McpFailureKind::OverLimit, Some(McpErrorDetail::OutputLimit));
    let e = tiny.audit().entries().last().expect("audit");
    assert_eq!((e.outcome, e.detail), (McpAuditOutcome::OverLimit, Some(McpErrorDetail::OutputLimit)));

    let mut s = stdio();
    let r = call("process_list", json!({}));
    let resp = handle(&mut s, &r, &Mismatch, 10);
    expect_error(&resp, McpFailureKind::InvalidSchema, Some(McpErrorDetail::PayloadToolMismatch));
    let r = call("snapshot", json!({}));
    let resp = handle(&mut s, &r, &Unavailable, 20);
    assert_eq!(resp.error, None);
    let call = tools_call(resp);
    assert_eq!(call.tool, McpTool::Snapshot);
    let expected = McpToolOutcome::Unavailable {
        state: DiagnosticEvidenceState::PermissionDenied,
        reason: McpUnavailableReason::PermissionRequired,
    };
    assert_eq!(call.outcome, expected);
    let wire = serde_json::to_string(&call).expect("wire");
    assert!(wire.contains("\"status\":\"unavailable\""));
    assert!(wire.contains("\"state\":\"permission_denied\""));
    assert!(wire.contains("\"reason\":\"permission_required\""));
    assert!(!wire.contains("\"payload\"") && !wire.contains("cpu_usage_pct"));
    let e = s.audit().entries().last().expect("audit");
    assert_eq!(e.outcome, McpAuditOutcome::Unavailable);
    assert!(e.result_size_bytes > 0);
}

#[rustfmt::skip]
#[test]
fn framing_and_bounded_audit() {
    let original = call("process_list", json!({"limit": 5, "name_filter": "rust"}));
    let frame = encode_frame(&original, MAX_MCP_FRAME_BYTES).expect("encode");
    assert_eq!(frame.last(), Some(&b'\n'));
    assert_eq!(frame.iter().filter(|b| **b == b'\n').count(), 1);
    let text = std::str::from_utf8(&frame).expect("utf8");
    assert_eq!(decode_frame(text, MAX_MCP_FRAME_BYTES).expect("decode"), original);
    let body = text.trim_end_matches('\n');
    assert_eq!(decode_frame(body, MAX_MCP_FRAME_BYTES).expect("no nl"), original);
    let crlf = format!("{body}\r\n");
    assert_eq!(decode_frame(&crlf, MAX_MCP_FRAME_BYTES).expect("crlf"), original);
    let frame_err = McpError::over_limit(McpErrorDetail::FrameTooLarge);
    assert_eq!(encode_frame(&original, 8).expect_err("cap"), frame_err);
    let oversized = "x".repeat(MAX_MCP_FRAME_BYTES + 1);
    assert_eq!(decode_frame(&oversized, usize::MAX).expect_err("cap"), frame_err);
    assert_eq!(decode_frame(&"x".repeat(20), 10).expect_err("cap"), frame_err);
    let bad_frames = "~\n~  \n~{\"jsonrpc\":\"2.0\"~{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n{\"jsonrpc\":\"2.0\",\"id\":2}\n~{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\rX\n";
    for text in bad_frames.split('~') {
        let err = decode_frame(text, MAX_MCP_FRAME_BYTES).expect_err("malformed");
        assert_eq!(err.kind(), McpFailureKind::Transport, "{text:?}");
        assert_eq!(err.detail(), Some(McpErrorDetail::MalformedFrame), "{text:?}");
    }
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    let parsed = decode_frame(&format!("{raw}\n"), MAX_MCP_FRAME_BYTES).expect("init");
    assert_eq!(parsed.method, McpMethod::Initialize);
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"resources/list"}"#;
    assert_eq!(decode_frame(raw, MAX_MCP_FRAME_BYTES).expect_err("x"), McpError::method_not_found());
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","schema_version":9}"#;
    let err = decode_frame(raw, MAX_MCP_FRAME_BYTES).expect_err("schema");
    assert_eq!(err, McpError::invalid(McpErrorDetail::SchemaVersionUnsupported));

    let mut s = stdio();
    let init = req("initialize", json!({}));
    assert_eq!(handle(&mut s, &init, &Sensitive, 0).error, None);
    let mut log = McpAuditLog::new(2);
    assert_eq!((log.capacity(), log.is_empty()), (2, true));
    for recorded_at_ms in [10_u64, 20, 30] {
        let mut entry = s.audit().entries()[0].clone();
        entry.recorded_at_ms = recorded_at_ms;
        log.record(entry);
    }
    assert_eq!((log.len(), log.entries()[0].recorded_at_ms), (2, 20));
    assert_eq!(log.entries()[1].recorded_at_ms, 30);
    assert_eq!(McpAuditLog::new(0).capacity(), 1);
    assert_eq!(McpAuditLog::new(usize::MAX).capacity(), MAX_MCP_AUDIT_ENTRIES);

    for step in 0..(MAX_MCP_AUDIT_ENTRIES + 4) {
        assert_eq!(handle(&mut s, &init, &Sensitive, step as u64).error, None);
    }
    assert_eq!(s.audit().len(), MAX_MCP_AUDIT_ENTRIES);
    assert_eq!(s.status().audit_entries, MAX_MCP_AUDIT_ENTRIES);
    let entries = s.audit().entries();
    assert_eq!(entries[0].recorded_at_ms, 4);
    let last = MAX_MCP_AUDIT_ENTRIES - 1;
    assert_eq!(entries[last].recorded_at_ms, (MAX_MCP_AUDIT_ENTRIES + 3) as u64);
    let first = call("process_list", json!({"name_filter": "first-filter"}));
    let second = call("process_list", json!({"name_filter": "second-filter"}));
    assert_eq!(handle(&mut s, &first, &Sensitive, 1_000).error, None);
    assert_eq!(handle(&mut s, &second, &Sensitive, 1_001).error, None);
    let entries = s.audit().entries();
    let a = &entries[entries.len() - 2];
    let b = &entries[entries.len() - 1];
    assert_eq!(a.tool, Some(McpTool::ProcessList));
    assert_eq!((a.recorded_at_ms, a.outcome), (1_000, McpAuditOutcome::Success));
    assert_ne!(a.argument_digest_sha256, b.argument_digest_sha256);
    assert!(a.result_size_bytes > 0 && b.result_size_bytes > 0);
    let audit = serde_json::to_string(s.audit()).expect("audit");
    for raw in ["first-filter", "second-filter", TOKEN] {
        assert!(!audit.contains(raw), "audit recorded raw {raw}");
    }
}

#[rustfmt::skip]
#[test]
fn redaction_policy_sanitizes_sensitive_text() {
    let p = McpRedactionPolicy::default();
    assert_eq!(p, McpRedactionPolicy::DefaultExcludesSensitive);
    assert_eq!(serde_json::to_string(&p).expect("policy"), "\"default_excludes_sensitive\"");
    let keyed = p.sanitize_text(
        &format!("password={PW} token=abc123secret api_key=rawapikey user=bob"),
        MAX_MCP_FIELD_CHARS,
    );
    for raw in [PW, "abc123secret", "rawapikey", "bob"] {
        assert!(!keyed.contains(raw), "keyed leaked {raw}: {keyed}");
    }
    assert_eq!(keyed.matches("<redacted-secret>").count(), 4);
    let addressed = p.sanitize_text(
        "home /home/<user>/notes.txt peer 10.0.0.5 v6 2001:db8::1 mac 00:1A:2B:3C:4D:5E url https://bob:pw@192.168.1.10:8443/x",
        MAX_MCP_FIELD_CHARS,
    );
    for raw in ["/home/<user>", "10.0.0.5", "2001:db8::1", "00:1A:2B:3C:4D:5E", "192.168.1.10", "bob", "pw"] {
        assert!(!addressed.contains(raw), "address leaked {raw}: {addressed}");
    }
    for marker in ["<redacted-path>", "<redacted-ipv4>", "<redacted-ipv6>", "<redacted-mac>", "<redacted-secret>@<redacted-ipv4>:8443"] {
        assert!(addressed.contains(marker), "missing {marker}: {addressed}");
    }
    assert_eq!(p.sanitize_text(&bearer(SK), MAX_MCP_FIELD_CHARS), "Bearer <redacted-secret>");
    assert_eq!(p.sanitize_text("line1\n\tline2\u{0007}end", MAX_MCP_FIELD_CHARS), "line1 line2 end");
    let bounded = p.sanitize_text(&"abcdefghij".repeat(100), 32);
    assert_eq!(bounded.chars().count(), 32);
    assert!(bounded.ends_with('…'));
    assert_eq!(p.sanitize_text("anything", 0), "");
    assert_eq!(p.sanitize_text("", 64), "");
    assert!(p.sanitize_text(&"word ".repeat(400), usize::MAX).chars().count() <= MAX_MCP_FIELD_CHARS);
    assert_eq!(p.redact_process_arguments(""), "");
    assert_eq!(p.redact_process_arguments("   "), "");
    assert_eq!(p.redact_process_arguments("--secret x"), REDACTED_ARGS_PLACEHOLDER);
    assert_eq!(p.redact_username(""), "");
    assert_eq!(p.redact_username("alice"), REDACTED_USER_PLACEHOLDER);
    assert_eq!(p.redact_host(""), "");
    assert_eq!(p.redact_host(HOST), REDACTED_HOST_PLACEHOLDER);
}
