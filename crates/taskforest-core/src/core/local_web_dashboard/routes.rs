//! Read-only route whitelist, query validation and audited embedded static
//! assets for the local web dashboard (OPS-0917).
//!
//! Write, control, shell, process-control and service-control routes are absent
//! from [`WebDashboardRoute`] by construction: there is no variant, no parser
//! branch and no dispatcher arm for them. Every route is `GET`-only, a path
//! containing traversal markers or percent-encoding is a typed invalid path,
//! and every static asset is an embedded descriptor with a whitelisted content
//! type and a bounded size.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::config::WEB_DASHBOARD_ROUTE_SCHEMA_VERSION;
use super::error::{WebDashboardError, WebDashboardErrorDetail};
use crate::core::history::HistoryMetric;

/// Hard ceiling on a request path in characters.
pub const MAX_WEB_DASHBOARD_PATH_CHARS: usize = 256;
/// Hard ceiling on the raw query string in bytes.
pub const MAX_WEB_DASHBOARD_QUERY_BYTES: usize = 2048;
/// Hard ceiling on query parameters per request.
pub const MAX_WEB_DASHBOARD_QUERY_PARAMS: usize = 8;
/// Hard ceiling on one query parameter name in characters.
pub const MAX_WEB_DASHBOARD_QUERY_NAME_CHARS: usize = 64;
/// Hard ceiling on one query parameter value in characters.
pub const MAX_WEB_DASHBOARD_QUERY_VALUE_CHARS: usize = 128;
/// Default history row limit for the history page.
pub const DEFAULT_WEB_DASHBOARD_HISTORY_LIMIT: usize = 64;
/// Hard ceiling on history points returned by one history page.
pub const MAX_WEB_DASHBOARD_HISTORY_POINTS: usize = 256;
/// Hard ceiling on rows rendered in a snapshot or health page.
pub const MAX_WEB_DASHBOARD_ROWS: usize = 64;
/// Hard ceiling on one embedded static asset in bytes.
pub const MAX_WEB_DASHBOARD_ASSET_BYTES: usize = 16 * 1024;

/// Content types permitted for embedded static assets.
pub const WEB_DASHBOARD_ASSET_CONTENT_TYPES: [&str; 2] =
    ["text/css; charset=utf-8", "text/javascript; charset=utf-8"];
/// Content type of rendered dashboard pages.
pub const WEB_DASHBOARD_PAGE_CONTENT_TYPE: &str = "text/html; charset=utf-8";
/// Content type of typed error bodies.
pub const WEB_DASHBOARD_ERROR_CONTENT_TYPE: &str = "application/json; charset=utf-8";

/// Embedded stylesheet body (no external URLs, no inline handlers).
pub const WEB_DASHBOARD_STYLESHEET_BODY: &str = ":root { color-scheme: dark; font-family: system-ui, sans-serif; }\nbody { margin: 0; background: #101418; color: #e6e6e6; }\nheader { padding: 12px 16px; background: #171c22; border-bottom: 1px solid #2a323c; }\nnav a { color: #8ab4f8; margin-right: 12px; text-decoration: none; }\nmain { padding: 16px; }\npre { white-space: pre-wrap; word-break: break-word; background: #171c22; padding: 12px; border-radius: 6px; }\n.unavailable { color: #f0b429; }\n";
/// Embedded script body (no network calls, no dynamic evaluation).
pub const WEB_DASHBOARD_SCRIPT_BODY: &str = "(function () {\n  \"use strict\";\n  var node = document.getElementById(\"tf-data\");\n  if (node) {\n    node.setAttribute(\"data-ready\", \"true\");\n  }\n})();\n";

/// HTTP method accepted by every whitelisted route; only `GET` exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebDashboardMethod {
    #[serde(rename = "GET")]
    Get,
}

impl WebDashboardMethod {
    /// Every accepted method, in declaration order.
    pub const ALL: [Self; 1] = [Self::Get];

    /// Stable wire token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Get => "GET",
        }
    }

    /// Parse a wire method; anything outside the read-only whitelist is `None`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "GET" => Some(Self::Get),
            _ => None,
        }
    }
}

