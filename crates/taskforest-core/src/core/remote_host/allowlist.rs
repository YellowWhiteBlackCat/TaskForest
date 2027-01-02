//! Closed read-only remote command allowlist with bounded typed parameters
//! (OPS-0906).
//!
//! The allowlist is a closed enum: there is no arbitrary command string, no
//! shell, no file path, no file write and no process/service control request.
//! Every parameter is a bounded number or a closed enum value, and the wire
//! decoder rejects unknown commands, unknown keys, missing required values,
//! invalid bounds and non-numeric/string smuggling with typed errors.

use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::core::history::HistoryMetric;
use crate::core::process::ProcessLiveKey;

use super::types::RemoteHostError;

/// Hard ceiling on one encoded remote request document in bytes.
pub const MAX_REMOTE_PARAMS_BYTES: usize = 8 * 1024;
/// Default row or point limit when a request omits `limit`.
pub const DEFAULT_REMOTE_LIMIT: usize = 64;
/// Hard ceiling on process/service/startup rows per request.
pub const MAX_REMOTE_RESULT_ROWS: usize = 128;
/// Hard ceiling on history points per query.
pub const MAX_REMOTE_HISTORY_POINTS: usize = 256;
const MAX_REMOTE_METRIC_SLUG_CHARS: usize = 64;

/// Closed allowlist of read-only observation requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteCommand {
    Snapshot,
    HistoryQuery,
    ProcessList,
    ProcessDetail,
    ServiceList,
    StartupList,
    DiagnosticsHealth,
}

impl RemoteCommand {
    /// Every whitelisted command in canonical order.
    pub const ALL: [Self; 7] = [
        Self::Snapshot,
        Self::HistoryQuery,
        Self::ProcessList,
        Self::ProcessDetail,
        Self::ServiceList,
        Self::StartupList,
        Self::DiagnosticsHealth,
    ];

    /// Stable wire token for this command.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Snapshot => "snapshot",
            Self::HistoryQuery => "history_query",
            Self::ProcessList => "process_list",
            Self::ProcessDetail => "process_detail",
            Self::ServiceList => "service_list",
            Self::StartupList => "startup_list",
            Self::DiagnosticsHealth => "diagnostics_health",
        }
    }

    /// Parse a wire token; anything outside the closed allowlist is `None`.
    #[must_use]
    pub fn parse(token: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|command| command.token() == token)
    }

    /// Stable versioned schema identifier for this command.
    #[must_use]
    pub const fn schema_id(self) -> &'static str {
        match self {
            Self::Snapshot => "taskforest.remote.command.snapshot.v1",
            Self::HistoryQuery => "taskforest.remote.command.history_query.v1",
            Self::ProcessList => "taskforest.remote.command.process_list.v1",
            Self::ProcessDetail => "taskforest.remote.command.process_detail.v1",
            Self::ServiceList => "taskforest.remote.command.service_list.v1",
            Self::StartupList => "taskforest.remote.command.startup_list.v1",
            Self::DiagnosticsHealth => "taskforest.remote.command.diagnostics_health.v1",
        }
    }

    /// Every allowlisted command is read-only by construction.
    #[must_use]
    pub const fn is_read_only(self) -> bool {
        true
    }
}

/// Typed parameters for one whitelisted observation request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteCommandParameters {
    Snapshot,
    HistoryQuery {
        metric: HistoryMetric,
        limit: usize,
        since_ms: Option<u64>,
        until_ms: Option<u64>,
    },
    ProcessList {
        limit: usize,
    },
    ProcessDetail {
        target: ProcessLiveKey,
    },
    ServiceList {
        limit: usize,
    },
    StartupList {
        limit: usize,
    },
    DiagnosticsHealth,
}

impl RemoteCommandParameters {
    /// Command these parameters belong to.
    #[must_use]
    pub const fn command(&self) -> RemoteCommand {
        match self {
            Self::Snapshot => RemoteCommand::Snapshot,
            Self::HistoryQuery { .. } => RemoteCommand::HistoryQuery,
            Self::ProcessList { .. } => RemoteCommand::ProcessList,
            Self::ProcessDetail { .. } => RemoteCommand::ProcessDetail,
            Self::ServiceList { .. } => RemoteCommand::ServiceList,
            Self::StartupList { .. } => RemoteCommand::StartupList,
            Self::DiagnosticsHealth => RemoteCommand::DiagnosticsHealth,
        }
    }
}

