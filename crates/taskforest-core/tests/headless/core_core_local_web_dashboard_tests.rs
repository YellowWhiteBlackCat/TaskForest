//! test-intent: behavior
//!
//! Behavior tests for the local read-only web dashboard contract (OPS-0917):
//! default-off consent, loopback-only bind and token lifecycle, Host/Origin/
//! CSRF/CORS baseline, read-only route whitelist and static asset traversal,
//! query validation, redaction and typed missing values, timeout/concurrency/
//! over-limit bounds, bounded audit and serde round-trips.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::*;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;
use crate::core::history::HistoryMetric;
use crate::core::mcp_service::McpRedactionPolicy;

type Svc = WebDashboardService;
type Cfg = WebDashboardConfig;
type Bind = WebDashboardBindAddress;
type Tok = WebDashboardSessionToken;
type Hdrs<'a> = WebDashboardRequestHeaders<'a>;
type Rq<'a> = WebDashboardRequest<'a>;
type Ctx = WebDashboardRequestContext;
type Resp = WebDashboardResponse;
type Route = WebDashboardRoute;
type Query = WebDashboardQuery;
type Outcome = WebDashboardProviderOutcome;
type K = WebDashboardFailureKind;
type D = WebDashboardErrorDetail;
type E = WebDashboardError;
type Ce = WebDashboardConfigError;
type Ev = WebDashboardConfigEvent;
type O = WebDashboardAuditOutcome;
type Consent = WebDashboardConsentState;
type Obs = dyn WebDashboardObservationProvider;

const TOKEN: &str = "unit-test-session-token-0123456789abcdef";
const OTHER: &str = "unit-test-session-token-fedcba9876543210";
const PORT: u16 = 47_231;
const PW: &str = "hunter2";
const SECRET: &str = "supersecretvalue";
const IP: &str = "10.1.2.3";
const MAC: &str = "00:1A:2B:3C:4D:5E";
const HOST: &str = "host-alice-private";
const SK: &str = "sk-live-999";
const SENSITIVE: [&str; 7] = ["alice", PW, SECRET, IP, MAC, HOST, SK];

fn config() -> Cfg {
    Cfg {
        bind: Some(Bind::new("127.0.0.1", PORT).expect("bind")),
        ..Cfg::default()
    }
}

fn running() -> Svc {
    let mut s = Svc::new(config()).expect("valid");
    s.grant_consent(10);
    let t = Tok::new(TOKEN).expect("token");
    assert!(s.enable(20, Some(t)).is_ok());
    s
}

fn pp(value: Value) -> WebDashboardPagePayload {
    serde_json::from_value(value).expect("payload fixture")
}

fn hdrs<'a>(
    host: Option<&'a str>,
    origin: Option<&'a str>,
    auth: Option<&'a str>,
    csrf: Option<&'a str>,
) -> Hdrs<'a> {
    Hdrs {
        host,
        origin,
        authorization: auth,
        cookie: None,
        csrf_token: csrf,
        sec_fetch_site: None,
        access_control_request_method: None,
    }
}

fn esc(text: &str) -> String {
    text.replace('<', "&lt;").replace('>', "&gt;")
}

fn send_with(
    s: &mut Svc,
    method: &str,
    target: &str,
    headers: Hdrs<'_>,
    p: &Obs,
    now: u64,
) -> Resp {
    let r = Rq::new(method, target, headers);
    s.handle_request(&r, &Ctx::default(), p, now)
}

fn get(s: &mut Svc, target: &str, p: &Obs, now: u64) -> Resp {
    let host = format!("127.0.0.1:{PORT}");
    let auth = format!("Bearer {TOKEN}");
    let h = hdrs(Some(&host), None, Some(&auth), Some(TOKEN));
    send_with(s, "GET", target, h, p, now)
}

fn send_at(s: &mut Svc, target: &str, ctx: &Ctx, p: &Obs, now: u64) -> Resp {
    let host = format!("127.0.0.1:{PORT}");
    let auth = format!("Bearer {TOKEN}");
    let h = hdrs(Some(&host), None, Some(&auth), Some(TOKEN));
    let r = Rq::new("GET", target, h);
    s.handle_request(&r, ctx, p, now)
}

fn error_of(resp: &Resp) -> WebDashboardErrorObject {
    serde_json::from_str(&resp.body).expect("error json")
}

fn expect_err(resp: &Resp, kind: K, detail: Option<D>) {
    let e = error_of(resp);
    assert_eq!(e.validate(), Ok(()));
    assert_eq!(
        (e.kind(), e.detail(), e.status),
        (kind, detail, kind.http_status())
    );
    assert_eq!(e.message, kind.message());
    assert_eq!(resp.status, kind.http_status());
    assert_eq!(resp.headers.content_type, WEB_DASHBOARD_ERROR_CONTENT_TYPE);
    assert_eq!(resp.headers.cache_control, "no-store");
}

fn round<T>(v: T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let text = serde_json::to_string(&v).expect("encode");
    let back: T = serde_json::from_str(&text).expect("decode");
    assert_eq!(back, v);
    back
}

struct Sensitive;

impl WebDashboardObservationProvider for Sensitive {
    fn observe(&self, route: Route, _: &Query) -> Outcome {
        let value = match route {
            Route::SnapshotPage => json!({
                "page": "snapshot", "captured_at_ms": 1000, "cpu_usage_pct": 42.5,
                "memory_used_bytes": 1024, "memory_total_bytes": null, "process_count": 3,
                "load_average_1m": 0.75, "host_label": HOST,
                "note": format!("owner=alice key={SECRET} ip={IP} mac {MAC}"),
                "top_processes": [{
                    "pid": 42, "start_token": 7, "name": "worker",
                    "executable": "/home/<user>/bin/worker",
                    "command_line": format!("worker --key={SECRET} --password={PW}"),
                    "owner": "alice", "cpu_usage_pct": 12.5, "memory_bytes": 2048
                }],
                "truncated": false
            }),
            Route::HistoryPage => json!({
                "page": "history", "metric": "cpu-usage-pct",
                "points": [{"observed_at_ms": 1000, "value": 12.5}, {"observed_at_ms": 2000, "value": null}],
                "truncated": false
            }),
            Route::HealthPage => json!({
                "page": "health", "captured_at_ms": 1000, "score": 91, "grade": "good",
                "findings": [{"code": "thermal", "summary": format!("at /home/<user>/log mac {MAC}")}],
                "truncated": false
            }),
            _ => unreachable!("asset routes do not call the provider"),
        };
        Outcome::Observed { payload: pp(value) }
    }
}

struct Unavailable;

impl WebDashboardObservationProvider for Unavailable {
    fn observe(&self, _: Route, _: &Query) -> Outcome {
        Outcome::Unavailable {
            state: DiagnosticEvidenceState::PermissionDenied,
            reason: WebDashboardUnavailableReason::PermissionRequired,
        }
    }
}

struct Mismatch;

impl WebDashboardObservationProvider for Mismatch {
    fn observe(&self, _: Route, _: &Query) -> Outcome {
        Outcome::Observed {
            payload: pp(json!({"page": "snapshot", "top_processes": [], "truncated": false})),
        }
    }
}

struct Large;