/// Audited embedded static asset served by the dashboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebDashboardAsset {
    Stylesheet,
    Script,
}

impl WebDashboardAsset {
    /// Every embedded asset, in canonical order.
    pub const ALL: [Self; 2] = [Self::Stylesheet, Self::Script];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Stylesheet => "stylesheet",
            Self::Script => "script",
        }
    }

    /// Route path of this asset.
    #[must_use]
    pub const fn path(self) -> &'static str {
        match self {
            Self::Stylesheet => "/assets/app.css",
            Self::Script => "/assets/app.js",
        }
    }

    /// Whitelisted content type of this asset.
    #[must_use]
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Stylesheet => WEB_DASHBOARD_ASSET_CONTENT_TYPES[0],
            Self::Script => WEB_DASHBOARD_ASSET_CONTENT_TYPES[1],
        }
    }

    /// Embedded, audited body of this asset.
    #[must_use]
    pub const fn body(self) -> &'static str {
        match self {
            Self::Stylesheet => WEB_DASHBOARD_STYLESHEET_BODY,
            Self::Script => WEB_DASHBOARD_SCRIPT_BODY,
        }
    }

    /// Audited descriptor of this embedded asset.
    #[must_use]
    pub fn descriptor(self) -> WebDashboardAssetDescriptor {
        let body = self.body();
        WebDashboardAssetDescriptor {
            asset: self,
            path: self.path().to_owned(),
            content_type: self.content_type().to_owned(),
            size_bytes: body.len(),
            content_digest_sha256: hex_digest(body.as_bytes()),
        }
    }
}

/// Audited descriptor of one embedded static asset.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebDashboardAssetDescriptor {
    pub asset: WebDashboardAsset,
    pub path: String,
    pub content_type: String,
    pub size_bytes: usize,
    pub content_digest_sha256: String,
}

/// The complete read-only route whitelist. No write, control, shell,
/// process-control or service-control route exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebDashboardRoute {
    SnapshotPage,
    HistoryPage,
    HealthPage,
    AssetStylesheet,
    AssetScript,
}

impl WebDashboardRoute {
    /// Every whitelisted route, in canonical registry order.
    pub const ALL: [Self; 5] = [
        Self::SnapshotPage,
        Self::HistoryPage,
        Self::HealthPage,
        Self::AssetStylesheet,
        Self::AssetScript,
    ];

    /// Stable machine-readable route token recorded in audit entries.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::SnapshotPage => "snapshot_page",
            Self::HistoryPage => "history_page",
            Self::HealthPage => "health_page",
            Self::AssetStylesheet => "asset_stylesheet",
            Self::AssetScript => "asset_script",
        }
    }

    /// Exact route path.
    #[must_use]
    pub const fn path(self) -> &'static str {
        match self {
            Self::SnapshotPage => "/",
            Self::HistoryPage => "/history",
            Self::HealthPage => "/health",
            Self::AssetStylesheet => "/assets/app.css",
            Self::AssetScript => "/assets/app.js",
        }
    }

    /// Versioned route schema identifier.
    #[must_use]
    pub const fn schema_id(self) -> &'static str {
        match self {
            Self::SnapshotPage => "taskforest.local-web-dashboard.route.snapshot-page.v1",
            Self::HistoryPage => "taskforest.local-web-dashboard.route.history-page.v1",
            Self::HealthPage => "taskforest.local-web-dashboard.route.health-page.v1",
            Self::AssetStylesheet => "taskforest.local-web-dashboard.route.asset-stylesheet.v1",
            Self::AssetScript => "taskforest.local-web-dashboard.route.asset-script.v1",
        }
    }

    /// Embedded asset served by this route, when it is an asset route.
    #[must_use]
    pub const fn asset(self) -> Option<WebDashboardAsset> {
        match self {
            Self::AssetStylesheet => Some(WebDashboardAsset::Stylesheet),
            Self::AssetScript => Some(WebDashboardAsset::Script),
            Self::SnapshotPage | Self::HistoryPage | Self::HealthPage => None,
        }
    }

    /// Content type of a successful response for this route.
    #[must_use]
    pub const fn content_type(self) -> &'static str {
        match self.asset() {
            Some(asset) => asset.content_type(),
            None => WEB_DASHBOARD_PAGE_CONTENT_TYPE,
        }
    }

    /// Whether this route is a page backed by the observation provider.
    #[must_use]
    pub const fn is_page(self) -> bool {
        self.asset().is_none()
    }

    /// Parse an exact request path. Traversal markers, percent-encoding,
    /// control characters, whitespace, backslashes, fragments, duplicate
    /// slashes and embedded query separators are typed invalid paths; unknown
    /// but well-formed paths are typed `RouteNotFound`.
    pub fn parse_path(path: &str) -> Result<Self, WebDashboardError> {
        if path.is_empty()
            || !path.starts_with('/')
            || path.chars().count() > MAX_WEB_DASHBOARD_PATH_CHARS
            || path.contains("//")
            || path.contains("..")
            || path.contains('%')
            || path.contains('\\')
            || path.contains('?')
            || path.contains('#')
            || path.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return Err(WebDashboardError::invalid(
                WebDashboardErrorDetail::InvalidPath,
            ));
        }
        Self::ALL
            .into_iter()
            .find(|route| route.path() == path)
            .ok_or_else(WebDashboardError::route_not_found)
    }

    /// Published descriptor for this route.
    #[must_use]
    pub fn descriptor(self) -> WebDashboardRouteDescriptor {
        WebDashboardRouteDescriptor {
            route: self,
            path: self.path().to_owned(),
            read_only: true,
            method: WebDashboardMethod::Get,
            schema_id: self.schema_id().to_owned(),
            schema_version: WEB_DASHBOARD_ROUTE_SCHEMA_VERSION,
            content_type: self.content_type().to_owned(),
            asset: self.asset(),
        }
    }
}

