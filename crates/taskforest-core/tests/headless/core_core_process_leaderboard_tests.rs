//! Pure behavior for process leaderboard ranking and rank-shift evolution.

use crate::core::process::{
    LeaderboardMetric, LeaderboardMovement, MAX_LEADERBOARD_ROWS, ProcessItem,
    ProcessScalarObservations, leaderboard_evolution,
};
use crate::core::{FailureKind, ScalarObservation};

fn process(pid: u32, token: u64, name: &str, cpu: Option<f32>, memory: Option<u64>) -> ProcessItem {
    let mut item = ProcessItem::new(pid, name);
    item.apply_scalar_observations(ProcessScalarObservations {
        start_token: ScalarObservation::available(token, 1),
        cpu_percentage: cpu.map_or_else(
            || ScalarObservation::unavailable(FailureKind::Unsupported),
            |value| ScalarObservation::available(value, 1),
        ),
        memory_bytes: memory.map_or_else(
            || ScalarObservation::unavailable(FailureKind::Unsupported),
            |value| ScalarObservation::available(value, 1),
        ),
        ..ProcessScalarObservations::default()
    });
    item
}

#[test]
fn cpu_and_memory_rankings_sort_descending_with_deterministic_ties() {
    let before = [
        process(1, 10, "alpha", Some(20.0), Some(100)),
        process(2, 20, "beta", Some(20.0), Some(300)),
        process(3, 30, "gamma", Some(5.0), Some(50)),
        process(4, 40, "no-cpu", None, Some(80)),
    ];
    let cpu = leaderboard_evolution(None, &before, LeaderboardMetric::Cpu, 8);
    assert_eq!(cpu.len(), 3);
    assert_eq!(cpu[0].name, "alpha");
    assert_eq!(cpu[0].current_rank, Some(1));
    assert_eq!(cpu[1].name, "beta");
    assert_eq!(cpu[1].current_rank, Some(2));
    assert_eq!(cpu[2].name, "gamma");
    assert_eq!(cpu[2].movement, LeaderboardMovement::New);
    assert!(!cpu.iter().any(|row| row.name == "no-cpu"));

    let memory = leaderboard_evolution(None, &before, LeaderboardMetric::Memory, 8);
    assert_eq!(
        memory
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>(),
        ["beta", "alpha", "no-cpu", "gamma"]
    );
}

#[test]
fn evolution_reports_new_exited_rose_fell_and_steady_by_exact_live_key() {
    let before = [
        process(1, 10, "steady", Some(50.0), Some(100)),
        process(2, 20, "falls", Some(30.0), Some(100)),
        process(3, 30, "rises", Some(5.0), Some(100)),
        process(4, 40, "exits", Some(20.0), Some(100)),
    ];
    let after = [
        process(1, 10, "steady", Some(50.0), Some(100)),
        process(2, 20, "falls", Some(1.0), Some(100)),
        process(3, 30, "rises", Some(40.0), Some(100)),
        process(5, 50, "arrives", Some(35.0), Some(100)),
    ];
    let rows = leaderboard_evolution(Some(&before), &after, LeaderboardMetric::Cpu, 4);
    let movement = |name: &str| {
        rows.iter()
            .find(|row| row.name == name)
            .unwrap_or_else(|| panic!("missing {name}"))
    };
    let rises = movement("rises");
    assert_eq!(rises.movement, LeaderboardMovement::Rose);
    assert_eq!(
        (rises.previous_rank, rises.current_rank),
        (Some(4), Some(2))
    );
    let steady = movement("steady");
    assert_eq!(steady.movement, LeaderboardMovement::Steady);
    let falls = movement("falls");
    assert_eq!(falls.movement, LeaderboardMovement::Fell);
    assert_eq!(
        (falls.previous_rank, falls.current_rank),
        (Some(2), Some(4))
    );
    assert_eq!(falls.previous_cpu_pct, Some(30.0));
    assert_eq!(falls.current_cpu_pct, Some(1.0));
    let arrives = movement("arrives");
    assert_eq!(arrives.movement, LeaderboardMovement::New);
    let exits = movement("exits");
    assert_eq!(exits.movement, LeaderboardMovement::Exited);
    assert_eq!(exits.current_rank, None);
    assert_eq!(rows.len(), 5);
}

#[test]
fn recycled_pid_is_an_exit_plus_entry_not_a_rank_move() {
    let before = [process(42, 100, "old", Some(50.0), Some(100))];
    let after = [process(42, 101, "new", Some(50.0), Some(100))];
    let rows = leaderboard_evolution(Some(&before), &after, LeaderboardMetric::Cpu, 4);
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .any(|row| row.name == "old" && row.movement == LeaderboardMovement::Exited)
    );
    assert!(
        rows.iter()
            .any(|row| row.name == "new" && row.movement == LeaderboardMovement::New)
    );
}

#[test]
fn rows_are_bounded_and_out_of_scope_standings_are_not_rendered() {
    let before: Vec<_> = (0..(MAX_LEADERBOARD_ROWS + 5))
        .map(|index| {
            process(
                index as u32 + 1,
                index as u64 + 1,
                "before",
                Some(100.0 - index as f32),
                Some(10),
            )
        })
        .collect();
    let after: Vec<_> = (0..(MAX_LEADERBOARD_ROWS + 5))
        .map(|index| {
            process(
                index as u32 + 1,
                index as u64 + 1,
                "after",
                Some(index as f32 + 1.0),
                Some(10),
            )
        })
        .collect();
    let rows = leaderboard_evolution(
        Some(&before),
        &after,
        LeaderboardMetric::Cpu,
        MAX_LEADERBOARD_ROWS,
    );
    assert!(rows.len() <= MAX_LEADERBOARD_ROWS * 2);
    assert!(rows.iter().all(|row| {
        row.current_rank
            .is_some_and(|rank| rank as usize <= MAX_LEADERBOARD_ROWS)
            || row
                .previous_rank
                .is_some_and(|rank| rank as usize <= MAX_LEADERBOARD_ROWS)
    }));
    assert!(leaderboard_evolution(Some(&before), &after, LeaderboardMetric::Cpu, 0).is_empty());
}