impl WebDashboardObservationProvider for Large {
    fn observe(&self, _: Route, _: &Query) -> Outcome {
        let rows: Vec<Value> = (0..MAX_WEB_DASHBOARD_ROWS)
            .map(|i| json!({"pid": 1000 + i as u32, "start_token": i + 1, "name": "worker"}))
            .collect();
        Outcome::Observed {
            payload: pp(json!({"page": "snapshot", "top_processes": rows, "truncated": false})),
        }
    }
}

#[rustfmt::skip]
#[test]
fn default_off_requires_consent_and_disables_cleanly() {
    let default_config = Cfg::default();
    assert!(!default_config.enabled);
    assert_eq!(default_config.consent, Consent::NotRequested);
    assert_eq!(default_config.bind, None);
    assert_eq!(default_config.validate(), Ok(()));

    let mut off = Svc::new(default_config).expect("valid");
    assert!(!off.is_enabled());
    let st = off.status();
    assert_eq!((st.enabled, st.session_active, st.started_at_ms, st.bind), (false, false, None, None));
    assert_eq!(st.active_requests, 0);
    assert_eq!(st.max_concurrent_requests, DEFAULT_WEB_DASHBOARD_CONCURRENT_REQUESTS);
    let resp = get(&mut off, "/", &Sensitive, 500);
    expect_err(&resp, K::Disabled, None);
    let e = off.audit().entries().last().expect("audit");
    assert_eq!((e.recorded_at_ms, e.route, e.outcome), (500, Some(Route::SnapshotPage), O::Disabled));
    assert_eq!((e.result_size_bytes, e.detail, e.client_class), (0, None, WebDashboardClientClass::LocalTool));
    assert_eq!(e.query_digest_sha256.len(), 64);
    assert_eq!(off.enable(100, Some(Tok::new(TOKEN).expect("tok"))), Err(Ce::ConsentRequired));

    let mut s = Svc::new(config()).expect("valid");
    assert_eq!(s.enable(100, Some(Tok::new(TOKEN).expect("tok"))), Err(Ce::ConsentRequired));
    assert!(!s.is_enabled());
    assert_eq!(s.grant_consent(110), Ev::ConsentGranted { decided_at_ms: 110 });
    assert!(s.config().consent.is_granted());
    assert_eq!(s.config().consent.decided_at_ms(), Some(110));
    assert!(!s.is_enabled(), "consent alone must not enable");
    assert_eq!(s.enable(120, None), Err(Ce::TokenRequired));
    assert!(!s.is_enabled());
    assert_eq!(s.enable(120, Some(Tok::new(TOKEN).expect("tok"))), Ok(Ev::Enabled { at_ms: 120 }));
    let st = s.status();
    assert!(s.is_enabled() && st.enabled && st.session_active);
    assert_eq!((st.started_at_ms, st.bind.as_ref().map(Bind::port)), (Some(120), Some(PORT)));
    assert!(!format!("{s:?}").contains(TOKEN), "debug leaks token");
    let resp = get(&mut s, "/", &Sensitive, 130);
    assert_eq!(resp.status, 200);
    assert_eq!(s.disable(140), Ev::Disabled { at_ms: 140 });
    assert!(!s.is_enabled() && !s.status().session_active);
    assert_eq!(s.status().started_at_ms, None);
    expect_err(&get(&mut s, "/", &Sensitive, 150), K::Disabled, None);
    assert_eq!(s.decline_consent(160), Ev::ConsentDeclined { decided_at_ms: 160 });
    assert!(s.config().consent.is_declined());
    assert_eq!(s.enable(170, Some(Tok::new(TOKEN).expect("tok"))), Err(Ce::ConsentDeclined));
    s.grant_consent(180);
    assert!(s.enable(190, Some(Tok::new(TOKEN).expect("tok"))).is_ok());
    s.decline_consent(200);
    assert!(!s.is_enabled());
}

#[rustfmt::skip]
#[test]
fn loopback_only_bind_config_and_token_lifecycle() {
    let v4 = Bind::new("127.0.0.1", 8080).expect("v4");
    assert_eq!((v4.host(), v4.port(), v4.is_ipv6()), ("127.0.0.1", 8080, false));
    let v6 = Bind::new("  ::1 ", 8080).expect("v6");
    assert_eq!((v6.host(), v6.is_ipv6()), ("::1", true));
    for bad in ["0.0.0.0", "192.168.1.5", "127.0.0.2", "::", "fe80::1"] {
        assert_eq!(Bind::new(bad, 8080), Err(Ce::NonLoopbackAddress), "{bad}");
    }
    for bad in ["", "localhost", "127.0.0.1:8080", "example.com"] {
        assert_eq!(Bind::new(bad, 8080), Err(Ce::InvalidBindAddress), "{bad}");
    }
    for port in [0, 80, MIN_WEB_DASHBOARD_PORT - 1] {
        assert_eq!(Bind::new("127.0.0.1", port), Err(Ce::BindPortOutOfRange), "{port}");
    }
    assert!(Bind::new("127.0.0.1", MAX_WEB_DASHBOARD_PORT).is_ok());

    let mut cfg = config();
    cfg.bind = None;
    assert_eq!(cfg.validate(), Ok(()));
    cfg.bind = Some(Bind::new("::1", PORT).expect("ep"));
    assert_eq!(cfg.validate(), Ok(()));
    for v in [0, MAX_WEB_DASHBOARD_REQUEST_TIMEOUT_MS + 1] {
        let e = Cfg { request_timeout_ms: v, ..config() }.validate().expect_err("timeout");
        assert!(matches!(e, Ce::RequestTimeoutOutOfRange { .. }));
    }
    for v in [0, MAX_WEB_DASHBOARD_CONCURRENT_REQUESTS + 1] {
        let e = Cfg { max_concurrent_requests: v, ..config() }.validate().expect_err("conc");
        assert!(matches!(e, Ce::ConcurrencyOutOfRange { .. }));
    }
    for v in [MIN_WEB_DASHBOARD_OUTPUT_BYTES - 1, MAX_WEB_DASHBOARD_OUTPUT_BYTES + 1] {
        let e = Cfg { max_output_bytes: v, ..config() }.validate().expect_err("output");
        assert!(matches!(e, Ce::OutputLimitOutOfRange { .. }));
    }
    let enabled = Cfg { enabled: true, ..Cfg::default() };
    assert_eq!(enabled.validate(), Err(Ce::ConsentRequired));
    let declined = Cfg { enabled: true, consent: Consent::Declined { decided_at_ms: 1 }, ..config() };
    assert_eq!(declined.validate(), Err(Ce::ConsentDeclined));
    let granted = Cfg { enabled: true, consent: Consent::Granted { decided_at_ms: 1 }, ..config() };
    assert_eq!(granted.validate(), Ok(()));
    let no_bind = Cfg { enabled: true, consent: Consent::Granted { decided_at_ms: 1 }, ..Cfg::default() };
    assert_eq!(no_bind.validate(), Err(Ce::MissingBindAddress));

    let mut no_bind_svc = Svc::new(Cfg::default()).expect("valid");
    no_bind_svc.grant_consent(10);
    assert_eq!(no_bind_svc.enable(20, Some(Tok::new(TOKEN).expect("tok"))), Err(Ce::MissingBindAddress));
    assert!(!no_bind_svc.is_enabled());

    assert_eq!(Tok::new(""), Err(Ce::TokenRequired));
    assert_eq!(Tok::new("short"), Err(Ce::WeakToken));
    assert_eq!(Tok::new("has space inside token"), Err(Ce::TokenInvalidCharacters));
    assert_eq!(Tok::new("x".repeat(MAX_WEB_DASHBOARD_TOKEN_BYTES + 1)), Err(Ce::TokenTooLong));
    let token = Tok::new(TOKEN).expect("token");
    assert_eq!(format!("{token:?}"), "WebDashboardSessionToken(<redacted>)");
    assert!(!format!("{token:?}").contains(TOKEN));

    let bind = Bind::new("127.0.0.1", PORT).expect("bind");
    let host = format!("127.0.0.1:{PORT}");
    let auth = format!("Bearer {TOKEN}");
    let ok = hdrs(Some(&host), None, Some(&auth), Some(TOKEN));
    assert!(validate_web_dashboard_headers(&bind, Some(&token), &ok).is_ok());
    assert_eq!(validate_web_dashboard_headers(&bind, None, &ok), Err(E::unauthorized(D::TokenRetired)));

    let mut s = running();
    assert_eq!(get(&mut s, "/", &Sensitive, 10).status, 200);
    s.disable(15);
    let fresh = Tok::new(OTHER).expect("fresh");
    assert!(s.enable(20, Some(fresh)).is_ok());
    expect_err(&get(&mut s, "/", &Sensitive, 30), K::Unauthorized, Some(D::TokenInvalid));
    let new_auth = format!("Bearer {OTHER}");
    let h = hdrs(Some(&host), None, Some(&new_auth), Some(OTHER));
    assert_eq!(send_with(&mut s, "GET", "/", h, &Sensitive, 40).status, 200);
    let audit = serde_json::to_string(s.audit()).expect("audit");
    assert!(!audit.contains(TOKEN) && !audit.contains(OTHER));
}

