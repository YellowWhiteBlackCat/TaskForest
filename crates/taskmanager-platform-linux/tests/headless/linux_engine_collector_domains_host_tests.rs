use super::*;
use taskforest_core::{ScalarAvailability, SystemObservationState};

struct InactiveSleepProbe;

impl crate::engine::sleep_inhibit::SleepInhibitorProbe for InactiveSleepProbe {
    fn probe(
        &mut self,
    ) -> Result<Vec<crate::engine::sleep_inhibit::RawSleepInhibitor>, FailureKind> {
        Err(FailureKind::Unsupported)
    }
}

struct InactiveUsbProbe;

impl crate::engine::usb_runtime_pm::UsbRuntimePmProbe for InactiveUsbProbe {
    fn probe(&mut self) -> Result<taskforest_core::UsbRuntimePmAudit, FailureKind> {
        Err(FailureKind::Unsupported)
    }
}

struct InactiveBacklightProbe;

impl crate::engine::backlight::DisplayBacklightProbe for InactiveBacklightProbe {
    fn probe(&mut self) -> Result<taskforest_core::DisplayBacklightAudit, FailureKind> {
        Err(FailureKind::Unsupported)
    }
}

fn host_collector(root: PathBuf) -> LinuxHostTelemetryCollector {
    LinuxHostTelemetryCollector::with_proc_root_and_probes(
        root,
        4,
        None,
        Box::new(InactiveSleepProbe),
        Box::new(InactiveUsbProbe),
        Box::new(InactiveBacklightProbe),
    )
}

fn fixture_root(name: &str) -> PathBuf {
    crate::test_support::repo_temp_dir().join(format!(
        "taskmanager-host-domain-{}-{name}",
        std::process::id()
    ))
}

#[test]
fn three_host_scalars_retain_independent_truth() {
    let root = fixture_root("partial");
    fs::create_dir_all(root.join("42")).expect("create process fixture");
    fs::write(root.join("uptime"), "123.50 0.00\n").expect("write uptime");
    fs::write(root.join("loadavg"), "2.00 1.00 0.50 1/10 42\n").expect("write loadavg");
    fs::write(root.join("42/stat"), "42 (fixture) malformed\n").expect("write bad stat");
    let mut collector = host_collector(root.clone());

    let observed = collector.observe(10);
    let facts = observed
        .current_value()
        .expect("uptime and process inventory remain current");

    assert_eq!(facts.uptime_secs.current_value(), Some(&123));
    assert_eq!(facts.processes.current_value(), Some(&1));
    let load = facts
        .load_average
        .current_value()
        .expect("load average fixture is current");
    assert_eq!(load.logical_processors, 4);
    assert_eq!(load.one_minute, 2.0);
    assert_eq!(load.normalized_one_minute, 0.5);
    assert!(facts.threads.current_value().is_none());
    assert_eq!(
        facts.threads.availability(),
        ScalarAvailability::Unavailable(FailureKind::ProviderFault)
    );
    assert!(matches!(
        observed.state(),
        SystemObservationState::Partial { .. }
    ));
    fs::remove_dir_all(root).expect("remove fixture");
}

#[test]
fn complete_host_failure_is_stale_only_after_a_real_success() {
    let root = fixture_root("stale");
    fs::create_dir_all(&root).expect("create proc fixture");
    fs::write(root.join("uptime"), "0.25 0.00\n").expect("write measured zero");
    fs::write(root.join("loadavg"), "0.00 0.00 0.00 0/0 0\n").expect("write idle loadavg");
    let mut collector = host_collector(root.clone());
    let first = collector.observe(10);
    let first_facts = first.current_value().expect("empty proc is authoritative");
    assert_eq!(first_facts.uptime_secs.current_value(), Some(&0));
    assert_eq!(first_facts.processes.current_value(), Some(&0));
    assert_eq!(first_facts.threads.current_value(), Some(&0));

    fs::remove_dir_all(&root).expect("remove proc fixture");
    let failed = collector.observe(20);

    assert!(matches!(
        failed.state(),
        SystemObservationState::Stale {
            last_success_ms: 10,
            ..
        }
    ));
    assert!(failed.current_value().is_none());
    assert!(failed.last_known_value().is_some());
}

#[test]
fn load_average_uses_physical_core_denominator_when_provider_proves_it() {
    let load = parse_load_average("8.00 4.00 2.00 1/8 42\n", 8, Some(4))
        .expect("load fixture should parse");
    assert_eq!(load.normalized_one_minute, 2.0);
    assert_eq!(load.physical_cores, Some(4));
    assert_eq!(load.normalization_processors(), 4);
}

