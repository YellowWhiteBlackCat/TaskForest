//! Bounded status/failure projection rows for the 0.9 operations settings
//! surfaces (UIFRAME-159).
//!
//! Each row binds one setting's static contract to its runtime availability,
//! typed status (including a typed failure reason), last change timestamp,
//! audit-receipt presence and secret-redaction marker. Rows expose stable i18n
//! key tokens only and never carry token, credential or path values.

use taskforest_core::core::FailureKind;

use crate::feature_coverage::FeatureId;

use super::vocabulary::{
    AuditReceiptPresence, ConsentRequirement, OpsCapabilityAvailability, OpsRiskLevel, OpsScope,
    OpsSettingCategory, OpsSettingId, OpsStatusState, OpsToggleValue, SecretRedactionMarker,
    ops_setting_spec,
};

/// Maximum number of status rows admitted in one projection.
pub const MAX_OPS_STATUS_ROWS: usize = 32;

/// Runtime input for one projected operations-setting row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpsSettingProjectionInput {
    pub setting: OpsSettingId,
    pub availability: OpsCapabilityAvailability,
    pub status: OpsStatusState,
    pub last_change_ms: Option<u64>,
    pub audit_receipt: AuditReceiptPresence,
    pub redaction: SecretRedactionMarker,
}

/// One projected operations-setting row shared by NSH and TUI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpsSettingRow {
    pub setting: OpsSettingId,
    pub id_token: &'static str,
    pub category: OpsSettingCategory,
    pub label_key: &'static str,
    pub value_key: &'static str,
    pub risk: OpsRiskLevel,
    pub default_value: OpsToggleValue,
    pub consent_requirement: ConsentRequirement,
    pub scope: OpsScope,
    pub availability: OpsCapabilityAvailability,
    pub status: OpsStatusState,
    pub failure_reason: Option<FailureKind>,
    pub last_change_ms: Option<u64>,
    pub audit_receipt: AuditReceiptPresence,
    pub redaction: SecretRedactionMarker,
    pub feature: Option<FeatureId>,
}

impl OpsSettingRow {
    /// Project one runtime input onto the registered setting contract.
    #[must_use]
    pub fn from_input(input: OpsSettingProjectionInput) -> Self {
        let spec = ops_setting_spec(input.setting);
        Self {
            setting: spec.id,
            id_token: spec.id.stable_code(),
            category: spec.category,
            label_key: spec.id.i18n_key(),
            value_key: input.status.i18n_key(),
            risk: spec.risk,
            default_value: spec.default_value,
            consent_requirement: spec.consent_requirement,
            scope: spec.scope,
            availability: input.availability,
            status: input.status,
            failure_reason: input.status.failure_reason(),
            last_change_ms: input.last_change_ms,
            audit_receipt: input.audit_receipt,
            redaction: input.redaction,
            feature: spec.feature,
        }
    }

    /// Whether this row carries a typed failure reason.
    #[must_use]
    pub const fn has_typed_failure(&self) -> bool {
        self.failure_reason.is_some()
    }
}

/// Typed rejection of an invalid operations-settings projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpsProjectionError {
    TooManyRows { count: usize, maximum: usize },
    DuplicateSetting(OpsSettingId),
}

impl OpsProjectionError {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::TooManyRows { .. } => "too_many_rows",
            Self::DuplicateSetting(_) => "duplicate_setting",
        }
    }

    /// Stable locale-catalog key token.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::TooManyRows { .. } => "ops.projection.error.too_many_rows",
            Self::DuplicateSetting(_) => "ops.projection.error.duplicate_setting",
        }
    }
}

/// Deterministically ordered, bounded status projection for NSH and TUI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpsStatusProjection {
    rows: Vec<OpsSettingRow>,
}

impl OpsStatusProjection {
    /// Build a projection in canonical setting order.
    ///
    /// Rejects duplicate settings and more than [`MAX_OPS_STATUS_ROWS`] rows.
    pub fn build(inputs: &[OpsSettingProjectionInput]) -> Result<Self, OpsProjectionError> {
        if inputs.len() > MAX_OPS_STATUS_ROWS {
            return Err(OpsProjectionError::TooManyRows {
                count: inputs.len(),
                maximum: MAX_OPS_STATUS_ROWS,
            });
        }
        let mut rows: Vec<OpsSettingRow> = inputs
            .iter()
            .copied()
            .map(OpsSettingRow::from_input)
            .collect();
        rows.sort_by_key(|row| row.setting);
        for pair in rows.windows(2) {
            if pair[0].setting == pair[1].setting {
                return Err(OpsProjectionError::DuplicateSetting(pair[0].setting));
            }
        }
        Ok(Self { rows })
    }

    /// Projected rows in canonical setting order.
    #[must_use]
    pub fn rows(&self) -> &[OpsSettingRow] {
        &self.rows
    }

    /// Number of projected rows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the projection is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Look up one setting's projected row.
    #[must_use]
    pub fn row(&self, setting: OpsSettingId) -> Option<&OpsSettingRow> {
        self.rows.iter().find(|row| row.setting == setting)
    }
}
