//! CLI JSON schema-version negotiation and forward-compatible parsing.

use serde::de::DeserializeOwned;

use super::model::{
    CLI_JSON_MIN_COMPATIBLE_SCHEMA_VERSION, CLI_JSON_SCHEMA_VERSION, CliJsonContractError,
    CliJsonEnvelope, CliJsonWarning,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliJsonSchemaCompatibility {
    Current,
    OlderCompatible { found: u32, supported: u32 },
    NewerIncompatible { found: u32, supported: u32 },
    InvalidVersion { found: u32 },
}

impl CliJsonSchemaCompatibility {
    #[must_use]
    pub const fn is_compatible(&self) -> bool {
        matches!(self, Self::Current | Self::OlderCompatible { .. })
    }

    #[must_use]
    pub fn warning(&self) -> Option<CliJsonWarning> {
        match self {
            Self::OlderCompatible { found, supported } => Some(CliJsonWarning::new(
                "schema_older_compatible",
                format!(
                    "schema version {found} is older than {supported}; parsing with compatibility defaults"
                ),
            )),
            Self::Current | Self::NewerIncompatible { .. } | Self::InvalidVersion { .. } => None,
        }
    }
}

/// Negotiate a producer schema version against an explicit supported version.
#[must_use]
pub const fn negotiate_cli_json_schema(found: u32, supported: u32) -> CliJsonSchemaCompatibility {
    if found == supported {
        CliJsonSchemaCompatibility::Current
    } else if found > supported {
        CliJsonSchemaCompatibility::NewerIncompatible { found, supported }
    } else if found < CLI_JSON_MIN_COMPATIBLE_SCHEMA_VERSION {
        CliJsonSchemaCompatibility::InvalidVersion { found }
    } else {
        CliJsonSchemaCompatibility::OlderCompatible { found, supported }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliJsonParseResult<T> {
    pub envelope: CliJsonEnvelope<T>,
    pub compatibility: CliJsonSchemaCompatibility,
}

/// Parse an envelope with schema negotiation, validation and forward-compatible
/// unknown-field handling. Older compatible schemas gain a warning.
pub fn parse_cli_json<T: DeserializeOwned>(
    json: &str,
) -> Result<CliJsonParseResult<T>, CliJsonContractError> {
    let raw: serde_json::Value = serde_json::from_str(json)
        .map_err(|error| CliJsonContractError::Decode(error.to_string()))?;
    let Some(version_value) = raw.get("schema_version") else {
        return Err(CliJsonContractError::InvalidSchemaVersion(0));
    };
    let Some(version) = version_value
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
    else {
        return Err(CliJsonContractError::InvalidSchemaVersion(0));
    };
    let compatibility = negotiate_cli_json_schema(version, CLI_JSON_SCHEMA_VERSION);
    match compatibility {
        CliJsonSchemaCompatibility::NewerIncompatible { found, supported } => {
            return Err(CliJsonContractError::IncompatibleSchema { found, supported });
        }
        CliJsonSchemaCompatibility::InvalidVersion { found } => {
            return Err(CliJsonContractError::InvalidSchemaVersion(found));
        }
        CliJsonSchemaCompatibility::Current
        | CliJsonSchemaCompatibility::OlderCompatible { .. } => {}
    }
    let mut envelope: CliJsonEnvelope<T> = serde_json::from_value(raw)
        .map_err(|error| CliJsonContractError::Decode(error.to_string()))?;
    if let Some(warning) = compatibility.warning() {
        envelope.warnings.push(warning);
    }
    envelope
        .validate()
        .map_err(CliJsonContractError::InvalidEnvelope)?;
    Ok(CliJsonParseResult {
        envelope,
        compatibility,
    })
}