struct FixtureSleepProbe {
    result:
        Result<Vec<crate::engine::sleep_inhibit::RawSleepInhibitor>, taskforest_core::FailureKind>,
}

impl crate::engine::sleep_inhibit::SleepInhibitorProbe for FixtureSleepProbe {
    fn probe(
        &mut self,
    ) -> Result<Vec<crate::engine::sleep_inhibit::RawSleepInhibitor>, taskforest_core::FailureKind>
    {
        self.result.clone()
    }
}

#[test]
fn host_observation_carries_logind_inhibitor_audit_with_typed_source_truth() {
    use crate::engine::sleep_inhibit::RawSleepInhibitor;
    use taskforest_core::core::power::SleepInhibitorMode;

    let root = fixture_root("sleep-probe");
    fs::create_dir_all(&root).expect("create host fixture");
    fs::write(root.join("uptime"), "10.00 0.00\n").expect("write uptime");
    fs::write(root.join("loadavg"), "0.00 0.00 0.00 1/1 1\n").expect("write loadavg");
    let records = vec![
        RawSleepInhibitor {
            what: "shutdown".into(),
            who: "Chromium".into(),
            why: "Saving browser state".into(),
            mode: "delay".into(),
            uid: 1000,
            pid: 42,
        },
        RawSleepInhibitor {
            what: "sleep".into(),
            who: "OpenCode".into(),
            why: "Active sessions".into(),
            mode: "block".into(),
            uid: 1000,
            pid: 7,
        },
    ];
    let mut collector = LinuxHostTelemetryCollector::with_proc_root_and_probes(
        root.clone(),
        4,
        None,
        Box::new(FixtureSleepProbe {
            result: Ok(records),
        }),
        Box::new(InactiveUsbProbe),
        Box::new(InactiveBacklightProbe),
    );
    let observed = collector.observe(10);
    let facts = observed.current_value().expect("host facts are current");
    let audit = facts
        .sleep_inhibitors
        .current_value()
        .expect("probe supplied inhibitor records");
    assert_eq!(audit.inhibitors.len(), 2);
    assert_eq!(audit.inhibitors[0].who, "OpenCode");
    assert_eq!(audit.inhibitors[0].mode, SleepInhibitorMode::Block);
    assert!(
        observed.sources().iter().any(|source| {
            source.provider.as_str() == "linux.host.logind-inhibitors"
                && matches!(source.outcome, SourceOutcome::Available)
                && source.item_count == 2
        }),
        "the inhibitor source is attributable with its record count"
    );

    let mut failing = LinuxHostTelemetryCollector::with_proc_root_and_probes(
        root.clone(),
        4,
        None,
        Box::new(FixtureSleepProbe {
            result: Err(taskforest_core::FailureKind::ProviderFault),
        }),
        Box::new(InactiveUsbProbe),
        Box::new(InactiveBacklightProbe),
    );
    let observed = failing.observe(20);
    let facts = observed.current_value().expect("host facts are current");
    assert!(facts.sleep_inhibitors.current_value().is_none());
    assert_eq!(
        facts.sleep_inhibitors.availability(),
        taskforest_core::ScalarAvailability::Unavailable(
            taskforest_core::FailureKind::ProviderFault
        )
    );
    assert!(observed.sources().iter().any(|source| {
        source.provider.as_str() == "linux.host.logind-inhibitors"
            && matches!(
                source.outcome,
                SourceOutcome::Unavailable(taskforest_core::FailureKind::ProviderFault)
            )
    }));
    fs::remove_dir_all(root).expect("remove host fixture");
}

struct FixtureUsbProbe {
    result: Result<taskforest_core::UsbRuntimePmAudit, taskforest_core::FailureKind>,
}

impl crate::engine::usb_runtime_pm::UsbRuntimePmProbe for FixtureUsbProbe {
    fn probe(
        &mut self,
    ) -> Result<taskforest_core::UsbRuntimePmAudit, taskforest_core::FailureKind> {
        self.result.clone()
    }
}

