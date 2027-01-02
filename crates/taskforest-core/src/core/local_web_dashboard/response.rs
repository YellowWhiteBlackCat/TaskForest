//! Typed HTTP response model, security headers, page document rendering and
//! bounded result fitting for the local web dashboard (OPS-0917).
//!
//! Every response carries `Cache-Control: no-store`, `X-Content-Type-Options:
//! nosniff`, a restrictive `Content-Security-Policy`, `Referrer-Policy:
//! no-referrer`, `X-Frame-Options: DENY` and `Cross-Origin-Resource-Policy:
//! same-origin`. No response ever carries a CORS allow-origin header.

use serde::{Deserialize, Serialize};

use super::config::{
    MAX_WEB_DASHBOARD_OUTPUT_BYTES, MIN_WEB_DASHBOARD_OUTPUT_BYTES,
    WEB_DASHBOARD_ROUTE_SCHEMA_VERSION,
};
use super::error::{WebDashboardError, WebDashboardErrorDetail};
use super::payload::WebDashboardProviderOutcome;
use super::routes::{
    MAX_WEB_DASHBOARD_ASSET_BYTES, WEB_DASHBOARD_ERROR_CONTENT_TYPE,
    WEB_DASHBOARD_PAGE_CONTENT_TYPE, WebDashboardAsset, WebDashboardRoute,
};
use crate::core::mcp_service::McpRedactionPolicy;

/// `Cache-Control` value for every dashboard response.
pub const WEB_DASHBOARD_CACHE_CONTROL: &str = "no-store";
/// `X-Content-Type-Options` value for every dashboard response.
pub const WEB_DASHBOARD_CONTENT_TYPE_OPTIONS: &str = "nosniff";
/// `Referrer-Policy` value for every dashboard response.
pub const WEB_DASHBOARD_REFERRER_POLICY: &str = "no-referrer";
/// `X-Frame-Options` value for every dashboard response.
pub const WEB_DASHBOARD_FRAME_OPTIONS: &str = "DENY";
/// `Cross-Origin-Resource-Policy` value for every dashboard response.
pub const WEB_DASHBOARD_CROSS_ORIGIN_RESOURCE_POLICY: &str = "same-origin";
/// `Content-Security-Policy` value for every dashboard response.
pub const WEB_DASHBOARD_CONTENT_SECURITY_POLICY: &str = "default-src 'none'; style-src 'self'; script-src 'self'; img-src 'self' data:; connect-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

const PAGE_PREFIX: &str = "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>TaskForest local dashboard</title>\n<link rel=\"stylesheet\" href=\"/assets/app.css\">\n</head>\n<body>\n<header><nav><a href=\"/\">Snapshot</a> <a href=\"/history\">History</a> <a href=\"/health\">Health</a></nav></header>\n<main><pre id=\"tf-data\">";
const PAGE_SUFFIX: &str =
    "</pre></main>\n<script src=\"/assets/app.js\"></script>\n</body>\n</html>\n";
const ERROR_FALLBACK_BODY: &str = "{\"status\":500,\"kind\":\"transport\",\"detail\":\"response_serialization\",\"message\":\"web dashboard transport error\"}";

/// Security headers carried by every dashboard response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebDashboardResponseHeaders {
    pub content_type: String,
    pub cache_control: String,
    pub x_content_type_options: String,
    pub content_security_policy: String,
    pub referrer_policy: String,
    pub x_frame_options: String,
    pub cross_origin_resource_policy: String,
}

impl WebDashboardResponseHeaders {
    /// Build the fixed security header set for one content type.
    #[must_use]
    pub fn new(content_type: &str) -> Self {
        Self {
            content_type: content_type.to_owned(),
            cache_control: WEB_DASHBOARD_CACHE_CONTROL.to_owned(),
            x_content_type_options: WEB_DASHBOARD_CONTENT_TYPE_OPTIONS.to_owned(),
            content_security_policy: WEB_DASHBOARD_CONTENT_SECURITY_POLICY.to_owned(),
            referrer_policy: WEB_DASHBOARD_REFERRER_POLICY.to_owned(),
            x_frame_options: WEB_DASHBOARD_FRAME_OPTIONS.to_owned(),
            cross_origin_resource_policy: WEB_DASHBOARD_CROSS_ORIGIN_RESOURCE_POLICY.to_owned(),
        }
    }

