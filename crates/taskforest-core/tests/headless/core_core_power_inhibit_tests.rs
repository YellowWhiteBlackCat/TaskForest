use super::*;

fn inhibitor(
    what: &str,
    who: &str,
    why: &str,
    mode: SleepInhibitorMode,
    pid: u32,
) -> SleepInhibitor {
    SleepInhibitor {
        what: what.into(),
        who: who.into(),
        why: why.into(),
        mode,
        uid: 1000,
        pid,
    }
}

#[test]
fn mode_parse_accepts_public_tokens_and_rejects_unknown_spellings() {
    assert_eq!(
        SleepInhibitorMode::parse("block"),
        Some(SleepInhibitorMode::Block)
    );
    assert_eq!(
        SleepInhibitorMode::parse("  DELAY "),
        Some(SleepInhibitorMode::Delay)
    );
    assert_eq!(SleepInhibitorMode::parse(""), None);
    assert_eq!(SleepInhibitorMode::parse("hold"), None);
    assert_eq!(SleepInhibitorMode::Block.as_str(), "block");
    assert!(SleepInhibitorMode::Block.is_blocking());
    assert!(!SleepInhibitorMode::Delay.is_blocking());
}

#[test]
fn sleep_inhibit_audit_orders_blocking_first_normalizes_and_deduplicates() {
    let audit = sleep_inhibit_audit(vec![
        inhibitor(
            "shutdown",
            "Chromium",
            "Save state",
            SleepInhibitorMode::Delay,
            42,
        ),
        inhibitor(
            " sleep ",
            " OpenCode ",
            " active session ",
            SleepInhibitorMode::Block,
            7,
        ),
        inhibitor(
            "sleep",
            "OpenCode",
            "active session",
            SleepInhibitorMode::Block,
            7,
        ),
        inhibitor("idle", "player", "playback", SleepInhibitorMode::Delay, 9),
    ]);
    assert_eq!(audit.truncated_count, 0);
    assert_eq!(audit.inhibitors.len(), 3, "exact duplicate folds away");
    assert_eq!(audit.blocking_count(), 1);
    assert_eq!(audit.delaying_count(), 2);
    assert_eq!(audit.sleep_target_count(), 1);
    assert_eq!(audit.inhibitors[0].mode, SleepInhibitorMode::Block);
    assert_eq!(audit.inhibitors[0].who, "OpenCode");
    assert_eq!(audit.inhibitors[0].what, "sleep");
    assert_eq!(audit.inhibitors[0].why, "active session");
    assert!(audit.inhibitors[0].blocks_sleep());
    assert_eq!(audit.inhibitors[1].what, "idle");
    assert_eq!(audit.inhibitors[2].what, "shutdown");
}

#[test]
fn sleep_inhibit_audit_bounds_records_and_reports_truncation() {
    let mut observations: Vec<SleepInhibitor> = (0..70)
        .map(|index| {
            inhibitor(
                "sleep",
                &format!("worker-{index:02}"),
                "background",
                SleepInhibitorMode::Delay,
                index,
            )
        })
        .collect();
    observations.push(inhibitor(
        "sleep",
        "OpenCode",
        "session",
        SleepInhibitorMode::Block,
        900,
    ));
    let audit = sleep_inhibit_audit(observations);
    assert_eq!(audit.inhibitors.len(), MAX_SLEEP_INHIBITORS);
    assert_eq!(audit.truncated_count, 7);
    assert_eq!(audit.blocking_count(), 1);
    assert_eq!(audit.delaying_count(), MAX_SLEEP_INHIBITORS - 1);
    assert_eq!(audit.inhibitors[0].who, "OpenCode");
    assert!(!audit.is_empty());
}

#[test]
fn empty_audit_keeps_clean_collection_distinct() {
    let audit = sleep_inhibit_audit(Vec::new());
    assert!(audit.is_empty());
    assert_eq!(audit.blocking_count(), 0);
    assert_eq!(audit.delaying_count(), 0);
    assert_eq!(audit.sleep_target_count(), 0);
    assert!(!inhibitor("shutdown", "a", "b", SleepInhibitorMode::Delay, 1).blocks_sleep());
    assert!(inhibitor("sleep:idle", "a", "b", SleepInhibitorMode::Delay, 1).blocks_sleep());
}
