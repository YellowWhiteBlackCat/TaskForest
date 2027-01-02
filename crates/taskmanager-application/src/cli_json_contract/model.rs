//! Stable CLI JSON envelope, errors, partial results and exit-code mapping.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::redaction::{CliJsonRedactionMarker, CliJsonRedactionPolicy};

/// Current machine contract schema version. Version 1 envelopes remain
/// readable with a compatibility warning; newer versions are rejected.
pub const CLI_JSON_SCHEMA_VERSION: u32 = 2;
pub const CLI_JSON_MIN_COMPATIBLE_SCHEMA_VERSION: u32 = 1;
pub const CLI_JSON_SCHEMA_ID: &str = "taskforest.cli.v2";

pub const CLI_EXIT_SUCCESS: u8 = 0;
pub const CLI_EXIT_PARTIAL: u8 = 1;
pub const CLI_EXIT_FAILURE: u8 = 2;
pub const CLI_EXIT_PERMISSION: u8 = 3;
pub const CLI_EXIT_UNSUPPORTED: u8 = 4;
pub const CLI_EXIT_USAGE: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliJsonStatus {
    Success,
    Partial,
    Failure,
}

impl CliJsonStatus {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Partial => "partial",
            Self::Failure => "failure",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliJsonErrorKind {
    PermissionDenied,
    Unsupported,
    Usage,
    NotFound,
    InvalidInput,
    Conflict,
    ProviderUnavailable,
    Io,
    Internal,
}

impl CliJsonErrorKind {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::PermissionDenied => "permission_denied",
            Self::Unsupported => "unsupported",
            Self::Usage => "usage",
            Self::NotFound => "not_found",
            Self::InvalidInput => "invalid_input",
            Self::Conflict => "conflict",
            Self::ProviderUnavailable => "provider_unavailable",
            Self::Io => "io",
            Self::Internal => "internal",
        }
    }

    #[must_use]
    pub const fn exit_code(self) -> u8 {
        match self {
            Self::PermissionDenied => CLI_EXIT_PERMISSION,
            Self::Unsupported => CLI_EXIT_UNSUPPORTED,
            Self::Usage => CLI_EXIT_USAGE,
            Self::NotFound
            | Self::InvalidInput
            | Self::Conflict
            | Self::ProviderUnavailable
            | Self::Io
            | Self::Internal => CLI_EXIT_FAILURE,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliJsonWarning {
    pub code: String,
    pub message: String,
}

impl CliJsonWarning {
    #[must_use]
    pub fn new(code: impl Into<String>, message: impl AsRef<str>) -> Self {
        let policy = CliJsonRedactionPolicy::default();
        Self {
            code: code.into(),
            message: policy.sanitize_text(message.as_ref()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliJsonError {
    code: String,
    kind: CliJsonErrorKind,
    message: String,
    retryable: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    details: BTreeMap<String, String>,
}

impl CliJsonError {
    #[must_use]
    pub fn new(kind: CliJsonErrorKind, message: impl AsRef<str>) -> Self {
        let policy = CliJsonRedactionPolicy::default();
        Self {
            code: kind.stable_code().to_owned(),
            kind,
            message: policy.sanitize_text(message.as_ref()),
            retryable: false,
            details: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    #[must_use]
    pub fn with_detail(mut self, key: impl AsRef<str>, value: impl AsRef<str>) -> Self {
        let policy = CliJsonRedactionPolicy::default();
        let key = key.as_ref();
        if policy.is_sensitive_detail_key(key) {
            return self;
        }
        self.details
            .insert(key.to_owned(), policy.sanitize_text(value.as_ref()));
        self
    }

    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }

    #[must_use]
    pub const fn kind(&self) -> CliJsonErrorKind {
        self.kind
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    #[must_use]
    pub const fn retryable(&self) -> bool {
        self.retryable
    }

    #[must_use]
    pub fn details(&self) -> &BTreeMap<String, String> {
        &self.details
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliJsonFailedMember {
    pub member: String,
    pub reason: CliJsonError,
}

impl CliJsonFailedMember {
    #[must_use]
    pub fn new(member: impl Into<String>, reason: CliJsonError) -> Self {
        Self {
            member: member.into(),
            reason,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliJsonPartial {
    pub total_members: usize,
    pub succeeded_members: usize,
    pub failed_members: Vec<CliJsonFailedMember>,
}

impl CliJsonPartial {
    #[must_use]
    pub fn new(
        total_members: usize,
        succeeded_members: usize,
        failed_members: Vec<CliJsonFailedMember>,
    ) -> Self {
        Self {
            total_members,
            succeeded_members,
            failed_members,
        }
    }

    #[must_use]
    pub fn from_failed_members(
        total_members: usize,
        failed_members: Vec<CliJsonFailedMember>,
    ) -> Self {
        Self {
            total_members,
            succeeded_members: total_members.saturating_sub(failed_members.len()),
            failed_members,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliJsonEnvelope<T = serde_json::Value> {
    pub schema_version: u32,
    pub command: String,
    pub status: CliJsonStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CliJsonError>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<CliJsonWarning>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partial: Option<CliJsonPartial>,
    #[serde(default)]
    pub redaction_policy: CliJsonRedactionMarker,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliJsonValidationError {
    EmptyCommand,
    MissingPayload,
    UnexpectedPayload,
    MissingError,
    UnexpectedError,
    UnexpectedPartial,
    InvalidPartial,
    InvalidErrorCode { expected: String, found: String },
}

impl fmt::Display for CliJsonValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCommand => formatter.write_str("command name is empty"),
            Self::MissingPayload => {
                formatter.write_str("success or partial status requires payload")
            }
            Self::UnexpectedPayload => formatter.write_str("failure status must not carry payload"),
            Self::MissingError => formatter.write_str("failure status requires error object"),
            Self::UnexpectedError => formatter.write_str("error object requires failure status"),
            Self::UnexpectedPartial => {
                formatter.write_str("partial member ledger requires partial status")
            }
            Self::InvalidPartial => formatter.write_str(
                "partial status requires matching member counts and failed member reasons",
            ),
            Self::InvalidErrorCode { expected, found } => {
                write!(
                    formatter,
                    "error code {found} does not match kind code {expected}"
                )
            }
        }
    }
}

impl std::error::Error for CliJsonValidationError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliJsonContractError {
    Encode(String),
    Decode(String),
    InvalidSchemaVersion(u32),
    IncompatibleSchema { found: u32, supported: u32 },
    InvalidEnvelope(CliJsonValidationError),
}

impl fmt::Display for CliJsonContractError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Encode(detail) => write!(formatter, "failed to encode CLI JSON: {detail}"),
            Self::Decode(detail) => write!(formatter, "failed to decode CLI JSON: {detail}"),
            Self::InvalidSchemaVersion(found) => {
                write!(formatter, "invalid CLI JSON schema version {found}")
            }
            Self::IncompatibleSchema { found, supported } => write!(
                formatter,
                "CLI JSON schema version {found} is newer than supported version {supported}"
            ),
            Self::InvalidEnvelope(error) => write!(formatter, "invalid CLI JSON envelope: {error}"),
        }
    }
}

impl std::error::Error for CliJsonContractError {}

impl<T> CliJsonEnvelope<T> {
    #[must_use]
    pub fn new(command: impl Into<String>, status: CliJsonStatus) -> Self {
        let policy = CliJsonRedactionPolicy::default();
        Self {
            schema_version: CLI_JSON_SCHEMA_VERSION,
            command: command.into(),
            status,
            payload: None,
            error: None,
            warnings: Vec::new(),
            partial: None,
            redaction_policy: policy.marker(),
        }
    }

    #[must_use]
    pub fn success(command: impl Into<String>, payload: T) -> Self {
        let mut envelope = Self::new(command, CliJsonStatus::Success);
        envelope.payload = Some(payload);
        envelope
    }

    #[must_use]
    pub fn partial(command: impl Into<String>, payload: T, partial: CliJsonPartial) -> Self {
        let mut envelope = Self::new(command, CliJsonStatus::Partial);
        envelope.payload = Some(payload);
        envelope.partial = Some(partial);
        envelope
    }

    #[must_use]
    pub fn failure(command: impl Into<String>, error: CliJsonError) -> Self {
        let mut envelope = Self::new(command, CliJsonStatus::Failure);
        envelope.error = Some(error);
        envelope
    }

    #[must_use]
    pub fn with_warning(mut self, warning: CliJsonWarning) -> Self {
        self.warnings.push(warning);
        self
    }

    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self.status {
            CliJsonStatus::Success => CLI_EXIT_SUCCESS,
            CliJsonStatus::Partial => CLI_EXIT_PARTIAL,
            CliJsonStatus::Failure => self
                .error
                .as_ref()
                .map_or(CLI_EXIT_FAILURE, |error| error.kind.exit_code()),
        }
    }

    pub fn validate(&self) -> Result<(), CliJsonValidationError> {
        if self.command.trim().is_empty() {
            return Err(CliJsonValidationError::EmptyCommand);
        }
        if let Some(error) = &self.error
            && error.code != error.kind.stable_code()
        {
            return Err(CliJsonValidationError::InvalidErrorCode {
                expected: error.kind.stable_code().to_owned(),
                found: error.code.clone(),
            });
        }
        match self.status {
            CliJsonStatus::Success => {
                if self.payload.is_none() {
                    return Err(CliJsonValidationError::MissingPayload);
                }
                if self.error.is_some() {
                    return Err(CliJsonValidationError::UnexpectedError);
                }
                if self.partial.is_some() {
                    return Err(CliJsonValidationError::UnexpectedPartial);
                }
            }
            CliJsonStatus::Partial => {
                if self.payload.is_none() {
                    return Err(CliJsonValidationError::MissingPayload);
                }
                if self.error.is_some() {
                    return Err(CliJsonValidationError::UnexpectedError);
                }
                let Some(partial) = &self.partial else {
                    return Err(CliJsonValidationError::InvalidPartial);
                };
                if partial.failed_members.is_empty()
                    || partial.total_members == 0
                    || partial
                        .succeeded_members
                        .saturating_add(partial.failed_members.len())
                        != partial.total_members
                {
                    return Err(CliJsonValidationError::InvalidPartial);
                }
            }
            CliJsonStatus::Failure => {
                if self.payload.is_some() {
                    return Err(CliJsonValidationError::UnexpectedPayload);
                }
                if self.error.is_none() {
                    return Err(CliJsonValidationError::MissingError);
                }
                if self.partial.is_some() {
                    return Err(CliJsonValidationError::UnexpectedPartial);
                }
            }
        }
        Ok(())
    }
}

impl<T: Serialize> CliJsonEnvelope<T> {
    pub fn to_json_string(&self) -> Result<String, CliJsonContractError> {
        self.validate()
            .map_err(CliJsonContractError::InvalidEnvelope)?;
        serde_json::to_string(self).map_err(|error| CliJsonContractError::Encode(error.to_string()))
    }

    pub fn to_json_string_pretty(&self) -> Result<String, CliJsonContractError> {
        self.validate()
            .map_err(CliJsonContractError::InvalidEnvelope)?;
        serde_json::to_string_pretty(self)
            .map_err(|error| CliJsonContractError::Encode(error.to_string()))
    }
}
