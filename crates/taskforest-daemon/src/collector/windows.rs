//! Windows native metrics collector implementation using approved safe wrappers.

use sysinfo::System;
use taskforest_core::core::percent::ClampedPercent;

use super::{MetricsCollector, SystemTelemetrySnapshot};

pub(crate) struct WindowsMetricsCollector {
    sys: Option<System>,
}

impl WindowsMetricsCollector {
    #[must_use]
    pub fn new() -> Self {
        let sys = System::new().ok().map(|mut sys| {
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            sys
        });
        Self { sys }
    }
}

impl MetricsCollector for WindowsMetricsCollector {
    fn sample(&mut self, now_ms: u64) -> SystemTelemetrySnapshot {
        let Some(sys) = self.sys.as_mut() else {
            return SystemTelemetrySnapshot {
                timestamp_ms: now_ms,
                cpu_usage_pct: None,
                memory_used_bytes: None,
                memory_total_bytes: None,
            };
        };
        sys.refresh_cpu_usage();
        sys.refresh_memory();

        let cpu_usage_pct = Some((sys.global_cpu_usage() as f64).clamped_percent());
        let total = sys.total_memory();
        let used = sys.used_memory();

        let (memory_used_bytes, memory_total_bytes) = if total > 0 {
            (Some(used), Some(total))
        } else {
            (None, None)
        };

        SystemTelemetrySnapshot {
            timestamp_ms: now_ms,
            cpu_usage_pct,
            memory_used_bytes,
            memory_total_bytes,
        }
    }
}
