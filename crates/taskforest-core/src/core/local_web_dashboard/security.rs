//! Loopback request-boundary security for the local read-only web dashboard
//! (OPS-0917, ADR-067).
//!
//! Loopback is not a trust signal: every request must carry an allowlisted
//! loopback Host header on the configured port, a same-origin (or absent)
//! Origin, a same-origin `Sec-Fetch-Site` when present, the active per-session
//! token (Bearer header or `tf_session` cookie) and a matching CSRF header.
//! CORS is deny-by-default: preflight requests are denied and no wildcard
//! allow-origin is ever produced. Tokens are compared in constant time and are
//! never formatted or retained by an error.

use serde::{Deserialize, Serialize};

use super::config::{WebDashboardBindAddress, WebDashboardSessionToken};
use super::error::{WebDashboardError, WebDashboardErrorDetail};

/// Header name carrying the same-session CSRF token.
pub const WEB_DASHBOARD_CSRF_HEADER: &str = "x-taskforest-csrf";
/// Cookie name carrying the per-session token for browser navigation.
pub const WEB_DASHBOARD_SESSION_COOKIE: &str = "tf_session";

/// Request headers relevant to the dashboard trust boundary. The raw token
/// travels only inside `authorization`, `cookie` or `csrf_token` and is never
/// retained by the service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WebDashboardRequestHeaders<'a> {
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub authorization: Option<&'a str>,
    pub cookie: Option<&'a str>,
    pub csrf_token: Option<&'a str>,
    pub sec_fetch_site: Option<&'a str>,
    pub access_control_request_method: Option<&'a str>,
}

/// Caller class recorded in the bounded audit log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebDashboardClientClass {
    /// A browser-originated request (cookie, Origin or Fetch Metadata present).
    Browser,
    /// A local script presenting an explicit token header.
    LocalTool,
    /// No identifying client headers were present.
    #[default]
    Unknown,
}

impl WebDashboardClientClass {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Browser => "browser",
            Self::LocalTool => "local_tool",
            Self::Unknown => "unknown",
        }
    }
}

/// Classify the caller from request headers only.
#[must_use]
pub fn classify_client(headers: &WebDashboardRequestHeaders<'_>) -> WebDashboardClientClass {
    if headers.sec_fetch_site.is_some() || headers.cookie.is_some() || headers.origin.is_some() {
        WebDashboardClientClass::Browser
    } else if headers.authorization.is_some() || headers.csrf_token.is_some() {
        WebDashboardClientClass::LocalTool
    } else {
        WebDashboardClientClass::Unknown
    }
}

/// Whether an authority string names a loopback host on exactly `port`.
#[must_use]
pub fn is_loopback_authority(authority: &str, port: u16) -> bool {
    if authority.is_empty() || authority.chars().any(char::is_control) {
        return false;
    }
    let suffix = format!(":{port}");
    let Some(host) = authority.strip_suffix(&suffix) else {
        return false;
    };
    host.eq_ignore_ascii_case("127.0.0.1")
        || host.eq_ignore_ascii_case("localhost")
        || host == "[::1]"
}

/// Whether an Origin header is the same-origin loopback origin on `port`.
#[must_use]
pub fn is_same_origin(origin: &str, port: u16) -> bool {
    let authority = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("HTTP://"));
    match authority {
        Some(authority) => is_loopback_authority(authority, port),
        None => false,
    }
}

/// Validate the Host header against the configured loopback bind address.
/// Missing, non-loopback, other-port and non-IP-literal hosts are rejected.
pub fn validate_host(
    bind: &WebDashboardBindAddress,
    headers: &WebDashboardRequestHeaders<'_>,
) -> Result<(), WebDashboardError> {
    let Some(host) = headers.host else {
        return Err(WebDashboardError::unauthorized(
            WebDashboardErrorDetail::HostNotAllowed,
        ));
    };
    if !is_loopback_authority(host.trim(), bind.port()) {
        return Err(WebDashboardError::unauthorized(
            WebDashboardErrorDetail::HostNotAllowed,
        ));
    }
    Ok(())
}

