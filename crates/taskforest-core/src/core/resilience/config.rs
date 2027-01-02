//! Versioned config migration, downgrade refusal and rollback verification
//! (OPS-0905).
//!
//! Configuration is a typed document with an explicit schema version. An
//! upgrade walks a stepwise chain of one-version migrations; a step failure
//! returns a typed error that preserves the original untouched document so the
//! caller never observes a half-migrated config. Downgrades are refused by
//! default and only run when the caller supplies an explicit supported path.
//! A rollback plan references the pre-upgrade snapshot by id, version and
//! digest, and verification compares an observed state against that reference.
//! No operation silently resets a user value.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::types::{ResilienceError, SnapshotId, serialize_digest_hex};

/// Typed configuration value. Maps use a `BTreeMap` so serialization and
/// digests are deterministic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfigValue {
    Bool(bool),
    Integer(i64),
    Text(String),
    List(Vec<ConfigValue>),
    Map(BTreeMap<String, ConfigValue>),
}

/// Persisted configuration document at a specific schema version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigDocument {
    pub schema_version: u32,
    pub values: BTreeMap<String, ConfigValue>,
}

impl ConfigDocument {
    /// Construct a document, rejecting schema version zero.
    pub fn new(
        schema_version: u32,
        values: BTreeMap<String, ConfigValue>,
    ) -> Result<Self, ResilienceError> {
        if schema_version == 0 {
            return Err(ResilienceError::InvalidSchemaVersion {
                version: schema_version,
            });
        }
        Ok(Self {
            schema_version,
            values,
        })
    }

    /// Deterministic digest of the document's version and values.
    #[must_use]
    pub fn digest(&self) -> String {
        serialize_digest_hex(self)
    }
}

/// One declarative transformation applied during a migration step. Operations
/// never overwrite an existing user value except through an explicit rename or
/// removal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MigrationOp {
    /// Move a value from one key to another. Fails if the source is missing or
    /// the destination already exists.
    RenameKey { from: String, to: String },
    /// Remove a key. Removing an absent key is a no-op.
    RemoveKey { key: String },
    /// Insert a value only when the key is absent, preserving user overrides.
    InsertDefault { key: String, value: ConfigValue },
}

/// One stepwise migration from `from_version` to exactly `from_version + 1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationStep {
    pub from_version: u32,
    pub to_version: u32,
    pub op: MigrationOp,
}

impl MigrationStep {
    /// Construct a validated stepwise migration step.
    pub fn new(
        from_version: u32,
        to_version: u32,
        op: MigrationOp,
    ) -> Result<Self, ResilienceError> {
        validate_step_versions(from_version, to_version)?;
        Ok(Self {
            from_version,
            to_version,
            op,
        })
    }
}

fn validate_step_versions(from_version: u32, to_version: u32) -> Result<(), ResilienceError> {
    if from_version == 0 {
        return Err(ResilienceError::InvalidSchemaVersion {
            version: from_version,
        });
    }
    if to_version == 0 {
        return Err(ResilienceError::InvalidSchemaVersion {
            version: to_version,
        });
    }
    if from_version.checked_add(1) != Some(to_version) {
        return Err(ResilienceError::NonSequentialMigrationStep {
            from_version,
            to_version,
        });
    }
    Ok(())
}

/// Typed reason a migration or downgrade step failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MigrationStepFailureReason {
    /// No step advances from the current version.
    MissingStep { from_version: u32, to_version: u32 },
    /// A step did not advance exactly one version.
    NonSequentialStep { from_version: u32, to_version: u32 },
    /// A rename referenced a source key that does not exist.
    MissingSourceKey { key: String },
    /// A rename destination already existed; the value was left untouched.
    TargetKeyExists { key: String },
    /// The requested target version was not valid for this direction.
    InvalidTargetVersion { current: u32, target: u32 },
    /// Downgrade was requested without an explicit supported path.
    DowngradeRefused { from_version: u32, to_version: u32 },
}

/// Typed migration failure that always preserves the original document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedConfigError {
    /// The untouched document as supplied before any step ran.
    pub original: ConfigDocument,
    /// The step that failed, when a step was reached. Boxed so the typed
    /// error stays small enough to return without indirection at every call.
    pub failed_step: Option<Box<MigrationStep>>,
    /// Typed reason the migration failed.
    pub reason: MigrationStepFailureReason,
}