/// Validated read-only remote command request. Fields are private so every
/// value is produced through a validating constructor or the typed wire
/// decoder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteCommandRequest {
    command: RemoteCommand,
    parameters: RemoteCommandParameters,
}

impl RemoteCommandRequest {
    /// Snapshot observation request.
    #[must_use]
    pub fn snapshot() -> Self {
        Self {
            command: RemoteCommand::Snapshot,
            parameters: RemoteCommandParameters::Snapshot,
        }
    }

    /// Diagnostics health request.
    #[must_use]
    pub fn diagnostics_health() -> Self {
        Self {
            command: RemoteCommand::DiagnosticsHealth,
            parameters: RemoteCommandParameters::DiagnosticsHealth,
        }
    }

    /// Bounded history query for one closed metric.
    pub fn history_query(
        metric: HistoryMetric,
        limit: usize,
        since_ms: Option<u64>,
        until_ms: Option<u64>,
    ) -> Result<Self, RemoteHostError> {
        Self::from_parts(
            RemoteCommand::HistoryQuery,
            RemoteCommandParameters::HistoryQuery {
                metric,
                limit,
                since_ms,
                until_ms,
            },
        )
    }

    /// Bounded process list request.
    pub fn process_list(limit: usize) -> Result<Self, RemoteHostError> {
        Self::from_parts(
            RemoteCommand::ProcessList,
            RemoteCommandParameters::ProcessList { limit },
        )
    }

    /// Process detail request for one validated process identity.
    #[must_use]
    pub fn process_detail(target: ProcessLiveKey) -> Self {
        Self {
            command: RemoteCommand::ProcessDetail,
            parameters: RemoteCommandParameters::ProcessDetail { target },
        }
    }

    /// Bounded service list request.
    pub fn service_list(limit: usize) -> Result<Self, RemoteHostError> {
        Self::from_parts(
            RemoteCommand::ServiceList,
            RemoteCommandParameters::ServiceList { limit },
        )
    }

    /// Bounded startup list request.
    pub fn startup_list(limit: usize) -> Result<Self, RemoteHostError> {
        Self::from_parts(
            RemoteCommand::StartupList,
            RemoteCommandParameters::StartupList { limit },
        )
    }

    /// Validate a command/parameter pair and build a request.
    pub fn from_parts(
        command: RemoteCommand,
        parameters: RemoteCommandParameters,
    ) -> Result<Self, RemoteHostError> {
        if parameters.command() != command {
            return Err(RemoteHostError::InvalidParameter);
        }
        validate_parameters(&parameters)?;
        Ok(Self {
            command,
            parameters,
        })
    }

    /// Whitelisted command this request names.
    #[must_use]
    pub const fn command(&self) -> RemoteCommand {
        self.command
    }

    /// Validated typed parameters.
    #[must_use]
    pub const fn parameters(&self) -> &RemoteCommandParameters {
        &self.parameters
    }

    /// Decode a bounded JSON request document.
    pub fn decode_json(json: &str) -> Result<Self, RemoteHostError> {
        if json.len() > MAX_REMOTE_PARAMS_BYTES {
            return Err(RemoteHostError::ParameterPayloadTooLarge {
                max_bytes: MAX_REMOTE_PARAMS_BYTES,
            });
        }
        let value: Value =
            serde_json::from_str(json).map_err(|_| RemoteHostError::InvalidParameter)?;
        Self::decode_value(value)
    }

