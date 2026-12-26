//! The one deterministic demo/capture history sequence.
//!
//! GPUI owns a standalone `TelemetryStore` while the composed track owns a
//! `ShellApp`'s `LiveGraphHistory`; both are filled from this single sequence
//! through the same correlated ingestor. Keeping the frames here — instead of
//! letting each frontend grow its own warm-up loop — is what makes their
//! sparklines, headline curves and history readouts comparable evidence.

use taskforest_core::core::ScalarObservation;
use taskforest_core::core::identity::DeviceId;
use taskforest_core::core::metrics::{CpuMetrics, ScalarObservationGroup};
use taskforest_core::core::percent::ClampedPercent;
use taskforest_core::core::power::PowerSupplySnapshot;
use taskforest_core::core::sensors::{
    SensorCenterSnapshot, SensorMagnitude, SensorMeasurementObservation, SensorQuantity,
    SensorReading,
};

/// Number of adjacent frames after the one honest `demo_app()` snapshot.
pub(super) const DEMO_HISTORY_FRAMES: u64 = 24;

/// One adjacent CPU frame: the seed's identity and shape with a deterministic
/// utilization sequence applied to the global and per-core observations. The
/// last frame returns to the snapshot's current global fact, so the newest
/// readout and the waveform tail agree.
pub(super) fn demo_cpu_frame(seed: &CpuMetrics, timestamp_ms: u64, offset: u64) -> CpuMetrics {
    let usage = if offset == DEMO_HISTORY_FRAMES {
        37.4
    } else {
        24.0 + f32::from((offset.saturating_mul(7) % 26) as u8)
    };
    let mut observations = seed.scalar_observations().clone();
    observations.global_usage_pct = ScalarObservation::available(usage, timestamp_ms);
    // Each logical core has its own deterministic period, phase and bias, so
    // the per-core grid shows independent waveforms instead of parallel copies
    // of the global curve. No random source is introduced.
    let core_values = (0..seed.current_core_usage_len())
        .map(|index| {
            let core = index as u64;
            let period = 8 + core % 5;
            let phase = (offset.saturating_mul(2 + core % 3) + core.saturating_mul(3)) % period;
            let wave = (phase as f32 / period as f32 - 0.5) * 24.0;
            let bias = ((core * 7) % 13) as f32 - 6.0;
            (usage + bias + wave).clamped_percent()
        })
        .collect();
    observations.core_usage_group = ScalarObservationGroup::available(core_values, timestamp_ms);
    let mut frame = CpuMetrics::from_observations(observations);
    frame.brand = seed.brand.clone();
    frame.frequency_source = seed.frequency_source;
    frame.temperature_source = seed.temperature_source;
    frame.physical_cores = seed.physical_cores;
    frame.logical_cores = seed.logical_cores;
    frame.l1d_cache_kb = seed.l1d_cache_kb;
    frame.l1i_cache_kb = seed.l1i_cache_kb;
    frame.l2_cache_kb = seed.l2_cache_kb;
    frame.l3_cache_kb = seed.l3_cache_kb;
    frame.performance_policy = seed.performance_policy.clone();
    frame.packages = seed.packages.clone();
    frame.idle_states = seed.idle_states.clone();
    frame.interrupts = seed.interrupts.clone();
    frame
}

/// One adjacent battery frame: deterministic capacity drift and power draw
/// around the seed fact, never a fabricated zero or an unavailable value.
pub(super) fn demo_power_frame(
    seed: &PowerSupplySnapshot,
    timestamp_ms: u64,
    offset: u64,
) -> PowerSupplySnapshot {
    let mut next = seed.clone();
    next.timestamp_ms = timestamp_ms;
    for battery in &mut next.batteries {
        let capacity = (78 - (offset % 5) as u8).max(1);
        let power = 11.4 + ((offset % 7) as f32 - 3.0) * 0.6;
        let mut scalars = *battery.scalar_observations();
        scalars.capacity_pct = ScalarObservation::available(capacity, timestamp_ms);
        scalars.power_w = ScalarObservation::available(power, timestamp_ms);
        battery.apply_scalar_observations(scalars);
    }
    next
}

/// One adjacent sensor frame: deterministic fan speed and package temperature
/// waves around the seed facts, preserving the owner's device identity.
pub(super) fn demo_sensor_frame(
    seed: &SensorCenterSnapshot,
    timestamp_ms: u64,
    offset: u64,
) -> SensorCenterSnapshot {
    let mut next = seed.clone();
    next.timestamp_ms = timestamp_ms;
    next.readings = seed
        .readings
        .iter()
        .map(|reading| {
            let descriptor = reading.measurement_observation().descriptor().clone();
            let magnitude = match reading.quantity() {
                SensorQuantity::FanSpeed => SensorMagnitude::Unsigned(1_850 + (offset % 9) * 35),
                SensorQuantity::Temperature => {
                    SensorMagnitude::Decimal(58.5 + ((offset % 7) as f64 - 3.0) * 0.8)
                }
                _ => return reading.clone(),
            };
            let Ok(observation) =
                SensorMeasurementObservation::available(descriptor, magnitude, timestamp_ms)
            else {
                return reading.clone();
            };
            SensorReading::from_measurement_observation(
                DeviceId::new(reading.device_id().as_str()),
                reading.id().to_owned(),
                reading.label().to_owned(),
                observation,
            )
            .with_device_generation(reading.device_generation())
        })
        .collect();
    next
}