#[rustfmt::skip]
#[test]
fn header_baseline_host_origin_csrf_cors_and_token() {
    let bind = Bind::new("127.0.0.1", PORT).expect("bind");
    let token = Tok::new(TOKEN).expect("token");
    let active = Some(&token);
    let host = format!("127.0.0.1:{PORT}");
    let origin = format!("http://127.0.0.1:{PORT}");
    let auth = format!("Bearer {TOKEN}");
    let check = |h: &str, o: Option<&str>, a: Option<&str>, c: Option<&str>| {
        validate_web_dashboard_headers(&bind, active, &hdrs(Some(h), o, a, c))
    };
    assert!(check(&host, Some(&origin), Some(&auth), Some(TOKEN)).is_ok());
    for name in ["localhost", "[::1]"] {
        let h = format!("{name}:{PORT}");
        let o = format!("http://{name}:{PORT}");
        assert!(check(&h, Some(&o), Some(&auth), Some(TOKEN)).is_ok());
    }
    let host_err = E::unauthorized(D::HostNotAllowed);
    let other_port = format!("127.0.0.1:{}", PORT + 1);
    let evil = format!("evil.example:{PORT}");
    let wildcard = format!("0.0.0.0:{PORT}");
    for h in ["127.0.0.1", other_port.as_str(), evil.as_str(), wildcard.as_str()] {
        assert_eq!(check(h, Some(&origin), Some(&auth), Some(TOKEN)), Err(host_err), "{h}");
    }
    let no_host = hdrs(None, Some(&origin), Some(&auth), Some(TOKEN));
    assert_eq!(validate_web_dashboard_headers(&bind, active, &no_host), Err(host_err));
    let origin_err = E::unauthorized(D::OriginNotAllowed);
    let https = format!("https://127.0.0.1:{PORT}");
    let cross = format!("http://127.0.0.1:{}", PORT + 1);
    for o in [https.as_str(), "http://evil.example", cross.as_str(), "null"] {
        assert_eq!(check(&host, Some(o), Some(&auth), Some(TOKEN)), Err(origin_err), "{o}");
    }
    let preflight = Hdrs { access_control_request_method: Some("GET"), ..hdrs(Some(&host), None, Some(&auth), Some(TOKEN)) };
    assert_eq!(validate_web_dashboard_headers(&bind, active, &preflight), Err(E::denied(D::CorsNotAllowed)));
    let cross_site = Hdrs { sec_fetch_site: Some("cross-site"), ..hdrs(Some(&host), None, Some(&auth), Some(TOKEN)) };
    assert_eq!(validate_web_dashboard_headers(&bind, active, &cross_site), Err(E::denied(D::FetchSiteNotAllowed)));
    for site in ["same-origin", "none"] {
        let h = Hdrs { sec_fetch_site: Some(site), ..hdrs(Some(&host), None, Some(&auth), Some(TOKEN)) };
        assert!(validate_web_dashboard_headers(&bind, active, &h).is_ok());
    }
    let missing = E::unauthorized(D::TokenMissing);
    assert_eq!(check(&host, None, None, Some(TOKEN)), Err(missing));
    let invalid = E::unauthorized(D::TokenInvalid);
    let wrong = format!("Bearer {OTHER}");
    for a in ["Basic", wrong.as_str(), "Bearer ", "bearer token"] {
        assert_eq!(check(&host, None, Some(a), Some(TOKEN)), Err(invalid), "{a}");
    }
    let csrf_missing = E::unauthorized(D::CsrfTokenMissing);
    assert_eq!(check(&host, None, Some(&auth), None), Err(csrf_missing));
    assert_eq!(check(&host, None, Some(&auth), Some("")), Err(csrf_missing));
    assert_eq!(check(&host, None, Some(&auth), Some(OTHER)), Err(E::unauthorized(D::CsrfTokenInvalid)));
    let cookie = format!("theme=dark; tf_session={TOKEN}");
    let c = Hdrs { cookie: Some(&cookie), ..hdrs(Some(&host), None, None, Some(TOKEN)) };
    assert!(validate_web_dashboard_headers(&bind, active, &c).is_ok());
    let bad_cookie = format!("tf_session={OTHER}");
    let c = Hdrs { cookie: Some(&bad_cookie), ..hdrs(Some(&host), None, None, Some(TOKEN)) };
    assert_eq!(validate_web_dashboard_headers(&bind, active, &c), Err(invalid));
    let dup_cookie = format!("tf_session={TOKEN}; tf_session={TOKEN}");
    let c = Hdrs { cookie: Some(&dup_cookie), ..hdrs(Some(&host), None, None, Some(TOKEN)) };
    assert_eq!(validate_web_dashboard_headers(&bind, active, &c), Err(invalid));
    let empty_cookie = "tf_session=".to_owned();
    let c = Hdrs { cookie: Some(&empty_cookie), ..hdrs(Some(&host), None, None, Some(TOKEN)) };
    assert_eq!(validate_web_dashboard_headers(&bind, active, &c), Err(invalid));
    let other_cookie = "theme=dark".to_owned();
    let c = Hdrs { cookie: Some(&other_cookie), ..hdrs(Some(&host), None, None, Some(TOKEN)) };
    assert_eq!(validate_web_dashboard_headers(&bind, active, &c), Err(missing));

    assert_eq!(classify_client(&hdrs(Some(&host), Some(&origin), None, None)), WebDashboardClientClass::Browser);
    assert_eq!(classify_client(&hdrs(Some(&host), None, Some(&auth), None)), WebDashboardClientClass::LocalTool);
    assert_eq!(classify_client(&hdrs(Some(&host), None, None, None)), WebDashboardClientClass::Unknown);
    assert_eq!(WebDashboardClientClass::Browser.stable_code(), "browser");
    assert_eq!(WebDashboardClientClass::LocalTool.stable_code(), "local_tool");
    assert_eq!(WebDashboardClientClass::Unknown.stable_code(), "unknown");
    assert_eq!(WEB_DASHBOARD_CSRF_HEADER, "x-taskforest-csrf");
    assert_eq!(WEB_DASHBOARD_SESSION_COOKIE, "tf_session");
    assert!(is_loopback_authority(&host, PORT) && !is_loopback_authority(&host, PORT + 1));
    assert!(is_same_origin(&origin, PORT) && !is_same_origin(&https, PORT));

    let mut s = running();
    assert_eq!(get(&mut s, "/", &Sensitive, 10).status, 200);
    let resp = send_with(&mut s, "GET", "/", hdrs(Some(&evil), Some(&origin), Some(&auth), Some(TOKEN)), &Sensitive, 20);
    expect_err(&resp, K::Unauthorized, Some(D::HostNotAllowed));
    let resp = send_with(&mut s, "GET", "/", hdrs(Some(&host), Some("http://evil.example"), Some(&auth), Some(TOKEN)), &Sensitive, 30);
    expect_err(&resp, K::Unauthorized, Some(D::OriginNotAllowed));
    let resp = send_with(&mut s, "GET", "/", preflight, &Sensitive, 40);
    expect_err(&resp, K::Denied, Some(D::CorsNotAllowed));
    let resp = send_with(&mut s, "GET", "/", hdrs(Some(&host), None, None, Some(TOKEN)), &Sensitive, 50);
    expect_err(&resp, K::Unauthorized, Some(D::TokenMissing));
    let resp = send_with(&mut s, "GET", "/", hdrs(Some(&host), None, Some(&wrong), Some(TOKEN)), &Sensitive, 60);
    expect_err(&resp, K::Unauthorized, Some(D::TokenInvalid));
    let resp = send_with(&mut s, "GET", "/", hdrs(Some(&host), None, Some(&auth), None), &Sensitive, 70);
    expect_err(&resp, K::Unauthorized, Some(D::CsrfTokenMissing));
    let e = s.audit().entries().last().expect("audit");
    assert_eq!((e.outcome, e.detail, e.result_size_bytes), (O::Unauthorized, Some(D::CsrfTokenMissing), 0));
    let resp = send_with(&mut s, "POST", "/", hdrs(Some(&host), None, Some(&auth), Some(TOKEN)), &Sensitive, 80);
    expect_err(&resp, K::Denied, Some(D::MethodNotAllowed));
    let audit = serde_json::to_string(s.audit()).expect("audit");
    for secret in [TOKEN, OTHER, PW, SECRET, IP, MAC, HOST] {
        assert!(!audit.contains(secret), "audit leaked {secret}");
    }
}

