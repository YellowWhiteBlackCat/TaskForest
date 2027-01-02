//! Pure stdio newline-delimited JSON framing and loopback request-boundary
//! checks for the local read-only MCP service (OPS-0910).
//!
//! Nothing here performs I/O or binds a socket: framing helpers encode and
//! decode one bounded newline-delimited JSON frame, and the loopback helper
//! validates Host/Origin allowlists and the per-session bearer token for a
//! request that an adapter has already received on the loopback listener.

use serde::Serialize;

use super::config::{LoopbackEndpoint, SessionToken};
use super::protocol::{McpError, McpErrorDetail, McpRequest};

/// Hard ceiling on one encoded or decoded stdio frame in bytes (including the
/// trailing newline).
pub const MAX_MCP_FRAME_BYTES: usize = 1024 * 1024;

/// Encode one value as a compact newline-delimited JSON frame.
///
/// Fails with `OverLimit(FrameTooLarge)` when the encoded frame (with its
/// trailing newline) would exceed `max_frame_bytes` (itself capped at
/// [`MAX_MCP_FRAME_BYTES`]), and with `Transport(MalformedFrame)` when the
/// serializer fails or emits a raw line break.
pub fn encode_frame<T: Serialize>(value: &T, max_frame_bytes: usize) -> Result<Vec<u8>, McpError> {
    let limit = max_frame_bytes.min(MAX_MCP_FRAME_BYTES);
    let payload = serde_json::to_vec(value)
        .map_err(|_| McpError::transport(McpErrorDetail::MalformedFrame))?;
    if payload.iter().any(|byte| matches!(byte, b'\n' | b'\r')) {
        return Err(McpError::transport(McpErrorDetail::MalformedFrame));
    }
    if payload.len().saturating_add(1) > limit {
        return Err(McpError::over_limit(McpErrorDetail::FrameTooLarge));
    }
    let mut frame = payload;
    frame.push(b'\n');
    Ok(frame)
}

/// Decode one newline-delimited JSON request frame.
///
/// One optional trailing `\n` (preceded by an optional `\r`) is accepted.
/// Empty frames, interior line breaks and invalid JSON are typed transport
/// failures; frames larger than `max_frame_bytes` (capped at
/// [`MAX_MCP_FRAME_BYTES`]) are typed `OverLimit(FrameTooLarge)`.
pub fn decode_frame(frame: &str, max_frame_bytes: usize) -> Result<McpRequest, McpError> {
    let limit = max_frame_bytes.min(MAX_MCP_FRAME_BYTES);
    if frame.len() > limit {
        return Err(McpError::over_limit(McpErrorDetail::FrameTooLarge));
    }
    let body = frame.strip_suffix('\n').unwrap_or(frame);
    let body = body.strip_suffix('\r').unwrap_or(body);
    if body.is_empty() || body.contains('\n') || body.contains('\r') {
        return Err(McpError::transport(McpErrorDetail::MalformedFrame));
    }
    McpRequest::decode_json(body)
}

/// Loopback request headers relevant to the shared trust boundary. The raw
/// token travels only inside `authorization` and is never retained.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoopbackRequestHeaders<'a> {
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub authorization: Option<&'a str>,
}

/// Validate loopback request security for one received request.
///
/// Loopback is not a trust signal: the Host header must name a loopback
/// authority on the configured port (`127.0.0.1:<port>`, `localhost:<port>`
/// or `[::1]:<port>`), an optional Origin header must be the matching
/// `http://` loopback origin, and the `Authorization: Bearer <token>` header
/// must match the active per-session token in constant time. A retired or
/// absent active token is `Unauthorized(TokenRetired)`; failures never fall
/// back to unauthenticated access.
pub fn validate_loopback_headers(
    endpoint: &LoopbackEndpoint,
    active_token: Option<&SessionToken>,
    headers: &LoopbackRequestHeaders<'_>,
) -> Result<(), McpError> {
    let Some(host) = headers.host else {
        return Err(McpError::unauthorized(McpErrorDetail::HostNotAllowed));
    };
    if !is_loopback_authority(host.trim(), endpoint.port()) {
        return Err(McpError::unauthorized(McpErrorDetail::HostNotAllowed));
    }
    if let Some(origin) = headers.origin {
        let origin = origin.trim();
        let authority = origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("HTTP://"));
        match authority {
            Some(authority) if is_loopback_authority(authority, endpoint.port()) => {}
            _ => return Err(McpError::unauthorized(McpErrorDetail::OriginNotAllowed)),
        }
    }
    let Some(expected) = active_token else {
        return Err(McpError::unauthorized(McpErrorDetail::TokenRetired));
    };
    let Some(header) = headers.authorization else {
        return Err(McpError::unauthorized(McpErrorDetail::TokenMissing));
    };
    let presented = header
        .trim()
        .strip_prefix("Bearer ")
        .map(str::trim)
        .unwrap_or("");
    if presented.is_empty() {
        return Err(McpError::unauthorized(McpErrorDetail::TokenInvalid));
    }
    if !constant_time_eq(presented, expected.as_secret()) {
        return Err(McpError::unauthorized(McpErrorDetail::TokenInvalid));
    }
    Ok(())
}

fn is_loopback_authority(authority: &str, port: u16) -> bool {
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