    /// Decode a JSON value with full allowlist and parameter validation.
    pub fn decode_value(value: Value) -> Result<Self, RemoteHostError> {
        let encoded_len = serde_json::to_vec(&value).map_or(usize::MAX, |bytes| bytes.len());
        if encoded_len > MAX_REMOTE_PARAMS_BYTES {
            return Err(RemoteHostError::ParameterPayloadTooLarge {
                max_bytes: MAX_REMOTE_PARAMS_BYTES,
            });
        }
        let Value::Object(mut map) = value else {
            return Err(RemoteHostError::InvalidParameter);
        };
        for key in map.keys() {
            if key != "command" && key != "parameters" {
                return Err(RemoteHostError::UnknownParameter);
            }
        }
        let command = match map.remove("command") {
            Some(Value::String(token)) => {
                RemoteCommand::parse(&token).ok_or(RemoteHostError::CommandNotAllowed)?
            }
            Some(_) => return Err(RemoteHostError::InvalidParameter),
            None => return Err(RemoteHostError::MissingParameter),
        };
        let arguments = match map.remove("parameters") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(arguments)) => arguments,
            Some(_) => return Err(RemoteHostError::InvalidParameter),
        };
        let parameters = decode_parameters(command, &arguments)?;
        Self::from_parts(command, parameters)
    }
}

impl Serialize for RemoteCommandRequest {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(Some(2))?;
        map.serialize_entry("command", self.command.token())?;
        map.serialize_entry("parameters", &parameters_to_value(&self.parameters))?;
        map.end()
    }
}

impl<'de> Deserialize<'de> for RemoteCommandRequest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Value::deserialize(deserializer)?;
        Self::decode_value(value).map_err(|error| serde::de::Error::custom(error.to_string()))
    }
}

fn validate_limit(limit: usize, maximum: usize) -> Result<(), RemoteHostError> {
    if (1..=maximum).contains(&limit) {
        Ok(())
    } else {
        Err(RemoteHostError::InvalidParameter)
    }
}

fn validate_parameters(parameters: &RemoteCommandParameters) -> Result<(), RemoteHostError> {
    match parameters {
        RemoteCommandParameters::Snapshot
        | RemoteCommandParameters::DiagnosticsHealth
        | RemoteCommandParameters::ProcessDetail { .. } => Ok(()),
        RemoteCommandParameters::HistoryQuery {
            limit,
            since_ms,
            until_ms,
            ..
        } => {
            validate_limit(*limit, MAX_REMOTE_HISTORY_POINTS)?;
            if let (Some(since), Some(until)) = (*since_ms, *until_ms)
                && since > until
            {
                return Err(RemoteHostError::InvalidParameter);
            }
            Ok(())
        }
        RemoteCommandParameters::ProcessList { limit }
        | RemoteCommandParameters::ServiceList { limit }
        | RemoteCommandParameters::StartupList { limit } => {
            validate_limit(*limit, MAX_REMOTE_RESULT_ROWS)
        }
    }
}

fn decode_parameters(
    command: RemoteCommand,
    arguments: &Map<String, Value>,
) -> Result<RemoteCommandParameters, RemoteHostError> {
    match command {
        RemoteCommand::Snapshot => {
            allow_keys(arguments, &[])?;
            Ok(RemoteCommandParameters::Snapshot)
        }
        RemoteCommand::DiagnosticsHealth => {
            allow_keys(arguments, &[])?;
            Ok(RemoteCommandParameters::DiagnosticsHealth)
        }
        RemoteCommand::HistoryQuery => {
            allow_keys(arguments, &["metric", "limit", "since_ms", "until_ms"])?;
            let metric = take_metric(arguments)?;
            let limit = take_limit(arguments, MAX_REMOTE_HISTORY_POINTS)?;
            let since_ms = take_unsigned(arguments, "since_ms")?;
            let until_ms = take_unsigned(arguments, "until_ms")?;
            if let (Some(since), Some(until)) = (since_ms, until_ms)
                && since > until
            {
                return Err(RemoteHostError::InvalidParameter);
            }
            Ok(RemoteCommandParameters::HistoryQuery {
                metric,
                limit,
                since_ms,
                until_ms,
            })
        }
        RemoteCommand::ProcessList => {
            allow_keys(arguments, &["limit"])?;
            Ok(RemoteCommandParameters::ProcessList {
                limit: take_limit(arguments, MAX_REMOTE_RESULT_ROWS)?,
            })
        }
        RemoteCommand::ProcessDetail => {
            allow_keys(arguments, &["pid", "start_token"])?;
            let pid_value = take_required_unsigned(arguments, "pid")?;
            let start_token = take_required_unsigned(arguments, "start_token")?;
            let pid = u32::try_from(pid_value).map_err(|_| RemoteHostError::InvalidParameter)?;
            let target =
                ProcessLiveKey::new(pid, start_token).ok_or(RemoteHostError::InvalidParameter)?;
            Ok(RemoteCommandParameters::ProcessDetail { target })
        }
        RemoteCommand::ServiceList => {
            allow_keys(arguments, &["limit"])?;
            Ok(RemoteCommandParameters::ServiceList {
                limit: take_limit(arguments, MAX_REMOTE_RESULT_ROWS)?,
            })
        }
        RemoteCommand::StartupList => {
            allow_keys(arguments, &["limit"])?;
            Ok(RemoteCommandParameters::StartupList {
                limit: take_limit(arguments, MAX_REMOTE_RESULT_ROWS)?,
            })
        }
    }
}