#[rustfmt::skip]
#[test]
fn route_whitelist_assets_and_traversal_rejected() {
    let registry = route_registry();
    assert_eq!(registry.len(), Route::ALL.len());
    let names: Vec<&str> = registry.iter().map(|d| d.route.stable_code()).collect();
    assert_eq!(names.join(","), "snapshot_page,history_page,health_page,asset_stylesheet,asset_script");
    for d in &registry {
        assert!(d.read_only);
        assert_eq!(d.method, WebDashboardMethod::Get);
        assert_eq!(d.method.stable_code(), "GET");
        assert_eq!(d.schema_version, WEB_DASHBOARD_ROUTE_SCHEMA_VERSION);
        assert!(d.schema_id.starts_with("taskforest.local-web-dashboard.route."));
        assert!(d.schema_id.ends_with(".v1"));
        assert_eq!(Route::parse_path(&d.path).expect("path"), d.route);
        assert_eq!(d.route.descriptor(), *d);
        assert!(d.content_type == WEB_DASHBOARD_PAGE_CONTENT_TYPE || WEB_DASHBOARD_ASSET_CONTENT_TYPES.contains(&d.content_type.as_str()));
    }
    let forbidden = "write kill terminate delete exec shell remote credential secret token stop restart control";
    for marker in forbidden.split(' ') {
        assert!(names.iter().all(|n| !n.contains(marker)), "{marker}");
    }
    for path in ["/kill", "/api/processes/42/kill", "/shell", "/service/restart", "/api/write", "/shutdown", "/process/stop"] {
        assert_eq!(Route::parse_path(path), Err(E::route_not_found()), "{path}");
    }
    let invalid = E::invalid(D::InvalidPath);
    for path in ["", "history", "//etc/passwd", "/assets/../secret", "/assets/..%2fapp.css", "/assets/%2e%2e/app.css", "/assets/app.css%00", "/assets\\app.css", "/assets/app.css?x=1", "/assets/app.css#frag", "/ assets/app.css"] {
        assert_eq!(Route::parse_path(path), Err(invalid), "{path:?}");
    }
    assert_eq!(Route::parse_path("/assets/./app.css"), Err(E::route_not_found()));
    assert_eq!(WebDashboardMethod::ALL.len(), 1);
    assert_eq!(WebDashboardMethod::parse("GET"), Some(WebDashboardMethod::Get));
    for m in ["POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS", "get"] {
        assert_eq!(WebDashboardMethod::parse(m), None, "{m}");
    }
    for asset in WebDashboardAsset::ALL {
        let d = asset.descriptor();
        assert_eq!(d.asset, asset);
        assert_eq!(d.path, asset.path());
        assert_eq!(d.content_type, asset.content_type());
        assert_eq!(d.size_bytes, asset.body().len());
        assert!(d.size_bytes > 0 && d.size_bytes <= MAX_WEB_DASHBOARD_ASSET_BYTES);
        assert_eq!(d.content_digest_sha256.len(), 64);
        assert!(d.content_digest_sha256.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(WEB_DASHBOARD_ASSET_CONTENT_TYPES.contains(&d.content_type.as_str()));
        assert_eq!(Route::parse_path(&d.path).expect("route").asset(), Some(asset));
        assert!(!asset.body().contains("http://") && !asset.body().contains("https://"));
        assert!(!asset.body().contains("eval("));
    }
    assert_eq!(WebDashboardAsset::Stylesheet.path(), "/assets/app.css");
    assert_eq!(WebDashboardAsset::Script.path(), "/assets/app.js");
    assert_eq!(WEB_DASHBOARD_ASSET_CONTENT_TYPES.len(), 2);

    let mut s = running();
    let resp = get(&mut s, "/assets/app.css", &Sensitive, 10);
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body, WEB_DASHBOARD_STYLESHEET_BODY);
    assert_eq!(resp.headers.content_type, "text/css; charset=utf-8");
    assert_eq!(resp.headers.cache_control, "no-store");
    let resp = get(&mut s, "/assets/app.js", &Sensitive, 20);
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body, WEB_DASHBOARD_SCRIPT_BODY);
    assert_eq!(resp.headers.content_type, "text/javascript; charset=utf-8");
    let e = s.audit().entries().last().expect("audit");
    assert_eq!((e.route, e.outcome), (Some(Route::AssetScript), O::Success));
    expect_err(&get(&mut s, "/assets/../secret", &Sensitive, 30), K::InvalidSchema, Some(D::InvalidPath));
    expect_err(&get(&mut s, "/kill", &Sensitive, 40), K::RouteNotFound, None);
}

