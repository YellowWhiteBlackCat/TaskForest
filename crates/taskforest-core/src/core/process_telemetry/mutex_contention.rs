//! Mutex contention sampling and bounded ranking.
//!
//! The tracker folds successive [`ProcessThreads`] observations of one process
//! identity. A wait streak starts when a thread first appears blocked in a
//! futex wait on a word address; each later healthy observation of the same
//! thread on the same address adds the elapsed sampled interval to that
//! address's cumulative wait. A wait that disappeared between observations is
//! never stretched past the last observed sample; a missing or rolled-back
//! timestamp contributes no duration.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::core::device_state::DeviceStatus;

use super::{ProcessIdentity, ProcessThreads};

/// Maximum distinct futex addresses retained in one tracker history.
pub const MAX_TRACKED_MUTEX_WORDS: usize = 64;

/// Cumulative sampled contention for one shared futex word address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MutexContentionEntry {
    /// The shared futex word address.
    pub uaddr: u64,
    /// Sum of observed wait intervals across threads waiting on this address.
    pub sampled_wait_ms: u64,
    /// Longest single-thread wait streak observed on this address.
    pub longest_wait_ms: u64,
    /// Threads observed blocked on this address in the latest sample.
    pub active_waiters: u32,
}

/// Ranked mutex contention projection for the current process identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MutexContentionProjection {
    /// Healthy observation intervals elapsed since the baseline sample.
    pub sampled_intervals: u64,
    /// Entries ordered by cumulative sampled wait, longest wait, then address.
    pub entries: Vec<MutexContentionEntry>,
}

impl MutexContentionProjection {
    /// Whether any futex word address was observed in the tracked history.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Total cumulative sampled wait across every tracked address.
    #[must_use]
    pub fn total_sampled_wait_ms(&self) -> u64 {
        self.entries.iter().fold(0_u64, |total, entry| {
            total.saturating_add(entry.sampled_wait_ms)
        })
    }

    /// Total threads observed waiting in the latest sample.
    #[must_use]
    pub fn total_active_waiters(&self) -> u32 {
        self.entries.iter().fold(0_u32, |total, entry| {
            total.saturating_add(entry.active_waiters)
        })
    }
}

#[derive(Debug, Clone)]
struct ActiveWait {
    uaddr: u64,
    since_ms: u64,
}

#[derive(Debug, Clone, Default)]
struct EntryAccumulator {
    sampled_wait_ms: u64,
    longest_wait_ms: u64,
}

fn waiting_map(threads: &ProcessThreads) -> BTreeMap<u32, u64> {
    threads
        .threads
        .iter()
        .filter_map(|thread| {
            let wait = thread.futex_wait.as_ref()?;
            wait.is_wait().then_some((thread.tid, wait.uaddr))
        })
        .collect()
}

/// Bounded single-identity tracker converting futex wait observations into
/// sampled cumulative wait durations.
#[derive(Debug, Clone, Default)]
pub struct MutexContentionTracker {
    identity: Option<ProcessIdentity>,
    last_observed_ms: Option<u64>,
    active: BTreeMap<u32, ActiveWait>,
    entries: BTreeMap<u64, EntryAccumulator>,
    sampled_intervals: u64,
}

impl MutexContentionTracker {
    /// Observe one thread snapshot for `identity`.
    ///
    /// Returns `None` and clears history when the snapshot is unhealthy or
    /// carries no success instant. Duplicate and older timestamps leave the
    /// current projection untouched. A new identity starts a fresh baseline.
    pub fn observe(
        &mut self,
        identity: ProcessIdentity,
        threads: &ProcessThreads,
    ) -> Option<MutexContentionProjection> {
        let Some(now_ms) = threads.state.last_success_ms else {
            self.reset();
            return None;
        };
        if threads.state.status != DeviceStatus::Healthy {
            self.reset();
            return None;
        }
        let current = waiting_map(threads);
        if self.identity != Some(identity) {
            self.reset();
            self.identity = Some(identity);
            self.last_observed_ms = Some(now_ms);
            for uaddr in current.values().copied() {
                self.touch_entry(uaddr);
            }
            self.active = current
                .into_iter()
                .map(|(tid, uaddr)| {
                    (
                        tid,
                        ActiveWait {
                            uaddr,
                            since_ms: now_ms,
                        },
                    )
                })
                .collect();
            return self.projection();
        }
        let Some(previous_ms) = self.last_observed_ms else {
            self.reset();
            return None;
        };
        if now_ms <= previous_ms {
            return self.projection();
        }
        let elapsed = now_ms.saturating_sub(previous_ms);
        for (&tid, active) in &self.active {
            if current.get(&tid) == Some(&active.uaddr)
                && let Some(entry) = self.entries.get_mut(&active.uaddr)
            {
                entry.sampled_wait_ms = entry.sampled_wait_ms.saturating_add(elapsed);
                let streak = now_ms.saturating_sub(active.since_ms);
                entry.longest_wait_ms = entry.longest_wait_ms.max(streak);
            }
        }
        let previous_active = std::mem::take(&mut self.active);
        let mut next_active = BTreeMap::new();
        for (tid, uaddr) in current {
            let since_ms = previous_active
                .get(&tid)
                .filter(|wait| wait.uaddr == uaddr)
                .map_or(now_ms, |wait| wait.since_ms);
            self.touch_entry(uaddr);
            next_active.insert(tid, ActiveWait { uaddr, since_ms });
        }
        self.active = next_active;
        self.sampled_intervals = self.sampled_intervals.saturating_add(1);
        self.last_observed_ms = Some(now_ms);
        self.projection()
    }

    /// Latest contention projection, or `None` before any observation.
    #[must_use]
    pub fn projection(&self) -> Option<MutexContentionProjection> {
        self.last_observed_ms?;
        Some(self.build_projection())
    }

    /// Drop the tracked baseline, active waits, and cumulative history.
    pub fn reset(&mut self) {
        self.identity = None;
        self.last_observed_ms = None;
        self.active.clear();
        self.entries.clear();
        self.sampled_intervals = 0;
    }

    fn touch_entry(&mut self, uaddr: u64) {
        if self.entries.contains_key(&uaddr) || self.entries.len() < MAX_TRACKED_MUTEX_WORDS {
            self.entries.entry(uaddr).or_default();
        }
    }

    fn build_projection(&self) -> MutexContentionProjection {
        let mut active_waiters = BTreeMap::<u64, u32>::new();
        for wait in self.active.values() {
            let count = active_waiters.entry(wait.uaddr).or_default();
            *count = count.saturating_add(1);
        }
        let mut entries: Vec<_> = self
            .entries
            .iter()
            .map(|(&uaddr, accumulator)| MutexContentionEntry {
                uaddr,
                sampled_wait_ms: accumulator.sampled_wait_ms,
                longest_wait_ms: accumulator.longest_wait_ms,
                active_waiters: active_waiters.get(&uaddr).copied().unwrap_or(0),
            })
            .collect();
        entries.sort_by(|left, right| {
            right
                .sampled_wait_ms
                .cmp(&left.sampled_wait_ms)
                .then_with(|| right.longest_wait_ms.cmp(&left.longest_wait_ms))
                .then_with(|| left.uaddr.cmp(&right.uaddr))
        });
        MutexContentionProjection {
            sampled_intervals: self.sampled_intervals,
            entries,
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/core_core_process_telemetry_mutex_contention_tests.rs"]
mod tests;