/// Published descriptor of one whitelisted route.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebDashboardRouteDescriptor {
    pub route: WebDashboardRoute,
    pub path: String,
    pub read_only: bool,
    pub method: WebDashboardMethod,
    pub schema_id: String,
    pub schema_version: u32,
    pub content_type: String,
    pub asset: Option<WebDashboardAsset>,
}

/// Build the complete read-only route registry.
#[must_use]
pub fn route_registry() -> Vec<WebDashboardRouteDescriptor> {
    WebDashboardRoute::ALL
        .into_iter()
        .map(WebDashboardRoute::descriptor)
        .collect()
}

/// One query parameter pair as received by a transport adapter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebDashboardQueryParam {
    pub name: String,
    pub value: String,
}

/// Validated typed query for a whitelisted route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebDashboardQuery {
    /// Route accepts no query parameters.
    None,
    /// Validated history page query.
    History(WebDashboardHistoryQuery),
}

/// Validated history page query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebDashboardHistoryQuery {
    pub metric: HistoryMetric,
    pub limit: usize,
    pub since_ms: Option<u64>,
    pub until_ms: Option<u64>,
}

/// Parse a raw query string (without the leading `?`) into bounded pairs.
///
/// Percent-encoding, control characters, empty names and oversized input are
/// typed failures; the raw text is never echoed in the error.
pub fn parse_query_string(raw: &str) -> Result<Vec<WebDashboardQueryParam>, WebDashboardError> {
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    if raw.len() > MAX_WEB_DASHBOARD_QUERY_BYTES {
        return Err(WebDashboardError::invalid(
            WebDashboardErrorDetail::InvalidQuery,
        ));
    }
    let mut params = Vec::new();
    for pair in raw.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if name.is_empty()
            || name.chars().count() > MAX_WEB_DASHBOARD_QUERY_NAME_CHARS
            || value.chars().count() > MAX_WEB_DASHBOARD_QUERY_VALUE_CHARS
            || pair.contains('%')
            || pair.chars().any(char::is_control)
        {
            return Err(WebDashboardError::invalid(
                WebDashboardErrorDetail::InvalidQuery,
            ));
        }
        params.push(WebDashboardQueryParam {
            name: name.to_owned(),
            value: value.to_owned(),
        });
    }
    if params.len() > MAX_WEB_DASHBOARD_QUERY_PARAMS {
        return Err(WebDashboardError::invalid(
            WebDashboardErrorDetail::InvalidQuery,
        ));
    }
    Ok(params)
}