#[rustfmt::skip]
#[test]
fn query_validation_and_bounds() {
    assert_eq!(parse_query_string(""), Ok(Vec::new()));
    let params = parse_query_string("metric=cpu-usage-pct&limit=4").expect("parse");
    assert_eq!(params, vec![
        WebDashboardQueryParam { name: "metric".to_owned(), value: "cpu-usage-pct".to_owned() },
        WebDashboardQueryParam { name: "limit".to_owned(), value: "4".to_owned() },
    ]);
    let q = validate_route_query(Route::HistoryPage, &params).expect("valid");
    assert_eq!(q, Query::History(WebDashboardHistoryQuery { metric: HistoryMetric::CpuUsagePct, limit: 4, since_ms: None, until_ms: None }));
    let p = parse_query_string("metric=memory-used-pct&since_ms=10&until_ms=20").expect("parse");
    let q = validate_route_query(Route::HistoryPage, &p).expect("valid");
    assert_eq!(q, Query::History(WebDashboardHistoryQuery { metric: HistoryMetric::MemoryUsedPct, limit: DEFAULT_WEB_DASHBOARD_HISTORY_LIMIT, since_ms: Some(10), until_ms: Some(20) }));
    assert_eq!(validate_route_query(Route::SnapshotPage, &[]).expect("none"), Query::None);
    assert_eq!(validate_route_query(Route::HealthPage, &[]).expect("none"), Query::None);
    let bad = |raw: &str, detail: D| {
        let err = match parse_query_string(raw).and_then(|p| validate_route_query(Route::HistoryPage, &p)) {
            Ok(_) => panic!("accepted {raw:?}"),
            Err(e) => e,
        };
        assert_eq!((err.kind(), err.detail()), (K::InvalidSchema, Some(detail)), "{raw:?}");
    };
    bad("", D::MissingQueryParameter);
    bad("metric=", D::MissingQueryParameter);
    bad("metric=bad", D::InvalidQueryValue);
    bad("metric=cpu-usage-pct&limit=0", D::InvalidQueryValue);
    bad("metric=cpu-usage-pct&limit=257", D::InvalidQueryValue);
    bad("metric=cpu-usage-pct&limit=abc", D::InvalidQueryValue);
    bad("metric=cpu-usage-pct&since_ms=20&until_ms=10", D::InvalidQueryValue);
    bad("metric=cpu-usage-pct&extra=1", D::UnknownQueryParameter);
    bad("metric=cpu-usage-pct&metric=memory-used-pct", D::InvalidQuery);
    bad("metric=cpu%2Dusage", D::InvalidQuery);
    bad("metric=cpu-usage-pct&x=%20", D::InvalidQuery);
    bad("=value", D::InvalidQuery);
    let snapshot_param = parse_query_string("metric=cpu-usage-pct").expect("parse");
    let err = validate_route_query(Route::SnapshotPage, &snapshot_param).expect_err("snapshot");
    assert_eq!(err.detail(), Some(D::UnknownQueryParameter));
    let many: Vec<WebDashboardQueryParam> = (0..=MAX_WEB_DASHBOARD_QUERY_PARAMS)
        .map(|i| WebDashboardQueryParam { name: format!("p{i}"), value: "1".to_owned() })
        .collect();
    let err = validate_route_query(Route::HistoryPage, &many).expect_err("many");
    assert_eq!(err.detail(), Some(D::InvalidQuery));
    let oversized_query = format!("metric=cpu-usage-pct&x={}", "a".repeat(MAX_WEB_DASHBOARD_QUERY_BYTES));
    let err = parse_query_string(&oversized_query).expect_err("oversized");
    assert_eq!(err.detail(), Some(D::InvalidQuery));

    let mut s = running();
    let resp = get(&mut s, "/history?metric=cpu-usage-pct&limit=4", &Sensitive, 10);
    assert_eq!(resp.status, 200);
    assert_eq!(resp.route, Some(Route::HistoryPage));
    expect_err(&get(&mut s, "/?x=1", &Sensitive, 20), K::InvalidSchema, Some(D::UnknownQueryParameter));
    expect_err(&get(&mut s, "/history", &Sensitive, 30), K::InvalidSchema, Some(D::MissingQueryParameter));
    let resp = get(&mut s, "/history?metric=topsecretmetric", &Sensitive, 40);
    expect_err(&resp, K::InvalidSchema, Some(D::InvalidQueryValue));
    assert!(!resp.body.contains("topsecretmetric"));
    let e = s.audit().entries().last().expect("audit");
    assert_eq!((e.route, e.outcome, e.detail), (Some(Route::HistoryPage), O::InvalidSchema, Some(D::InvalidQueryValue)));
    let audit = serde_json::to_string(s.audit()).expect("audit");
    assert!(!audit.contains("topsecretmetric"));
    let long = format!("/history?metric=cpu-usage-pct&pad={}", "a".repeat(MAX_WEB_DASHBOARD_REQUEST_TARGET_CHARS));
    expect_err(&get(&mut s, &long, &Sensitive, 50), K::OverLimit, Some(D::OversizedRequest));
    expect_err(&get(&mut s, "history", &Sensitive, 60), K::InvalidSchema, Some(D::MalformedRequest));
}