    /// Headers for a rendered dashboard page.
    #[must_use]
    pub fn for_page() -> Self {
        Self::new(WEB_DASHBOARD_PAGE_CONTENT_TYPE)
    }

    /// Headers for a typed JSON error body.
    #[must_use]
    pub fn for_error() -> Self {
        Self::new(WEB_DASHBOARD_ERROR_CONTENT_TYPE)
    }

    /// Headers for an embedded static asset.
    #[must_use]
    pub fn for_asset(asset: WebDashboardAsset) -> Self {
        Self::new(asset.content_type())
    }
}

/// Versioned page document embedded in a rendered HTML page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WebDashboardPageDocument {
    pub schema_id: String,
    pub schema_version: u32,
    pub route: WebDashboardRoute,
    pub outcome: WebDashboardProviderOutcome,
    pub redaction: McpRedactionPolicy,
}

/// Typed response produced by the pure request evaluator.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebDashboardResponse {
    pub status: u16,
    pub headers: WebDashboardResponseHeaders,
    pub body: String,
    pub route: Option<WebDashboardRoute>,
}

pub(super) fn error_response(
    error: WebDashboardError,
    route: Option<WebDashboardRoute>,
) -> WebDashboardResponse {
    let body = serde_json::to_string(&error.to_error_object())
        .unwrap_or_else(|_| ERROR_FALLBACK_BODY.to_owned());
    WebDashboardResponse {
        status: error.kind().http_status(),
        headers: WebDashboardResponseHeaders::for_error(),
        body,
        route,
    }
}

pub(super) fn fit_asset_response(
    route: WebDashboardRoute,
    asset: WebDashboardAsset,
    max_bytes: usize,
) -> Result<WebDashboardResponse, WebDashboardError> {
    let cap = max_bytes.clamp(
        MIN_WEB_DASHBOARD_OUTPUT_BYTES,
        MAX_WEB_DASHBOARD_OUTPUT_BYTES,
    );
    let body = asset.body();
    if body.len() > MAX_WEB_DASHBOARD_ASSET_BYTES || body.len() > cap {
        return Err(WebDashboardError::over_limit(
            WebDashboardErrorDetail::OutputLimit,
        ));
    }
    Ok(WebDashboardResponse {
        status: 200,
        headers: WebDashboardResponseHeaders::for_asset(asset),
        body: body.to_owned(),
        route: Some(route),
    })
}

pub(super) fn fit_page_response(
    route: WebDashboardRoute,
    mut outcome: WebDashboardProviderOutcome,
    max_bytes: usize,
) -> Result<WebDashboardResponse, WebDashboardError> {
    let cap = max_bytes.clamp(
        MIN_WEB_DASHBOARD_OUTPUT_BYTES,
        MAX_WEB_DASHBOARD_OUTPUT_BYTES,
    );
    loop {
        let document = WebDashboardPageDocument {
            schema_id: route.schema_id().to_owned(),
            schema_version: WEB_DASHBOARD_ROUTE_SCHEMA_VERSION,
            route,
            outcome: outcome.clone(),
            redaction: McpRedactionPolicy::default(),
        };
        let body = render_page_body(&document)?;
        if body.len() <= cap {
            return Ok(WebDashboardResponse {
                status: 200,
                headers: WebDashboardResponseHeaders::for_page(),
                body,
                route: Some(route),
            });
        }
        let WebDashboardProviderOutcome::Observed { payload } = &mut outcome else {
            break;
        };
        let rows = payload.row_count();
        if rows == 0 {
            break;
        }
        payload.truncate_rows(rows / 2);
    }
    Err(WebDashboardError::over_limit(
        WebDashboardErrorDetail::OutputLimit,
    ))
}

fn render_page_body(document: &WebDashboardPageDocument) -> Result<String, WebDashboardError> {
    let json = serde_json::to_string(document).map_err(|_| {
        WebDashboardError::transport(WebDashboardErrorDetail::ResponseSerialization)
    })?;
    Ok(format!("{PAGE_PREFIX}{}{PAGE_SUFFIX}", escape_html(&json)))
}

fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            other => escaped.push(other),
        }
    }
    escaped
}
