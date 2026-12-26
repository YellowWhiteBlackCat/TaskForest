use super::*;
use taskforest_core::core::process_telemetry::{ProcessWakeupFrequency, process_wakeup_frequency};
use taskmanager_application::i18n::{Language, t, with_language};

#[test]
fn process_wakeup_summary_renders_rate_and_active_timers() {
    with_language(Language::En, || {
        let frequency = process_wakeup_frequency(&[3.5, 7.5, 0.0], Some(2))
            .expect("observed rates and timers yield a frequency");
        assert_eq!(frequency.sampled_threads, 3);
        assert_eq!(frequency.wakeups_per_second, Some(11.0));
        assert_eq!(frequency.active_timers, Some(2));
        let threads = ProcessThreads {
            wakeup_frequency: Some(frequency),
            ..ProcessThreads::default()
        };
        assert_eq!(
            process_wakeup_frequency_summary(&threads).as_deref(),
            Some("Wakeups: 11.0/s · active timers 2")
        );
    });
}

#[test]
fn process_wakeup_summary_keeps_missing_rate_and_empty_observations_typed() {
    with_language(Language::En, || {
        assert_eq!(
            process_wakeup_frequency_summary(&ProcessThreads::default()),
            None
        );
        let timers_only = ProcessThreads {
            wakeup_frequency: Some(ProcessWakeupFrequency {
                wakeups_per_second: None,
                sampled_threads: 0,
                active_timers: Some(0),
            }),
            ..ProcessThreads::default()
        };
        let expected = format!(
            "{}: {} · {} 0",
            t("proc_insights.wakeups"),
            missing_value(),
            t("proc_insights.active_timers")
        );
        assert_eq!(
            process_wakeup_frequency_summary(&timers_only).as_deref(),
            Some(expected.as_str())
        );
        let rate_only = ProcessThreads {
            wakeup_frequency: Some(ProcessWakeupFrequency {
                wakeups_per_second: Some(0.0),
                sampled_threads: 1,
                active_timers: None,
            }),
            ..ProcessThreads::default()
        };
        assert_eq!(
            process_wakeup_frequency_summary(&rate_only).as_deref(),
            Some("Wakeups: 0.0/s")
        );
    });
}

#[test]
fn process_wakeup_fold_filters_invalid_rates_and_requires_observation() {
    assert_eq!(process_wakeup_frequency(&[], None), None);
    let filtered = process_wakeup_frequency(&[f32::NAN, -2.0, f32::INFINITY], Some(1))
        .expect("timers keep the fact observed");
    assert_eq!(filtered.wakeups_per_second, None);
    assert_eq!(filtered.sampled_threads, 0);
    let zero = process_wakeup_frequency(&[0.0], None).expect("measured zero is observed");
    assert_eq!(zero.wakeups_per_second, Some(0.0));
    assert_eq!(zero.sampled_threads, 1);
}