#[rustfmt::skip]
#[test]
fn dispatch_redaction_headers_and_missing_values() {
    let mut s = running();
    let resp = get(&mut s, "/", &Sensitive, 1_000);
    assert_eq!(resp.status, 200);
    assert_eq!(resp.route, Some(Route::SnapshotPage));
    assert_eq!(resp.headers, WebDashboardResponseHeaders::for_page());
    assert_eq!(resp.headers.content_type, WEB_DASHBOARD_PAGE_CONTENT_TYPE);
    assert_eq!(resp.headers.cache_control, "no-store");
    assert_eq!(resp.headers.x_content_type_options, "nosniff");
    assert_eq!(resp.headers.referrer_policy, "no-referrer");
    assert_eq!(resp.headers.x_frame_options, "DENY");
    assert_eq!(resp.headers.cross_origin_resource_policy, "same-origin");
    assert!(resp.headers.content_security_policy.contains("default-src 'none'"));
    assert!(resp.headers.content_security_policy.contains("frame-ancestors 'none'"));
    assert!(resp.headers.content_security_policy.contains("connect-src 'none'"));
    let header_json = serde_json::to_string(&resp.headers).expect("headers");
    assert!(!header_json.to_ascii_lowercase().contains("access-control"));
    assert!(!header_json.contains('*'));
    let body = &resp.body;
    assert!(body.starts_with("<!DOCTYPE html>"));
    assert!(body.contains("id=\"tf-data\""));
    assert!(body.contains("\"schema_version\":1"));
    assert!(body.contains("\"redaction\":\"default_excludes_sensitive\""));
    assert!(body.contains("\"status\":\"observed\""));
    assert!(body.contains("\"page\":\"snapshot\""));
    assert!(body.contains("\"memory_total_bytes\":null"));
    assert!(body.contains("\"cpu_usage_pct\":42.5"));
    for marker in ["<redacted-host>", "<redacted-args>", "<redacted-user>", "<redacted-path>", "<redacted-secret>", "<redacted-mac>"] {
        assert!(body.contains(&esc(marker)), "missing {marker}");
    }
    for secret in SENSITIVE {
        assert!(!body.contains(secret), "snapshot leaked {secret}");
    }
    assert!(!body.contains(TOKEN));
    let e = s.audit().entries().last().expect("audit");
    assert_eq!((e.route, e.outcome, e.detail, e.recorded_at_ms), (Some(Route::SnapshotPage), O::Success, None, 1_000));
    assert_eq!(e.result_size_bytes, body.len());

    let resp = get(&mut s, "/history?metric=cpu-usage-pct&limit=4", &Sensitive, 1_010);
    assert_eq!(resp.status, 200);
    assert!(resp.body.contains("\"page\":\"history\""));
    assert!(resp.body.contains("\"metric\":\"cpu-usage-pct\""));
    assert!(resp.body.contains("\"value\":12.5"));
    assert!(resp.body.contains("\"value\":null"));
    assert_eq!(resp.headers.content_type, WEB_DASHBOARD_PAGE_CONTENT_TYPE);
    let e = s.audit().entries().last().expect("audit");
    assert_eq!((e.route, e.outcome), (Some(Route::HistoryPage), O::Success));
    assert!(!serde_json::to_string(s.audit()).expect("audit").contains("metric=cpu-usage-pct"));

    let resp = get(&mut s, "/health", &Sensitive, 1_020);
    assert_eq!(resp.status, 200);
    assert!(resp.body.contains("\"page\":\"health\""));
    assert!(resp.body.contains("\"score\":91"));
    assert!(resp.body.contains(&esc("<redacted-path>")));
    assert!(resp.body.contains(&esc("<redacted-mac>")));
    for secret in SENSITIVE {
        assert!(!resp.body.contains(secret), "health leaked {secret}");
    }

    let resp = get(&mut s, "/", &Unavailable, 1_030);
    assert_eq!(resp.status, 200);
    assert!(resp.body.contains("\"status\":\"unavailable\""));
    assert!(resp.body.contains("\"state\":\"permission_denied\""));
    assert!(resp.body.contains("\"reason\":\"permission_required\""));
    assert!(!resp.body.contains("\"payload\""));
    assert!(!resp.body.contains("cpu_usage_pct"));
    let e = s.audit().entries().last().expect("audit");
    assert_eq!(e.outcome, O::Unavailable);
    assert!(e.result_size_bytes > 0);

    expect_err(&get(&mut s, "/history?metric=cpu-usage-pct", &Mismatch, 1_040), K::InvalidSchema, Some(D::PayloadRouteMismatch));

    let payload = pp(json!({
        "page": "snapshot", "cpu_usage_pct": 42.5, "host_label": HOST,
        "note": format!("owner=alice key={SECRET} ip={IP} mac {MAC}"),
        "top_processes": [{
            "pid": 42, "start_token": 7, "name": "worker",
            "executable": "/home/<user>/bin/worker",
            "command_line": format!("worker --key={SECRET} --password={PW}"),
            "owner": "alice", "cpu_usage_pct": 12.5, "memory_bytes": 2048
        }],
        "truncated": false
    }));
    assert_eq!(payload.route(), Route::SnapshotPage);
    assert_eq!(payload.row_count(), 1);
    let redacted = payload.clone().redacted(McpRedactionPolicy::default());
    let text = serde_json::to_string(&redacted).expect("json");
    for secret in SENSITIVE {
        assert!(!text.contains(secret), "payload leaked {secret}");
    }
    for marker in ["<redacted-host>", "<redacted-args>", "<redacted-user>", "<redacted-path>", "<redacted-secret>", "<redacted-mac>"] {
        assert!(text.contains(marker), "payload missing {marker}: {text}");
    }
    assert!(text.contains("\"memory_total_bytes\":null"));
    let mut rows: Vec<WebDashboardProcessRow> = (0..(MAX_WEB_DASHBOARD_ROWS + 5))
        .map(|i| WebDashboardProcessRow { pid: 100 + i as u32, start_token: None, name: "p".to_owned(), executable: None, command_line: None, owner: None, cpu_usage_pct: None, memory_bytes: None })
        .collect();
    rows.truncate(MAX_WEB_DASHBOARD_ROWS + 5);
    let big = WebDashboardPagePayload::Snapshot(SnapshotPagePayload {
        captured_at_ms: None, cpu_usage_pct: Some(f64::NAN), memory_used_bytes: None, memory_total_bytes: None,
        process_count: None, load_average_1m: Some(f64::INFINITY), host_label: None, note: None,
        top_processes: rows, truncated: false,
    });
    let capped = big.redacted(McpRedactionPolicy::default());
    assert_eq!(capped.row_count(), MAX_WEB_DASHBOARD_ROWS);
    let Value::Object(map) = serde_json::to_value(&capped).expect("value") else { panic!("object") };
    assert_eq!(map.get("truncated"), Some(&Value::Bool(true)));
    assert_eq!(map.get("cpu_usage_pct"), Some(&Value::Null));
    assert_eq!(map.get("load_average_1m"), Some(&Value::Null));
    let mut trunc = capped.clone();
    trunc.truncate_rows(3);
    assert_eq!(trunc.row_count(), 3);
}

