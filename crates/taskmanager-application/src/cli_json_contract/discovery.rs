//! CLI capability discovery payload, platform availability and human/JSON opt-in.

use serde::{Deserialize, Serialize};
use taskforest_contract::PlatformAxis;

use super::model::{
    CLI_JSON_MIN_COMPATIBLE_SCHEMA_VERSION, CLI_JSON_SCHEMA_ID, CLI_JSON_SCHEMA_VERSION,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliPlatformAvailability {
    Available,
    Partial,
    Unsupported,
    RequiresPermission,
    ExternalBlocked,
}

impl CliPlatformAvailability {
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Partial => "partial",
            Self::Unsupported => "unsupported",
            Self::RequiresPermission => "requires_permission",
            Self::ExternalBlocked => "external_blocked",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliPlatformSupport {
    pub platform: String,
    pub availability: CliPlatformAvailability,
}

impl CliPlatformSupport {
    #[must_use]
    pub fn new(platform: PlatformAxis, availability: CliPlatformAvailability) -> Self {
        Self {
            platform: platform.id().to_owned(),
            availability,
        }
    }

    #[must_use]
    pub fn platform_axis(&self) -> Option<PlatformAxis> {
        PlatformAxis::from_id(&self.platform)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliCommandCapability {
    pub command: String,
    pub capabilities: Vec<String>,
    pub schema_versions: Vec<u32>,
    pub platform_support: Vec<CliPlatformSupport>,
}

impl CliCommandCapability {
    #[must_use]
    pub fn new(
        command: impl Into<String>,
        schema_versions: Vec<u32>,
        platform_support: Vec<CliPlatformSupport>,
    ) -> Self {
        Self {
            command: command.into(),
            capabilities: Vec::new(),
            schema_versions,
            platform_support,
        }
    }

    #[must_use]
    pub fn with_capability(mut self, capability: impl Into<String>) -> Self {
        self.capabilities.push(capability.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliCapabilityDiscovery {
    pub schema_id: String,
    pub schema_version: u32,
    pub schema_versions: Vec<u32>,
    pub commands: Vec<CliCommandCapability>,
}

impl CliCapabilityDiscovery {
    #[must_use]
    pub fn new(commands: Vec<CliCommandCapability>) -> Self {
        Self {
            schema_id: CLI_JSON_SCHEMA_ID.to_owned(),
            schema_version: CLI_JSON_SCHEMA_VERSION,
            schema_versions: (CLI_JSON_MIN_COMPATIBLE_SCHEMA_VERSION..=CLI_JSON_SCHEMA_VERSION)
                .collect(),
            commands,
        }
    }

    #[must_use]
    pub fn built_in() -> Self {
        let available = || {
            PlatformAxis::ALL
                .into_iter()
                .map(|axis| CliPlatformSupport::new(axis, CliPlatformAvailability::Available))
                .collect::<Vec<_>>()
        };
        Self::new(vec![
            CliCommandCapability::new("capabilities", vec![CLI_JSON_SCHEMA_VERSION], available())
                .with_capability("capability_discovery"),
            CliCommandCapability::new("diagnostics", vec![1], available())
                .with_capability("diagnostic_bundle"),
            CliCommandCapability::new("export", vec![1], available())
                .with_capability("structured_export"),
        ])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliOutputMode {
    Human,
    Json,
}

/// Explicit `--json` opt-in: machine output is never the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct CliJsonOptIn {
    json_requested: bool,
}

impl CliJsonOptIn {
    #[must_use]
    pub const fn new(json_requested: bool) -> Self {
        Self { json_requested }
    }

    #[must_use]
    pub const fn output_mode(self) -> CliOutputMode {
        if self.json_requested {
            CliOutputMode::Json
        } else {
            CliOutputMode::Human
        }
    }

    #[must_use]
    pub const fn is_json(self) -> bool {
        self.json_requested
    }
}
