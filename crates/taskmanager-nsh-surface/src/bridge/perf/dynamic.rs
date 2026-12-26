//! Battery and fan detail-page projections mirroring GPUI `dynamic_stats`.

use super::fact_icon::fact_row;
use super::*;
use taskmanager_shell::presentation::duration;

pub(crate) fn battery_detail(battery: &BatteryInfo, index: usize) -> PerfDetailView {
    let mut stats = vec![
        fact_row(
            "battery.capacity",
            t("battery.capacity"),
            battery.current_capacity_pct().map(percent_text),
        ),
        fact_row(
            "battery.status",
            t("battery.status"),
            Some(battery.status.clone()),
        ),
    ];
    if let Some(power) = battery.current_power_w() {
        stats.push(fact_row(
            "battery.power",
            t("battery.power"),
            Some(format!("{power:.1} W")),
        ));
    }
    if let Some(voltage) = battery.current_voltage_uv() {
        stats.push(fact_row(
            "battery.voltage",
            t("battery.voltage"),
            Some(format!("{:.2} V", voltage as f64 / 1_000_000.0)),
        ));
    }
    if let Some(cycles) = battery.current_cycle_count() {
        stats.push(fact_row(
            "battery.cycles",
            t("battery.cycles"),
            Some(cycles.to_string()),
        ));
    }
    if let Some(health) = battery.current_health_pct() {
        stats.push(fact_row(
            "battery.health",
            t("battery.health"),
            Some(percent_text(health)),
        ));
    }
    if let Some(secs) = battery.current_time_to_full_secs() {
        stats.push(fact_row(
            "battery.time_to_full",
            t("battery.time_to_full"),
            Some(duration(secs as u64)),
        ));
    }
    if let Some(secs) = battery.current_time_to_empty_secs() {
        stats.push(fact_row(
            "battery.time_to_empty",
            t("battery.time_to_empty"),
            Some(duration(secs as u64)),
        ));
    }
    if !battery.technology.is_empty() {
        stats.push(fact_row(
            "battery.technology",
            t("battery.technology"),
            Some(battery.technology.clone()),
        ));
    }
    if !battery.manufacturer.is_empty() {
        stats.push(fact_row(
            "battery.manufacturer",
            t("battery.manufacturer"),
            Some(battery.manufacturer.clone()),
        ));
    }
    let subtitle = if battery.model_name.is_empty() {
        if battery.display_name.is_empty() {
            format!("{} {}", t("common.battery"), index)
        } else {
            battery.display_name.clone()
        }
    } else {
        battery.model_name.clone()
    };
    detail(
        &format!("battery:{}", battery.id),
        t("common.battery").to_owned(),
        subtitle,
        None,
        stats,
        status_footer(battery.device_state.status),
    )
}

pub(crate) fn fan_detail(sensors: &SensorCenterSnapshot, fan: &SensorReading) -> PerfDetailView {
    let mut stats = vec![fact_row(
        "fan.rpm",
        t("fan.rpm"),
        fan.current_number().map(|value| format!("{value:.0} RPM")),
    )];
    if let Some(pwm) = sensors
        .readings
        .iter()
        .filter(|reading| reading.device_id() == fan.device_id())
        .find_map(sensor_pwm_percent)
    {
        stats.push(fact_row("fan.pwm", t("fan.pwm"), Some(percent_text(pwm))));
    }
    for temperature in sensors.readings.iter().filter(|reading| {
        reading.device_id() == fan.device_id() && reading.quantity() == &SensorQuantity::Temperature
    }) {
        if let Some(value) = temperature.current_number() {
            stats.push(StatRow::text(
                format!("{} {}", t("common.temperature"), temperature.label()),
                Some(format!("{value:.1} °C")),
            ));
        }
    }
    detail(
        &format!("fan:{}", fan.id()),
        t("common.fan").to_owned(),
        fan.label().to_owned(),
        None,
        stats,
        status_footer(fan.state().status),
    )
}

fn sensor_pwm_percent(reading: &SensorReading) -> Option<f32> {
    match reading.measurement_observation().current_value() {
        Some(SensorMagnitude::DutyCycle { value, maximum }) if *maximum > 0 => {
            Some((*value as f32 * 100.0) / *maximum as f32)
        }
        _ => None,
    }
}
