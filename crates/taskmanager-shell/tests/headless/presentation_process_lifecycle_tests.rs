use super::{ProcessLifecycleKind, process_lifecycle_events};
use taskforest_core::core::process::ProcessItem;

fn item(pid: u32, name: &str) -> ProcessItem {
    ProcessItem::new(pid, name)
}

#[test]
fn lifecycle_diff_classifies_start_exit_and_exec() {
    let previous = vec![item(10, "alpha"), item(20, "beta"), item(30, "gamma")];
    let mut renamed = item(30, "gamma-next");
    renamed.parent_pid = Some(1);
    let current = vec![item(20, "beta"), renamed, item(40, "delta")];

    let events = process_lifecycle_events(&previous, &current, 5_000);

    let kinds: Vec<(ProcessLifecycleKind, u32)> = events.iter().map(|e| (e.kind, e.pid)).collect();
    assert_eq!(
        kinds,
        [
            (ProcessLifecycleKind::Exec, 30),
            (ProcessLifecycleKind::Started, 40),
            (ProcessLifecycleKind::Exited, 10),
        ],
        "exec and start follow current order; vanished exits trail in pid order"
    );
    assert_eq!(events[0].name, "gamma-next");
    assert_eq!(events[0].observed_at_ms, 5_000);
}

#[test]
fn lifecycle_diff_is_empty_for_unchanged_inventory() {
    let rows = vec![item(1, "init"), item(2, "worker")];
    assert!(process_lifecycle_events(&rows, &rows, 1).is_empty());
    assert!(process_lifecycle_events(&[], &[], 1).is_empty());
}