#[rustfmt::skip]
#[test]
fn budget_concurrency_timeout_and_output_limits() {
    let b = WebDashboardRequestBudget::new(0, None);
    assert_eq!(b.timeout_ms, MIN_WEB_DASHBOARD_REQUEST_TIMEOUT_MS);
    assert_eq!(b.check_at(0), Ok(()));
    assert_eq!(b.check_at(1), Err(E::timeout(D::RequestTimeout)));
    let timeout_err = E::timeout(D::RequestTimeout);
    let b = WebDashboardRequestBudget::new(100, Some(40));
    assert_eq!(b.check_at(39), Ok(()));
    let cancel_err = E::canceled(D::CancellationRequested);
    assert_eq!(b.check_at(40), Err(cancel_err));
    assert_eq!(b.check_at(150), Err(cancel_err));
    let b = WebDashboardRequestBudget::new(100, Some(500));
    assert_eq!(b.check_at(99), Ok(()));
    assert_eq!(b.check_at(100), Err(timeout_err));
    let clamped = WebDashboardRequestBudget::new(u64::MAX, Some(u64::MAX));
    assert_eq!(clamped.timeout_ms, MAX_WEB_DASHBOARD_REQUEST_TIMEOUT_MS);
    assert_eq!(clamped.cancel_after_ms, Some(MAX_WEB_DASHBOARD_CANCEL_AFTER_MS));

    assert_eq!(WebDashboardConcurrencyBudget::new(0).limit(), MIN_WEB_DASHBOARD_CONCURRENT_REQUESTS);
    assert_eq!(WebDashboardConcurrencyBudget::new(usize::MAX).limit(), MAX_WEB_DASHBOARD_CONCURRENT_REQUESTS);
    let mut budget = WebDashboardConcurrencyBudget::new(2);
    let first = budget.try_acquire().expect("slot1");
    let second = budget.try_acquire().expect("slot2");
    assert_eq!(budget.active(), 2);
    assert_eq!(budget.try_acquire(), Err(E::over_limit(D::ConcurrencyLimit)));
    assert_eq!(budget.release(first), Ok(()));
    assert_eq!(budget.active(), 1);
    assert_eq!(budget.invalidate_all(), 1);
    assert_eq!((budget.active(), budget.generation()), (0, 1));
    assert_eq!(budget.release(second), Err(E::canceled(D::DisabledDuringCall)));
    let fresh = budget.try_acquire().expect("fresh");
    assert_eq!(budget.release(fresh), Ok(()));
    budget.set_limit(0);
    assert_eq!(budget.limit(), MIN_WEB_DASHBOARD_CONCURRENT_REQUESTS);

    let cfg = Cfg { request_timeout_ms: 500, max_concurrent_requests: 3, ..config() };
    let mut s = Svc::new(cfg).expect("valid");
    assert_eq!(s.status().max_concurrent_requests, 3);
    s.grant_consent(1);
    s.enable(2, Some(Tok::new(TOKEN).expect("tok"))).expect("enabled");
    let resp = send_at(&mut s, "/", &Ctx { elapsed_ms: 500, cancel_after_ms: None }, &Sensitive, 600);
    expect_err(&resp, K::Timeout, Some(D::RequestTimeout));
    let e = s.audit().entries().last().expect("audit");
    assert_eq!((e.outcome, e.detail, e.result_size_bytes), (O::Timeout, Some(D::RequestTimeout), 0));
    let resp = send_at(&mut s, "/", &Ctx { elapsed_ms: 100, cancel_after_ms: Some(100) }, &Sensitive, 700);
    expect_err(&resp, K::Canceled, Some(D::CancellationRequested));
    let resp = send_at(&mut s, "/", &Ctx { elapsed_ms: 499, cancel_after_ms: None }, &Sensitive, 800);
    assert_eq!(resp.status, 200);
    assert_eq!(s.status().active_requests, 0);

    let mut capped = Svc::new(Cfg { max_output_bytes: 2048, ..config() }).expect("valid");
    capped.grant_consent(1);
    capped.enable(2, Some(Tok::new(TOKEN).expect("tok"))).expect("enabled");
    let resp = get(&mut capped, "/", &Large, 100);
    assert_eq!(resp.status, 200);
    assert!(resp.body.len() <= 2048);
    assert!(resp.body.contains("\"truncated\":true"));
    let e = capped.audit().entries().last().expect("audit");
    assert_eq!(e.outcome, O::Success);
    assert_eq!(e.result_size_bytes, resp.body.len());

    let mut tiny = Svc::new(Cfg { max_output_bytes: MIN_WEB_DASHBOARD_OUTPUT_BYTES, ..config() }).expect("valid");
    tiny.grant_consent(1);
    tiny.enable(2, Some(Tok::new(TOKEN).expect("tok"))).expect("enabled");
    expect_err(&get(&mut tiny, "/", &Sensitive, 200), K::OverLimit, Some(D::OutputLimit));
    let e = tiny.audit().entries().last().expect("audit");
    assert_eq!((e.outcome, e.detail), (O::OverLimit, Some(D::OutputLimit)));
    expect_err(&get(&mut tiny, "/assets/app.css", &Sensitive, 210), K::OverLimit, Some(D::OutputLimit));
}