#[test]
fn host_observation_carries_usb_runtime_pm_audit_with_typed_source_truth() {
    use taskforest_core::core::power::{
        UsbRuntimePmControl, UsbRuntimePmDevice, UsbRuntimePmStatus, usb_runtime_pm_audit,
    };

    let root = fixture_root("usb-pm-probe");
    fs::create_dir_all(&root).expect("create host fixture");
    fs::write(root.join("uptime"), "10.00 0.00\n").expect("write uptime");
    fs::write(root.join("loadavg"), "0.00 0.00 0.00 1/1 1\n").expect("write loadavg");
    let audit = usb_runtime_pm_audit(vec![UsbRuntimePmDevice {
        bus_id: "3-7".into(),
        vendor_id: Some("3151".into()),
        product_id: Some("5006".into()),
        product: Some("Wireless Keyboard".into()),
        manufacturer: None,
        control: UsbRuntimePmControl::On,
        runtime_status: UsbRuntimePmStatus::Active,
        autosuspend_delay_ms: Some(2000),
    }]);
    let mut collector = LinuxHostTelemetryCollector::with_proc_root_and_probes(
        root.clone(),
        4,
        None,
        Box::new(InactiveSleepProbe),
        Box::new(FixtureUsbProbe {
            result: Ok(audit.clone()),
        }),
        Box::new(InactiveBacklightProbe),
    );
    let observed = collector.observe(10);
    let facts = observed.current_value().expect("host facts are current");
    assert_eq!(facts.usb_runtime_pm.current_value(), Some(&audit));
    assert!(observed.sources().iter().any(|source| {
        source.provider.as_str() == "linux.host.usb-runtime-pm"
            && matches!(source.outcome, SourceOutcome::Available)
            && source.item_count == 1
    }));

    let mut failing = LinuxHostTelemetryCollector::with_proc_root_and_probes(
        root.clone(),
        4,
        None,
        Box::new(InactiveSleepProbe),
        Box::new(FixtureUsbProbe {
            result: Err(taskforest_core::FailureKind::PermissionDenied),
        }),
        Box::new(InactiveBacklightProbe),
    );
    let observed = failing.observe(20);
    let facts = observed.current_value().expect("host facts are current");
    assert!(facts.usb_runtime_pm.current_value().is_none());
    assert_eq!(
        facts.usb_runtime_pm.availability(),
        taskforest_core::ScalarAvailability::Unavailable(
            taskforest_core::FailureKind::PermissionDenied
        )
    );
    fs::remove_dir_all(root).expect("remove host fixture");
}

struct FixtureBacklightProbe {
    result: Result<taskforest_core::DisplayBacklightAudit, taskforest_core::FailureKind>,
}

impl crate::engine::backlight::DisplayBacklightProbe for FixtureBacklightProbe {
    fn probe(
        &mut self,
    ) -> Result<taskforest_core::DisplayBacklightAudit, taskforest_core::FailureKind> {
        self.result.clone()
    }
}

#[test]
fn host_observation_carries_display_backlights_with_typed_source_truth() {
    use taskforest_core::core::power::{DisplayBacklightReading, display_backlight_audit};

    let root = fixture_root("backlight-probe");
    fs::create_dir_all(&root).expect("create host fixture");
    fs::write(root.join("uptime"), "10.00 0.00\n").expect("write uptime");
    fs::write(root.join("loadavg"), "0.00 0.00 0.00 1/1 1\n").expect("write loadavg");
    let audit = display_backlight_audit(vec![DisplayBacklightReading {
        device: "intel_backlight".into(),
        connector: Some("eDP-1".into()),
        brightness: 171,
        actual_brightness: Some(171),
        max_brightness: 496,
        bl_power: Some(0),
        backlight_type: Some("raw".into()),
        scale: Some("unknown".into()),
    }]);
    let mut collector = LinuxHostTelemetryCollector::with_proc_root_and_probes(
        root.clone(),
        4,
        None,
        Box::new(InactiveSleepProbe),
        Box::new(InactiveUsbProbe),
        Box::new(FixtureBacklightProbe {
            result: Ok(audit.clone()),
        }),
    );
    let observed = collector.observe(10);
    let facts = observed.current_value().expect("host facts are current");
    assert_eq!(facts.display_backlights.current_value(), Some(&audit));
    assert!(observed.sources().iter().any(|source| {
        source.provider.as_str() == "linux.host.display-backlight"
            && matches!(source.outcome, SourceOutcome::Available)
            && source.item_count == 1
    }));

    let mut failing = LinuxHostTelemetryCollector::with_proc_root_and_probes(
        root.clone(),
        4,
        None,
        Box::new(InactiveSleepProbe),
        Box::new(InactiveUsbProbe),
        Box::new(FixtureBacklightProbe {
            result: Err(taskforest_core::FailureKind::Unsupported),
        }),
    );
    let observed = failing.observe(20);
    let facts = observed.current_value().expect("host facts are current");
    assert!(facts.display_backlights.current_value().is_none());
    assert_eq!(
        facts.display_backlights.availability(),
        taskforest_core::ScalarAvailability::Unavailable(taskforest_core::FailureKind::Unsupported)
    );
    fs::remove_dir_all(root).expect("remove host fixture");
}