/// Validate and decode the query of one whitelisted route.
pub fn validate_route_query(
    route: WebDashboardRoute,
    params: &[WebDashboardQueryParam],
) -> Result<WebDashboardQuery, WebDashboardError> {
    if params.len() > MAX_WEB_DASHBOARD_QUERY_PARAMS {
        return Err(WebDashboardError::invalid(
            WebDashboardErrorDetail::InvalidQuery,
        ));
    }
    let mut seen: Vec<&str> = Vec::with_capacity(params.len());
    for param in params {
        if param.name.is_empty()
            || param.name.chars().count() > MAX_WEB_DASHBOARD_QUERY_NAME_CHARS
            || param.value.chars().count() > MAX_WEB_DASHBOARD_QUERY_VALUE_CHARS
            || param.name.chars().any(char::is_control)
            || param.value.chars().any(char::is_control)
        {
            return Err(WebDashboardError::invalid(
                WebDashboardErrorDetail::InvalidQuery,
            ));
        }
        if seen.contains(&param.name.as_str()) {
            return Err(WebDashboardError::invalid(
                WebDashboardErrorDetail::InvalidQuery,
            ));
        }
        seen.push(&param.name);
    }
    if route != WebDashboardRoute::HistoryPage {
        if !params.is_empty() {
            return Err(WebDashboardError::invalid(
                WebDashboardErrorDetail::UnknownQueryParameter,
            ));
        }
        return Ok(WebDashboardQuery::None);
    }
    let mut metric: Option<HistoryMetric> = None;
    let mut limit: Option<usize> = None;
    let mut since_ms: Option<u64> = None;
    let mut until_ms: Option<u64> = None;
    for param in params {
        match param.name.as_str() {
            "metric" => {
                if metric.is_some() {
                    return Err(WebDashboardError::invalid(
                        WebDashboardErrorDetail::InvalidQuery,
                    ));
                }
                if param.value.is_empty() {
                    return Err(WebDashboardError::invalid(
                        WebDashboardErrorDetail::MissingQueryParameter,
                    ));
                }
                let parsed = HistoryMetric::from_slug(&param.value).ok_or_else(|| {
                    WebDashboardError::invalid(WebDashboardErrorDetail::InvalidQueryValue)
                })?;
                metric = Some(parsed);
            }
            "limit" => {
                let value = parse_bounded_unsigned(
                    &param.value,
                    1,
                    MAX_WEB_DASHBOARD_HISTORY_POINTS as u64,
                )?;
                limit = Some(value as usize);
            }
            "since_ms" => {
                since_ms = Some(parse_bounded_unsigned(&param.value, 0, u64::MAX)?);
            }
            "until_ms" => {
                until_ms = Some(parse_bounded_unsigned(&param.value, 0, u64::MAX)?);
            }
            _ => {
                return Err(WebDashboardError::invalid(
                    WebDashboardErrorDetail::UnknownQueryParameter,
                ));
            }
        }
    }
    let metric = metric.ok_or_else(|| {
        WebDashboardError::invalid(WebDashboardErrorDetail::MissingQueryParameter)
    })?;
    if let (Some(since), Some(until)) = (since_ms, until_ms)
        && since > until
    {
        return Err(WebDashboardError::invalid(
            WebDashboardErrorDetail::InvalidQueryValue,
        ));
    }
    Ok(WebDashboardQuery::History(WebDashboardHistoryQuery {
        metric,
        limit: limit.unwrap_or(DEFAULT_WEB_DASHBOARD_HISTORY_LIMIT),
        since_ms,
        until_ms,
    }))
}

fn parse_bounded_unsigned(raw: &str, minimum: u64, maximum: u64) -> Result<u64, WebDashboardError> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(WebDashboardError::invalid(
            WebDashboardErrorDetail::InvalidQueryValue,
        ));
    }
    let value = raw
        .parse::<u64>()
        .map_err(|_| WebDashboardError::invalid(WebDashboardErrorDetail::InvalidQueryValue))?;
    if value < minimum || value > maximum {
        return Err(WebDashboardError::invalid(
            WebDashboardErrorDetail::InvalidQueryValue,
        ));
    }
    Ok(value)
}

fn hex_digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