#[rustfmt::skip]
#[test]
fn audit_bounded_schema_negotiation_and_serde_round_trips() {
    assert_eq!(WEB_DASHBOARD_SERVICE_SCHEMA_ID, "taskforest.local-web-dashboard.v1");
    assert_eq!(WEB_DASHBOARD_CONFIG_SCHEMA_ID, "taskforest.local-web-dashboard-config.v1");
    assert_eq!(WEB_DASHBOARD_ROUTES_SCHEMA_ID, "taskforest.local-web-dashboard-routes.v1");
    assert_eq!(WEB_DASHBOARD_SERVICE_SCHEMA_VERSION, 1);
    assert_eq!(WEB_DASHBOARD_CONFIG_SCHEMA_VERSION, 1);
    assert_eq!(WEB_DASHBOARD_ROUTE_SCHEMA_VERSION, 1);
    assert_eq!(WEB_DASHBOARD_MIN_COMPATIBLE_SCHEMA_VERSION, 1);

    let mut codes = HashSet::new();
    let mut tokens = HashSet::new();
    let mut messages = HashSet::new();
    for kind in K::ALL {
        assert!(codes.insert(kind.http_status()));
        assert!(tokens.insert(kind.stable_code()));
        assert!(messages.insert(kind.message()));
        assert!(!kind.message().is_empty());
    }
    assert_eq!(K::ALL.len(), 9);
    let table = "disabled=503|unauthorized=401|invalid_schema=400|route_not_found=404|timeout=408|over_limit=413|denied=403|transport=500|canceled=409";
    for (kind, row) in K::ALL.into_iter().zip(table.split('|')) {
        let (token, code) = row.split_once('=').expect("row");
        assert_eq!(kind.stable_code(), token);
        assert_eq!(kind.http_status(), code.parse::<u16>().expect("code"));
    }
    let err = E::unauthorized(D::TokenInvalid);
    assert_eq!(err.stable_code(), "token_invalid");
    assert_eq!(err.kind(), K::Unauthorized);
    assert_eq!(err.detail(), Some(D::TokenInvalid));
    assert!(err.is_kind(K::Unauthorized));
    assert_eq!(format!("{err}"), "web dashboard request is not authorized (token_invalid)");
    assert!(!format!("{err}").contains(TOKEN));
    let wire = err.to_error_object();
    let back = round(wire.clone());
    assert_eq!(back.to_error(), err);
    assert_eq!(back.validate(), Ok(()));
    let mut tampered = wire.clone();
    tampered.status = 200;
    assert_eq!(tampered.validate(), Err(E::invalid(D::MalformedRequest)));
    let mut tampered = wire;
    tampered.message = "raw secret value".to_owned();
    assert_eq!(tampered.validate(), Err(E::invalid(D::MalformedRequest)));

    assert_eq!(negotiate_web_dashboard_schema(1, 1), WebDashboardSchemaCompatibility::Current);
    let newer = negotiate_web_dashboard_schema(2, 1);
    let older = negotiate_web_dashboard_schema(1, 3);
    let invalid = negotiate_web_dashboard_schema(0, 1);
    assert_eq!(newer, WebDashboardSchemaCompatibility::NewerIncompatible { found: 2, supported: 1 });
    assert_eq!(older, WebDashboardSchemaCompatibility::OlderCompatible { found: 1, supported: 3 });
    assert_eq!(invalid, WebDashboardSchemaCompatibility::InvalidVersion { found: 0 });
    assert!(older.is_compatible() && !newer.is_compatible() && !invalid.is_compatible());

    let default_config = Cfg::default();
    let json = default_config.to_persisted_json().expect("persist");
    assert!(json.contains("\"enabled\": false"));
    assert_eq!(Cfg::from_persisted_json(&json).expect("restore"), default_config);
    let mut bound = config();
    bound.consent = Consent::Granted { decided_at_ms: 5 };
    let bound_json = bound.to_persisted_json().expect("persist");
    assert_eq!(Cfg::from_persisted_json(&bound_json).expect("restore"), bound);
    let mut doc: Value = serde_json::from_str(&bound_json).expect("doc");
    doc["schema_version"] = json!(WEB_DASHBOARD_CONFIG_SCHEMA_VERSION + 1);
    let expected = Ce::UnsupportedSchemaVersion { found: WEB_DASHBOARD_CONFIG_SCHEMA_VERSION + 1, supported: WEB_DASHBOARD_CONFIG_SCHEMA_VERSION };
    assert_eq!(Cfg::from_persisted_json(&doc.to_string()), Err(expected));
    doc["schema_version"] = json!(WEB_DASHBOARD_CONFIG_SCHEMA_VERSION);
    doc["config"]["bind"]["host"] = json!("0.0.0.0");
    assert_eq!(Cfg::from_persisted_json(&doc.to_string()), Err(Ce::NonLoopbackAddress));
    let mut unknown: Value = serde_json::from_str(&json).expect("doc");
    unknown["unexpected"] = json!(true);
    assert_eq!(Cfg::from_persisted_json(&unknown.to_string()), Err(Ce::MalformedDocument));
    for bad in ["{not json", "[]"] {
        assert_eq!(Cfg::from_persisted_json(bad), Err(Ce::MalformedDocument));
    }
    let enabled = Cfg { enabled: true, consent: Consent::Granted { decided_at_ms: 1 }, ..config() };
    assert_eq!(enabled.validate(), Ok(()));
    assert_eq!(Svc::new(enabled.clone()).expect_err("autostart"), Ce::AutoStartForbidden);
    assert_eq!(enabled.to_persisted_json(), Err(Ce::AutoStartForbidden));
    let mut autostart: Value = serde_json::from_str(&json).expect("doc");
    autostart["config"]["enabled"] = json!(true);
    autostart["config"]["consent"] = json!({"state": "granted", "decided_at_ms": 1});
    autostart["config"]["bind"] = json!({"host": "127.0.0.1", "port": PORT});
    assert_eq!(Cfg::from_persisted_json(&autostart.to_string()).expect_err("autostart"), Ce::AutoStartForbidden);

    let mut s = running();
    let host = format!("127.0.0.1:{PORT}");
    let auth = format!("Bearer {TOKEN}");
    let h = hdrs(Some(&host), None, Some(&auth), Some(TOKEN));
    let r = Rq { schema_version: Some(1), ..Rq::new("GET", "/", h) };
    assert_eq!(s.handle_request(&r, &Ctx::default(), &Sensitive, 10).status, 200);
    let r = Rq { schema_version: Some(2), ..Rq::new("GET", "/", h) };
    let resp = s.handle_request(&r, &Ctx::default(), &Sensitive, 20);
    expect_err(&resp, K::InvalidSchema, Some(D::SchemaVersionUnsupported));
    let r = Rq { schema_version: Some(0), ..Rq::new("GET", "/", h) };
    let resp = s.handle_request(&r, &Ctx::default(), &Sensitive, 30);
    expect_err(&resp, K::InvalidSchema, Some(D::SchemaVersionUnsupported));

    let ok_resp = get(&mut s, "/", &Sensitive, 40);
    assert_eq!(round(ok_resp.clone()), ok_resp);
    let entry = s.audit().entries().last().expect("audit").clone();
    assert_eq!(round(entry.clone()), entry);
    let st = s.status();
    assert_eq!(round(st.clone()), st);
    let desc = Route::HistoryPage.descriptor();
    assert_eq!(round(desc.clone()), desc);
    let doc = WebDashboardPageDocument {
        schema_id: Route::SnapshotPage.schema_id().to_owned(),
        schema_version: WEB_DASHBOARD_ROUTE_SCHEMA_VERSION,
        route: Route::SnapshotPage,
        outcome: Outcome::Observed { payload: pp(json!({"page": "snapshot", "top_processes": [], "truncated": false})) },
        redaction: McpRedactionPolicy::default(),
    };
    assert_eq!(round(doc.clone()), doc);
    let payload = pp(json!({"page": "snapshot", "cpu_usage_pct": 1.5, "top_processes": [], "truncated": false}));
    assert_eq!(round(payload.clone()), payload);

    let mut s = running();
    for step in 0..(MAX_WEB_DASHBOARD_AUDIT_ENTRIES + 4) {
        assert_eq!(get(&mut s, "/", &Sensitive, step as u64).status, 200);
    }
    assert_eq!(s.audit().len(), MAX_WEB_DASHBOARD_AUDIT_ENTRIES);
    assert_eq!(s.status().audit_entries, MAX_WEB_DASHBOARD_AUDIT_ENTRIES);
    let entries = s.audit().entries();
    assert_eq!(entries[0].recorded_at_ms, 4);
    let last = MAX_WEB_DASHBOARD_AUDIT_ENTRIES - 1;
    assert_eq!(entries[last].recorded_at_ms, (MAX_WEB_DASHBOARD_AUDIT_ENTRIES + 3) as u64);
    let mut log = WebDashboardAuditLog::new(2);
    assert_eq!((log.capacity(), log.is_empty()), (2, true));
    for t in [10_u64, 20, 30] {
        let mut entry = entries[last].clone();
        entry.recorded_at_ms = t;
        log.record(entry);
    }
    assert_eq!((log.len(), log.entries()[0].recorded_at_ms, log.entries()[1].recorded_at_ms), (2, 20, 30));
    assert_eq!(WebDashboardAuditLog::new(0).capacity(), 1);
    assert_eq!(WebDashboardAuditLog::new(usize::MAX).capacity(), MAX_WEB_DASHBOARD_AUDIT_ENTRIES);

    let mut s = running();
    assert_eq!(get(&mut s, "/history?metric=cpu-usage-pct&limit=4", &Sensitive, 1_000).status, 200);
    assert_eq!(get(&mut s, "/history?metric=cpu-usage-pct&limit=5", &Sensitive, 1_001).status, 200);
    let entries = s.audit().entries();
    let a = &entries[entries.len() - 2];
    let b = &entries[entries.len() - 1];
    assert_ne!(a.query_digest_sha256, b.query_digest_sha256);
    assert_eq!(a.query_digest_sha256.len(), 64);
    assert!(a.query_digest_sha256.chars().all(|c| c.is_ascii_hexdigit()));
    let audit_text = serde_json::to_string(s.audit()).expect("audit");
    for raw in ["metric=", "limit=4", "limit=5", TOKEN] {
        assert!(!audit_text.contains(raw), "audit recorded raw {raw}");
    }
}
