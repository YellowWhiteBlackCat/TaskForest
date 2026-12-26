use super::*;
use taskforest_core::core::power::{MAX_SLEEP_INHIBITORS, SleepInhibitorMode};

fn raw(mode: &str, who: &str) -> RawSleepInhibitor {
    RawSleepInhibitor {
        what: "sleep".into(),
        who: who.into(),
        why: "reason".into(),
        mode: mode.into(),
        uid: 1000,
        pid: 42,
    }
}

#[test]
fn raw_inhibitor_records_parse_modes_and_fold_into_the_core_audit() {
    let audit = sleep_inhibit_audit_from_raw(vec![
        raw("delay", "NetworkManager"),
        raw("block", "OpenCode"),
    ])
    .expect("valid logind mode tokens convert");
    assert_eq!(audit.blocking_count(), 1);
    assert_eq!(audit.delaying_count(), 1);
    assert_eq!(audit.inhibitors[0].who, "OpenCode");
    assert_eq!(audit.inhibitors[1].who, "NetworkManager");
    assert!(
        sleep_inhibit_audit_from_raw(vec![raw("hold", "bad")]).is_err(),
        "an unknown mode token fails the source instead of inventing a delay"
    );
}

#[test]
#[ignore = "host-dependent: queries the live system logind D-Bus service"]
fn live_logind_inhibitors_convert_to_typed_audit() {
    let mut probe = LogindSleepInhibitorProbe::new();
    let records = probe
        .probe()
        .expect("live system bus logind ListInhibitors succeeds");
    let audit = sleep_inhibit_audit_from_raw(records)
        .expect("live logind records pass the mode vocabulary");
    assert_eq!(
        audit.blocking_count() + audit.delaying_count(),
        audit.inhibitors.len()
    );
    assert_eq!(
        audit.inhibitors.len().min(MAX_SLEEP_INHIBITORS),
        audit.inhibitors.len()
    );
    for inhibitor in &audit.inhibitors {
        assert!(!inhibitor.what.trim().is_empty());
        assert!(!inhibitor.who.trim().is_empty());
        assert!(SleepInhibitorMode::parse(inhibitor.mode.as_str()) == Some(inhibitor.mode));
    }
    eprintln!(
        "live logind inhibitors: {} block, {} delay, {} sleep-target, truncated={}",
        audit.blocking_count(),
        audit.delaying_count(),
        audit.sleep_target_count(),
        audit.truncated_count
    );
}