fn allow_keys(arguments: &Map<String, Value>, allowed: &[&str]) -> Result<(), RemoteHostError> {
    for key in arguments.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(RemoteHostError::UnknownParameter);
        }
    }
    Ok(())
}

fn take_unsigned(
    arguments: &Map<String, Value>,
    key: &str,
) -> Result<Option<u64>, RemoteHostError> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .map(Some)
            .ok_or(RemoteHostError::InvalidParameter),
        Some(_) => Err(RemoteHostError::InvalidParameter),
    }
}

fn take_required_unsigned(
    arguments: &Map<String, Value>,
    key: &str,
) -> Result<u64, RemoteHostError> {
    take_unsigned(arguments, key)?.ok_or(RemoteHostError::MissingParameter)
}

fn take_limit(arguments: &Map<String, Value>, maximum: usize) -> Result<usize, RemoteHostError> {
    let Some(value) = take_unsigned(arguments, "limit")? else {
        return Ok(DEFAULT_REMOTE_LIMIT);
    };
    let limit = usize::try_from(value).map_err(|_| RemoteHostError::InvalidParameter)?;
    validate_limit(limit, maximum)?;
    Ok(limit)
}

fn take_metric(arguments: &Map<String, Value>) -> Result<HistoryMetric, RemoteHostError> {
    match arguments.get("metric") {
        None | Some(Value::Null) => Err(RemoteHostError::MissingParameter),
        Some(Value::String(slug)) => {
            if slug.chars().count() > MAX_REMOTE_METRIC_SLUG_CHARS {
                return Err(RemoteHostError::InvalidParameter);
            }
            HistoryMetric::from_slug(slug).ok_or(RemoteHostError::InvalidParameter)
        }
        Some(_) => Err(RemoteHostError::InvalidParameter),
    }
}

fn json_usize(value: usize) -> Value {
    Value::from(u64::try_from(value).unwrap_or(u64::MAX))
}

fn parameters_to_value(parameters: &RemoteCommandParameters) -> Value {
    let mut map = Map::new();
    match parameters {
        RemoteCommandParameters::Snapshot | RemoteCommandParameters::DiagnosticsHealth => {}
        RemoteCommandParameters::HistoryQuery {
            metric,
            limit,
            since_ms,
            until_ms,
        } => {
            map.insert("metric".to_owned(), Value::String(metric.slug().to_owned()));
            map.insert("limit".to_owned(), json_usize(*limit));
            if let Some(since) = since_ms {
                map.insert("since_ms".to_owned(), Value::from(*since));
            }
            if let Some(until) = until_ms {
                map.insert("until_ms".to_owned(), Value::from(*until));
            }
        }
        RemoteCommandParameters::ProcessList { limit }
        | RemoteCommandParameters::ServiceList { limit }
        | RemoteCommandParameters::StartupList { limit } => {
            map.insert("limit".to_owned(), json_usize(*limit));
        }
        RemoteCommandParameters::ProcessDetail { target } => {
            map.insert("pid".to_owned(), Value::from(target.pid()));
            map.insert("start_token".to_owned(), Value::from(target.start_token()));
        }
    }
    Value::Object(map)
}
