use super::*;

#[test]
fn process_wakeup_frequency_folds_valid_rates_and_keeps_measured_zero() {
    let frequency = process_wakeup_frequency(&[3.5, 7.5, 0.0], Some(2))
        .expect("rates and timers form an observed fact");
    assert_eq!(frequency.wakeups_per_second, Some(11.0));
    assert_eq!(frequency.sampled_threads, 3);
    assert_eq!(frequency.active_timers, Some(2));

    let zero = process_wakeup_frequency(&[0.0], None).expect("measured zero is current");
    assert_eq!(zero.wakeups_per_second, Some(0.0));
    assert_eq!(zero.sampled_threads, 1);
    assert_eq!(zero.active_timers, None);
}

#[test]
fn process_wakeup_frequency_rejects_invalid_rates_and_absent_observation() {
    assert_eq!(process_wakeup_frequency(&[], None), None);
    let timers_only = process_wakeup_frequency(&[f32::NAN, -1.0, f32::INFINITY], Some(0))
        .expect("an observed timer table keeps the fact current");
    assert_eq!(timers_only.wakeups_per_second, None);
    assert_eq!(timers_only.sampled_threads, 0);
    assert_eq!(timers_only.active_timers, Some(0));
    assert_eq!(
        process_wakeup_frequency(&[], Some(3)).map(|f| f.active_timers),
        Some(Some(3))
    );
}

#[test]
fn process_wakeup_frequency_roundtrips_and_defaults_for_legacy_payloads() {
    let frequency = process_wakeup_frequency(&[1.25, 2.75], Some(4)).expect("observed");
    let json = serde_json::to_string(&frequency).expect("serialize wakeup frequency");
    let decoded: ProcessWakeupFrequency =
        serde_json::from_str(&json).expect("deserialize wakeup frequency");
    assert_eq!(decoded, frequency);
    let legacy: ProcessWakeupFrequency =
        serde_json::from_str(r#"{"wakeups_per_second":null,"sampled_threads":0}"#)
            .expect("legacy payload defaults the timer count");
    assert_eq!(legacy.active_timers, None);
}
