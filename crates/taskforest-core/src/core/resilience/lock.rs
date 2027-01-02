//! Single-instance ownership lock state machine (OPS-0905).
//!
//! A lock is identified by the owning [`InstanceId`], the owning process
//! identity ([`ProcessLiveKey`]: PID plus provider start token) and a
//! monotonically increasing [`LockGeneration`]. Every transition is driven by
//! an explicit caller-supplied [`OwnerObservation`]; the controller never probes
//! the operating system. A live owner is never silently taken over: an
//! observation that cannot prove the owner is gone produces an observable
//! conflict, and a proven stale lock is taken over only through an explicit
//! steal.

use serde::{Deserialize, Serialize};

use super::types::{InstanceId, LockGeneration, ResilienceError};
use crate::core::process::ProcessLiveKey;

/// Description of the currently held ownership lock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockDescriptor {
    pub instance_id: InstanceId,
    pub owner: ProcessLiveKey,
    pub generation: LockGeneration,
    pub acquired_at_ms: u64,
}

/// External observation about the process that owns a lock. `Unknown` is a
/// real answer: it cannot prove staleness and therefore never authorizes a
/// takeover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnerObservation {
    /// A live process with this exact identity was observed.
    Alive(ProcessLiveKey),
    /// No process with the recorded identity is live.
    NotAlive,
    /// Liveness could not be determined.
    Unknown,
}

/// Typed proof that a held lock is stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockStaleReason {
    /// The recorded owner process is no longer alive.
    OwnerExited,
    /// The PID was reused by a process with a different start token.
    OwnerIdentityChanged { observed: ProcessLiveKey },
}

/// Why an acquire or steal request did not take ownership.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockConflictReason {
    /// The recorded owner was observed alive with the same identity.
    OwnerLive,
    /// Liveness could not be determined; the owner is assumed live.
    OwnerLivenessUnknown,
    /// The lock is provably stale, but takeover requires an explicit steal.
    Stale(LockStaleReason),
}

/// Result of an acquire request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockAcquireOutcome {
    /// The caller now owns the lock at a new generation.
    Acquired { descriptor: LockDescriptor },
    /// The lock is held; the caller must not take over.
    Conflict {
        current: LockDescriptor,
        reason: LockConflictReason,
    },
}

/// Result of a release request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockReleaseOutcome {
    /// The matching owner released the lock.
    Released { descriptor: LockDescriptor },
    /// No lock was held.
    NotHeld,
    /// The caller did not match the recorded owner or generation.
    NotOwner { current: LockDescriptor },
}

/// Result of an explicit stale-lock steal request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockStealOutcome {
    /// A proven-stale lock was replaced by the new owner at a new generation.
    Stolen {
        previous: LockDescriptor,
        descriptor: LockDescriptor,
        stale_reason: LockStaleReason,
    },
    /// The lock was not provably stale; takeover is refused.
    Conflict {
        current: LockDescriptor,
        reason: LockConflictReason,
    },
    /// No lock was held.
    NoLock,
}

/// Pure ownership-lock controller. It records the current descriptor and the
/// last issued generation; it performs no OS or filesystem I/O.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockController {
    current: Option<LockDescriptor>,
    last_issued_generation: u64,
}

impl LockController {
    /// Construct an empty controller with no held lock.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            current: None,
            last_issued_generation: 0,
        }
    }

    /// Borrow the currently held descriptor, if any.
    pub const fn current(&self) -> Option<&LockDescriptor> {
        self.current.as_ref()
    }

    /// Attempt to acquire a free lock. If a lock is already held, the request
    /// never steals it: it returns an observable conflict classified by the
    /// supplied observation.
    pub fn acquire(
        &mut self,
        instance_id: InstanceId,
        owner: ProcessLiveKey,
        observation: OwnerObservation,
        at_ms: u64,
    ) -> Result<LockAcquireOutcome, ResilienceError> {
        if let Some(current) = &self.current {
            return Ok(LockAcquireOutcome::Conflict {
                current: current.clone(),
                reason: classify_owner(current.owner, observation),
            });
        }
        let generation = self.allocate_generation()?;
        let descriptor = LockDescriptor {
            instance_id,
            owner,
            generation,
            acquired_at_ms: at_ms,
        };
        self.current = Some(descriptor.clone());
        Ok(LockAcquireOutcome::Acquired { descriptor })
    }

    /// Release the lock only when the caller matches both the owning instance
    /// and the recorded generation.
    pub fn release(
        &mut self,
        instance_id: InstanceId,
        owner: ProcessLiveKey,
        generation: LockGeneration,
    ) -> LockReleaseOutcome {
        let Some(current) = self.current.as_ref() else {
            return LockReleaseOutcome::NotHeld;
        };
        if current.instance_id != instance_id
            || current.owner != owner
            || current.generation != generation
        {
            return LockReleaseOutcome::NotOwner {
                current: current.clone(),
            };
        }
        let descriptor = current.clone();
        self.current = None;
        LockReleaseOutcome::Released { descriptor }
    }

    /// Explicitly take over a lock only when the observation proves the owner
    /// is gone. A live owner or an indeterminate observation is a conflict.
    pub fn steal_stale(
        &mut self,
        instance_id: InstanceId,
        new_owner: ProcessLiveKey,
        observation: OwnerObservation,
        at_ms: u64,
    ) -> Result<LockStealOutcome, ResilienceError> {
        let Some(current) = self.current.as_ref() else {
            return Ok(LockStealOutcome::NoLock);
        };
        let reason = classify_owner(current.owner, observation);
        let LockConflictReason::Stale(stale_reason) = reason else {
            return Ok(LockStealOutcome::Conflict {
                current: current.clone(),
                reason,
            });
        };
        let previous = current.clone();
        let generation = self.allocate_generation()?;
        let descriptor = LockDescriptor {
            instance_id,
            owner: new_owner,
            generation,
            acquired_at_ms: at_ms,
        };
        self.current = Some(descriptor.clone());
        Ok(LockStealOutcome::Stolen {
            previous,
            descriptor,
            stale_reason,
        })
    }

    /// Report a typed stale reason when the observation proves the held lock
    /// stale, without changing any state.
    pub fn detect_stale(&self, observation: OwnerObservation) -> Option<LockStaleReason> {
        let current = self.current.as_ref()?;
        match classify_owner(current.owner, observation) {
            LockConflictReason::Stale(reason) => Some(reason),
            LockConflictReason::OwnerLive | LockConflictReason::OwnerLivenessUnknown => None,
        }
    }

    fn allocate_generation(&mut self) -> Result<LockGeneration, ResilienceError> {
        let next = self
            .last_issued_generation
            .checked_add(1)
            .ok_or(ResilienceError::LockGenerationExhausted)?;
        self.last_issued_generation = next;
        LockGeneration::new(next)
    }
}

fn classify_owner(owner: ProcessLiveKey, observation: OwnerObservation) -> LockConflictReason {
    match observation {
        OwnerObservation::Alive(observed) if observed == owner => LockConflictReason::OwnerLive,
        OwnerObservation::Alive(observed) => {
            LockConflictReason::Stale(LockStaleReason::OwnerIdentityChanged { observed })
        }
        OwnerObservation::NotAlive => LockConflictReason::Stale(LockStaleReason::OwnerExited),
        OwnerObservation::Unknown => LockConflictReason::OwnerLivenessUnknown,
    }
}