/// Successful migration or downgrade outcome with the applied step chain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationResult {
    pub document: ConfigDocument,
    pub applied_steps: Vec<MigrationStep>,
}

/// Upgrade a configuration document along a stepwise chain to `target_version`.
/// On any failure the original document is returned unchanged inside the typed
/// error.
pub fn migrate_config(
    document: ConfigDocument,
    steps: &[MigrationStep],
    target_version: u32,
) -> Result<MigrationResult, MigratedConfigError> {
    let original = document.clone();
    if target_version == 0 || target_version < document.schema_version {
        return Err(MigratedConfigError {
            original,
            failed_step: None,
            reason: MigrationStepFailureReason::InvalidTargetVersion {
                current: document.schema_version,
                target: target_version,
            },
        });
    }
    let mut working = document;
    let mut applied_steps = Vec::new();
    while working.schema_version < target_version {
        let current = working.schema_version;
        let Some(step) = steps.iter().find(|step| step.from_version == current) else {
            return Err(MigratedConfigError {
                original,
                failed_step: None,
                reason: MigrationStepFailureReason::MissingStep {
                    from_version: current,
                    to_version: current.saturating_add(1),
                },
            });
        };
        if step.to_version != current + 1 {
            return Err(MigratedConfigError {
                original,
                failed_step: Some(Box::new(step.clone())),
                reason: MigrationStepFailureReason::NonSequentialStep {
                    from_version: step.from_version,
                    to_version: step.to_version,
                },
            });
        }
        if let Err(reason) = apply_op(&mut working.values, &step.op) {
            return Err(MigratedConfigError {
                original,
                failed_step: Some(Box::new(step.clone())),
                reason,
            });
        }
        working.schema_version = step.to_version;
        applied_steps.push(step.clone());
    }
    Ok(MigrationResult {
        document: working,
        applied_steps,
    })
}

/// Explicit supported downgrade step. Only consulted when the policy allows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupportedDowngrade {
    pub from_version: u32,
    pub to_version: u32,
    pub op: MigrationOp,
}

impl SupportedDowngrade {
    fn as_step(&self) -> MigrationStep {
        MigrationStep {
            from_version: self.from_version,
            to_version: self.to_version,
            op: self.op.clone(),
        }
    }
}

/// Policy governing whether a downgrade may run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DowngradePolicy {
    /// Refuse every downgrade (the default).
    #[default]
    RefuseAll,
    /// Allow only the explicitly listed supported downgrade steps.
    AllowSupported(Vec<SupportedDowngrade>),
}

/// Downgrade a document only when the policy names an explicit supported path
/// from the current version down to the target. Every missing or non-stepwise
/// path is refused with a typed error preserving the original document.
pub fn apply_downgrade(
    document: ConfigDocument,
    target_version: u32,
    policy: &DowngradePolicy,
) -> Result<MigrationResult, MigratedConfigError> {
    let original = document.clone();
    if target_version == 0 || target_version > document.schema_version {
        return Err(MigratedConfigError {
            original,
            failed_step: None,
            reason: MigrationStepFailureReason::InvalidTargetVersion {
                current: document.schema_version,
                target: target_version,
            },
        });
    }
    if target_version == document.schema_version {
        return Ok(MigrationResult {
            document,
            applied_steps: Vec::new(),
        });
    }
    let DowngradePolicy::AllowSupported(paths) = policy else {
        return Err(downgrade_refused(
            &original,
            document.schema_version,
            target_version,
        ));
    };
    let mut working = document;
    let mut applied_steps = Vec::new();
    while working.schema_version > target_version {
        let current = working.schema_version;
        let Some(entry) = paths.iter().find(|entry| entry.from_version == current) else {
            return Err(downgrade_refused(&original, current, target_version));
        };
        if entry.to_version != current - 1 {
            return Err(downgrade_refused(&original, current, entry.to_version));
        }
        if let Err(reason) = apply_op(&mut working.values, &entry.op) {
            return Err(MigratedConfigError {
                original,
                failed_step: Some(Box::new(entry.as_step())),
                reason,
            });
        }
        working.schema_version = entry.to_version;
        applied_steps.push(entry.as_step());
    }
    Ok(MigrationResult {
        document: working,
        applied_steps,
    })
}

