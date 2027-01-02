//! Observed CPU topology, core masks and validated core-affinity plans.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::batch::{BatchAction, BatchAudit, BatchAuditField, BatchPlatform};
use super::query::ProcessRowSnapshot;
use super::selection::{ProcessSelection, SelectionTargetIssue};
use crate::core::process::{FrozenProcessIdentity, ProcessLiveKey};

pub const MAX_CPU_CORE_ID: usize = 4_095;
pub const MAX_OBSERVED_CPU_CORES: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ObservedCpuCore {
    pub core_id: usize,
    pub physical_core_id: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CpuTopologyError {
    NotObserved,
    TooManyCores { count: usize, maximum: usize },
    DuplicateCoreId { core_id: usize },
    CoreIdOutOfRange { core_id: usize, maximum: usize },
    UnknownAllowedCore { core_id: usize },
    AllowedSetEmpty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedCpuTopology {
    pub platform: BatchPlatform,
    pub cores: Vec<ObservedCpuCore>,
    pub allowed_core_ids: Vec<usize>,
}

impl ObservedCpuTopology {
    pub fn unobserved(platform: BatchPlatform) -> Self {
        Self {
            platform,
            cores: Vec::new(),
            allowed_core_ids: Vec::new(),
        }
    }

    pub fn new(
        platform: BatchPlatform,
        cores: Vec<ObservedCpuCore>,
        allowed_core_ids: Vec<usize>,
    ) -> Result<Self, CpuTopologyError> {
        let topology = Self {
            platform,
            cores,
            allowed_core_ids,
        };
        topology.validate()?;
        Ok(topology)
    }

    pub fn validate(&self) -> Result<(), CpuTopologyError> {
        if self.cores.is_empty() {
            return Err(CpuTopologyError::NotObserved);
        }
        if self.cores.len() > MAX_OBSERVED_CPU_CORES {
            return Err(CpuTopologyError::TooManyCores {
                count: self.cores.len(),
                maximum: MAX_OBSERVED_CPU_CORES,
            });
        }
        let mut observed = BTreeSet::new();
        for core in &self.cores {
            if core.core_id > MAX_CPU_CORE_ID {
                return Err(CpuTopologyError::CoreIdOutOfRange {
                    core_id: core.core_id,
                    maximum: MAX_CPU_CORE_ID,
                });
            }
            if let Some(physical) = core.physical_core_id
                && physical > MAX_CPU_CORE_ID
            {
                return Err(CpuTopologyError::CoreIdOutOfRange {
                    core_id: physical,
                    maximum: MAX_CPU_CORE_ID,
                });
            }
            if !observed.insert(core.core_id) {
                return Err(CpuTopologyError::DuplicateCoreId {
                    core_id: core.core_id,
                });
            }
        }
        if self.allowed_core_ids.is_empty() {
            return Err(CpuTopologyError::AllowedSetEmpty);
        }
        let mut allowed = BTreeSet::new();
        for &core_id in &self.allowed_core_ids {
            if !observed.contains(&core_id) || core_id > MAX_CPU_CORE_ID {
                return Err(CpuTopologyError::UnknownAllowedCore { core_id });
            }
            if !allowed.insert(core_id) {
                return Err(CpuTopologyError::DuplicateCoreId { core_id });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CpuMaskError {
    TooManyCores { count: usize, maximum: usize },
    CoreIdOutOfRange { core_id: usize, maximum: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CpuCoreMask {
    cores: Vec<usize>,
}

impl CpuCoreMask {
    pub fn new(cores: impl IntoIterator<Item = usize>) -> Result<Self, CpuMaskError> {
        let mut unique = BTreeSet::new();
        for core_id in cores {
            if core_id > MAX_CPU_CORE_ID {
                return Err(CpuMaskError::CoreIdOutOfRange {
                    core_id,
                    maximum: MAX_CPU_CORE_ID,
                });
            }
            unique.insert(core_id);
        }
        if unique.len() > MAX_OBSERVED_CPU_CORES {
            return Err(CpuMaskError::TooManyCores {
                count: unique.len(),
                maximum: MAX_OBSERVED_CPU_CORES,
            });
        }
        Ok(Self {
            cores: unique.into_iter().collect(),
        })
    }

    pub fn cores(&self) -> &[usize] {
        &self.cores
    }

    pub fn is_empty(&self) -> bool {
        self.cores.is_empty()
    }

    pub fn contains(&self, core_id: usize) -> bool {
        self.cores.binary_search(&core_id).is_ok()
    }

    pub fn mask_u64(&self) -> Option<u64> {
        let mut mask = 0_u64;
        for &core_id in &self.cores {
            if core_id >= 64 {
                return None;
            }
            mask |= 1_u64 << core_id;
        }
        Some(mask)
    }

    pub fn hex_mask(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let Some(&highest) = self.cores.last() else {
            return "0".to_owned();
        };
        let nibbles = highest / 4 + 1;
        let mut out = String::with_capacity(nibbles);
        let mut started = false;
        for nibble in (0..nibbles).rev() {
            let mut value = 0_usize;
            for bit in 0..4 {
                if self.contains(nibble * 4 + bit) {
                    value |= 1 << bit;
                }
            }
            let character = char::from(HEX[value]);
            if character != '0' || started || nibble == 0 {
                started = true;
                out.push(character);
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoreSelectionMode {
    All,
    None,
    Explicit {
        cores: Vec<usize>,
    },
    Subtract {
        base: Vec<usize>,
        remove: Vec<usize>,
    },
    AllExcept {
        remove: Vec<usize>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoreSelectionError {
    PlatformUnsupported {
        platform: BatchPlatform,
    },
    TopologyPlatformMismatch {
        expected: BatchPlatform,
        observed: BatchPlatform,
    },
    Topology {
        error: CpuTopologyError,
    },
    Mask {
        error: CpuMaskError,
    },
    UnknownCoreIds {
        core_ids: Vec<usize>,
    },
    DisallowedCoreIds {
        core_ids: Vec<usize>,
    },
    EmptySelection,
    ConfirmationRequired,
    ConfirmationMaskMismatch,
    ConfirmationTargetsMismatch,
    InvalidAuditField {
        field: BatchAuditField,
    },
    SelectionInvalid {
        issues: Vec<SelectionTargetIssue>,
    },
}

pub fn resolve_core_selection(
    topology: &ObservedCpuTopology,
    mode: &CoreSelectionMode,
) -> Result<CpuCoreMask, CoreSelectionError> {
    topology
        .validate()
        .map_err(|error| CoreSelectionError::Topology { error })?;
    let observed: BTreeSet<usize> = topology.cores.iter().map(|core| core.core_id).collect();
    let allowed: BTreeSet<usize> = topology.allowed_core_ids.iter().copied().collect();
    let validate_ids = |ids: &[usize]| -> Result<BTreeSet<usize>, CoreSelectionError> {
        let unknown: Vec<usize> = ids
            .iter()
            .copied()
            .filter(|id| !observed.contains(id))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if !unknown.is_empty() {
            return Err(CoreSelectionError::UnknownCoreIds { core_ids: unknown });
        }
        let disallowed: Vec<usize> = ids
            .iter()
            .copied()
            .filter(|id| !allowed.contains(id))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if !disallowed.is_empty() {
            return Err(CoreSelectionError::DisallowedCoreIds {
                core_ids: disallowed,
            });
        }
        Ok(ids.iter().copied().collect())
    };
    let selected = match mode {
        CoreSelectionMode::All => allowed.clone(),
        CoreSelectionMode::None => BTreeSet::new(),
        CoreSelectionMode::Explicit { cores } => validate_ids(cores)?,
        CoreSelectionMode::Subtract { base, remove } => {
            let mut selected = validate_ids(base)?;
            for core_id in validate_ids(remove)? {
                selected.remove(&core_id);
            }
            selected
        }
        CoreSelectionMode::AllExcept { remove } => {
            let removed = validate_ids(remove)?;
            allowed.difference(&removed).copied().collect()
        }
    };
    if selected.is_empty() {
        return Err(CoreSelectionError::EmptySelection);
    }
    CpuCoreMask::new(selected).map_err(|error| CoreSelectionError::Mask { error })
}

pub(super) fn validate_affinity_mask(
    topology: &ObservedCpuTopology,
    platform: BatchPlatform,
    mask: &CpuCoreMask,
) -> Result<(), CoreSelectionError> {
    if topology.platform != platform {
        return Err(CoreSelectionError::TopologyPlatformMismatch {
            expected: platform,
            observed: topology.platform,
        });
    }
    if mask.is_empty() {
        return Err(CoreSelectionError::EmptySelection);
    }
    resolve_core_selection(
        topology,
        &CoreSelectionMode::Explicit {
            cores: mask.cores().to_vec(),
        },
    )
    .map(|_| ())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreAffinityConfirmation {
    pub confirmed: bool,
    pub mask: CpuCoreMask,
    pub targets: Vec<ProcessLiveKey>,
}

impl CoreAffinityConfirmation {
    pub fn confirmed(mask: &CpuCoreMask, selection: &ProcessSelection) -> Self {
        Self {
            confirmed: true,
            mask: mask.clone(),
            targets: selection.identities().to_vec(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreAffinityPlan {
    pub platform: BatchPlatform,
    pub mode: CoreSelectionMode,
    pub mask: CpuCoreMask,
    pub mask_hex: String,
    pub targets: Vec<FrozenProcessIdentity>,
    pub confirmation: CoreAffinityConfirmation,
    pub audit: BatchAudit,
}

impl CoreAffinityPlan {
    pub fn plan(
        platform: BatchPlatform,
        selection: &ProcessSelection,
        rows: &[ProcessRowSnapshot],
        topology: &ObservedCpuTopology,
        mode: CoreSelectionMode,
        confirmation: &CoreAffinityConfirmation,
        audit: &BatchAudit,
    ) -> Result<Self, CoreSelectionError> {
        if platform == BatchPlatform::MacOs {
            return Err(CoreSelectionError::PlatformUnsupported { platform });
        }
        if topology.platform != platform {
            return Err(CoreSelectionError::TopologyPlatformMismatch {
                expected: platform,
                observed: topology.platform,
            });
        }
        let mask = resolve_core_selection(topology, &mode)?;
        audit
            .validate()
            .map_err(|field| CoreSelectionError::InvalidAuditField { field })?;
        if !confirmation.confirmed {
            return Err(CoreSelectionError::ConfirmationRequired);
        }
        if confirmation.mask != mask {
            return Err(CoreSelectionError::ConfirmationMaskMismatch);
        }
        if confirmation.targets != selection.identities() {
            return Err(CoreSelectionError::ConfirmationTargetsMismatch);
        }
        let targets = selection
            .reconcile(rows)
            .map_err(|issues| CoreSelectionError::SelectionInvalid { issues })?;
        Ok(Self {
            platform,
            mode,
            mask_hex: mask.hex_mask(),
            mask,
            targets,
            confirmation: confirmation.clone(),
            audit: audit.clone(),
        })
    }

    pub fn batch_action(&self) -> BatchAction {
        BatchAction::SetAffinity(self.mask.clone())
    }
}