/// Validate Origin, Fetch Metadata and deny-by-default CORS.
///
/// A preflight request (`Access-Control-Request-Method`) is denied, a present
/// Origin must be the same loopback origin, and a present `Sec-Fetch-Site`
/// must be `same-origin` or `none`.
pub fn validate_origin_and_cors(
    bind: &WebDashboardBindAddress,
    headers: &WebDashboardRequestHeaders<'_>,
) -> Result<(), WebDashboardError> {
    if headers.access_control_request_method.is_some() {
        return Err(WebDashboardError::denied(
            WebDashboardErrorDetail::CorsNotAllowed,
        ));
    }
    if let Some(origin) = headers.origin
        && !is_same_origin(origin.trim(), bind.port())
    {
        return Err(WebDashboardError::unauthorized(
            WebDashboardErrorDetail::OriginNotAllowed,
        ));
    }
    if let Some(site) = headers.sec_fetch_site {
        let site = site.trim();
        if !(site.eq_ignore_ascii_case("same-origin") || site.eq_ignore_ascii_case("none")) {
            return Err(WebDashboardError::denied(
                WebDashboardErrorDetail::FetchSiteNotAllowed,
            ));
        }
    }
    Ok(())
}

fn extract_presented_token<'a>(
    headers: &WebDashboardRequestHeaders<'a>,
) -> Result<Option<&'a str>, WebDashboardError> {
    if let Some(header) = headers.authorization {
        let presented = header
            .trim()
            .strip_prefix("Bearer ")
            .map(str::trim)
            .unwrap_or("");
        if presented.is_empty() {
            return Err(WebDashboardError::unauthorized(
                WebDashboardErrorDetail::TokenInvalid,
            ));
        }
        return Ok(Some(presented));
    }
    if let Some(cookie_header) = headers.cookie {
        let mut found: Option<&str> = None;
        for pair in cookie_header.split(';') {
            let pair = pair.trim();
            let Some((name, value)) = pair.split_once('=') else {
                continue;
            };
            if name.trim() != WEB_DASHBOARD_SESSION_COOKIE {
                continue;
            }
            if found.is_some() {
                return Err(WebDashboardError::unauthorized(
                    WebDashboardErrorDetail::TokenInvalid,
                ));
            }
            found = Some(value.trim());
        }
        if let Some(value) = found {
            if value.is_empty() {
                return Err(WebDashboardError::unauthorized(
                    WebDashboardErrorDetail::TokenInvalid,
                ));
            }
            return Ok(Some(value));
        }
    }
    Ok(None)
}

/// Authenticate the active per-session token from `Authorization: Bearer` or
/// the `tf_session` cookie. A missing active session is `TokenRetired`;
/// failures never fall back to unauthenticated loopback access.
pub fn authenticate_session_token(
    active_token: Option<&WebDashboardSessionToken>,
    headers: &WebDashboardRequestHeaders<'_>,
) -> Result<(), WebDashboardError> {
    let Some(expected) = active_token else {
        return Err(WebDashboardError::unauthorized(
            WebDashboardErrorDetail::TokenRetired,
        ));
    };
    let Some(presented) = extract_presented_token(headers)? else {
        return Err(WebDashboardError::unauthorized(
            WebDashboardErrorDetail::TokenMissing,
        ));
    };
    if !constant_time_eq(presented, expected.as_secret()) {
        return Err(WebDashboardError::unauthorized(
            WebDashboardErrorDetail::TokenInvalid,
        ));
    }
    Ok(())
}

/// Validate the same-session CSRF token header against the active token.
pub fn validate_csrf_token(
    active_token: Option<&WebDashboardSessionToken>,
    headers: &WebDashboardRequestHeaders<'_>,
) -> Result<(), WebDashboardError> {
    let Some(expected) = active_token else {
        return Err(WebDashboardError::unauthorized(
            WebDashboardErrorDetail::TokenRetired,
        ));
    };
    let Some(presented) = headers.csrf_token else {
        return Err(WebDashboardError::unauthorized(
            WebDashboardErrorDetail::CsrfTokenMissing,
        ));
    };
    let presented = presented.trim();
    if presented.is_empty() {
        return Err(WebDashboardError::unauthorized(
            WebDashboardErrorDetail::CsrfTokenMissing,
        ));
    }
    if !constant_time_eq(presented, expected.as_secret()) {
        return Err(WebDashboardError::unauthorized(
            WebDashboardErrorDetail::CsrfTokenInvalid,
        ));
    }
    Ok(())
}

/// Run the complete header security baseline in fail-closed order.
pub fn validate_web_dashboard_headers(
    bind: &WebDashboardBindAddress,
    active_token: Option<&WebDashboardSessionToken>,
    headers: &WebDashboardRequestHeaders<'_>,
) -> Result<(), WebDashboardError> {
    validate_host(bind, headers)?;
    validate_origin_and_cors(bind, headers)?;
    authenticate_session_token(active_token, headers)?;
    validate_csrf_token(active_token, headers)?;
    Ok(())
}

fn constant_time_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0_u8;
    for (left_byte, right_byte) in left.iter().zip(right) {
        difference |= left_byte ^ right_byte;
    }
    difference == 0
}
