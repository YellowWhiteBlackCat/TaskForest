//! Small reusable seeds for process-insight fixture facts.

use taskforest_core::core::process_telemetry::{
    ProcessWakeupFrequency, ThreadChurn, process_wakeup_frequency,
};

pub(super) fn wakeup_frequency_seed() -> Option<ProcessWakeupFrequency> {
    process_wakeup_frequency(&[3.5, 7.5, 0.0], Some(2))
}

pub(super) fn thread_churn_seed() -> Option<ThreadChurn> {
    Some(ThreadChurn {
        spawned: 1,
        exited: 1,
    })
}