fn downgrade_refused(
    original: &ConfigDocument,
    from_version: u32,
    to_version: u32,
) -> MigratedConfigError {
    MigratedConfigError {
        original: original.clone(),
        failed_step: None,
        reason: MigrationStepFailureReason::DowngradeRefused {
            from_version,
            to_version,
        },
    }
}

fn apply_op(
    values: &mut BTreeMap<String, ConfigValue>,
    op: &MigrationOp,
) -> Result<(), MigrationStepFailureReason> {
    match op {
        MigrationOp::RenameKey { from, to } => {
            if from == to {
                return Ok(());
            }
            let Some(value) = values.remove(from) else {
                return Err(MigrationStepFailureReason::MissingSourceKey { key: from.clone() });
            };
            if values.contains_key(to) {
                values.insert(from.clone(), value);
                return Err(MigrationStepFailureReason::TargetKeyExists { key: to.clone() });
            }
            values.insert(to.clone(), value);
            Ok(())
        }
        MigrationOp::RemoveKey { key } => {
            values.remove(key);
            Ok(())
        }
        MigrationOp::InsertDefault { key, value } => {
            values.entry(key.clone()).or_insert_with(|| value.clone());
            Ok(())
        }
    }
}

/// Reference to the pre-upgrade snapshot captured before an upgrade ran.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotReference {
    pub snapshot_id: SnapshotId,
    pub schema_version: u32,
    pub document_digest: String,
}

impl SnapshotReference {
    /// Capture a reference to the supplied document under a snapshot id.
    #[must_use]
    pub fn capture(snapshot_id: SnapshotId, document: &ConfigDocument) -> Self {
        Self {
            snapshot_id,
            schema_version: document.schema_version,
            document_digest: document.digest(),
        }
    }
}

/// Rollback plan tying an upgrade to the pre-upgrade snapshot it can restore.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpgradeRollbackPlan {
    pub pre_upgrade_snapshot: SnapshotReference,
    pub from_version: u32,
    pub to_version: u32,
    pub applied_steps: Vec<MigrationStep>,
}

impl UpgradeRollbackPlan {
    /// Build a rollback plan from a pre-upgrade snapshot reference and the
    /// migration result that followed it.
    #[must_use]
    pub fn from_migration(
        pre_upgrade_snapshot: SnapshotReference,
        result: &MigrationResult,
    ) -> Self {
        Self {
            from_version: pre_upgrade_snapshot.schema_version,
            to_version: result.document.schema_version,
            applied_steps: result.applied_steps.clone(),
            pre_upgrade_snapshot,
        }
    }
}

/// State observed after a rollback attempt, compared against the snapshot
/// reference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedState {
    pub document: ConfigDocument,
}

impl ObservedState {
    /// Wrap an observed document for rollback verification.
    #[must_use]
    pub fn new(document: ConfigDocument) -> Self {
        Self { document }
    }
}

/// Typed mismatch found while verifying a rollback.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RollbackMismatch {
    /// The observed schema version differs from the snapshot version.
    SchemaVersion { expected: u32, observed: u32 },
    /// The observed document digest differs from the snapshot digest.
    DocumentDigest { expected: String, observed: String },
}

/// Typed verification result for a rollback.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RollbackVerification {
    /// The observed state matches the pre-upgrade snapshot reference.
    Verified,
    /// One or more typed mismatches were found.
    Mismatch { mismatches: Vec<RollbackMismatch> },
}

/// Verify that an observed state matches the pre-upgrade snapshot reference.
#[must_use]
pub fn verify_rollback(
    plan: &UpgradeRollbackPlan,
    observed: &ObservedState,
) -> RollbackVerification {
    let expected = &plan.pre_upgrade_snapshot;
    let mut mismatches = Vec::new();
    if observed.document.schema_version != expected.schema_version {
        mismatches.push(RollbackMismatch::SchemaVersion {
            expected: expected.schema_version,
            observed: observed.document.schema_version,
        });
    }
    let observed_digest = observed.document.digest();
    if observed_digest != expected.document_digest {
        mismatches.push(RollbackMismatch::DocumentDigest {
            expected: expected.document_digest.clone(),
            observed: observed_digest,
        });
    }
    if mismatches.is_empty() {
        RollbackVerification::Verified
    } else {
        RollbackVerification::Mismatch { mismatches }
    }
}
