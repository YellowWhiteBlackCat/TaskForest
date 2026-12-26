use taskforest_core::core::process::{
    LeaderboardEvolutionRow, LeaderboardMetric, LeaderboardMovement,
};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::{Language, t, with_language};

use super::{leaderboard_position_text, leaderboard_row_texts, leaderboard_summary};

fn rows() -> Vec<LeaderboardEvolutionRow> {
    vec![
        LeaderboardEvolutionRow {
            pid: 8842,
            name: "cargo".into(),
            previous_rank: Some(4),
            current_rank: Some(1),
            movement: LeaderboardMovement::Rose,
            previous_cpu_pct: Some(2.9),
            current_cpu_pct: Some(48.0),
            previous_memory_bytes: Some(512 * 1024 * 1024),
            current_memory_bytes: Some(2 * 1024 * 1024 * 1024),
        },
        LeaderboardEvolutionRow {
            pid: 77,
            name: "leaver".into(),
            previous_rank: Some(3),
            current_rank: None,
            movement: LeaderboardMovement::Exited,
            previous_cpu_pct: Some(12.0),
            current_cpu_pct: None,
            previous_memory_bytes: Some(64 * 1024 * 1024),
            current_memory_bytes: None,
        },
        LeaderboardEvolutionRow {
            pid: 9002,
            name: "worker".into(),
            previous_rank: None,
            current_rank: Some(2),
            movement: LeaderboardMovement::New,
            previous_cpu_pct: None,
            current_cpu_pct: Some(31.5),
            previous_memory_bytes: None,
            current_memory_bytes: None,
        },
    ]
}

#[test]
fn row_texts_preserve_rank_movement_resources_and_exited_fallback() {
    with_language(Language::En, || {
        let texts =
            leaderboard_row_texts(&rows(), LeaderboardMetric::Cpu, UnitPreferences::default());
        assert_eq!(texts.len(), 3);
        assert_eq!(texts[0].movement, "↑ Rose");
        assert_eq!(texts[0].rank, "#4 → #1");
        assert_eq!(texts[0].identity, "cargo (8842)");
        assert!(texts[0].detail.contains("48.0%"));
        assert!(texts[0].detail.contains("2.0 GiB"));
        assert_eq!(texts[1].movement, "- Exited");
        assert_eq!(texts[1].rank, "#3 → —");
        assert!(texts[1].detail.contains("12.0%"));
        assert!(texts[1].detail.contains("64.0 MiB"));
        assert_eq!(texts[2].movement, "+ New");
        assert_eq!(texts[2].rank, "#2");
        assert!(texts[2].detail.contains("31.5%"));
        assert!(texts[2].detail.contains("Mem —"));
        assert_eq!(texts[0].movement_kind, LeaderboardMovement::Rose);
        assert_eq!(texts[0].metric_value, "48.0%");
        assert_eq!(texts[0].bar_fraction, 1.0);
        assert_eq!(texts[1].movement_kind, LeaderboardMovement::Exited);
        assert_eq!(texts[1].metric_value, "12.0%");
        assert!(texts[1].bar_fraction == 0.0);
        let memory = leaderboard_row_texts(
            &rows(),
            LeaderboardMetric::Memory,
            UnitPreferences::default(),
        );
        assert_eq!(memory[0].metric_value, "2.0 GiB");
        assert_eq!(memory[2].metric_value, "—");
    });
}

#[test]
fn summary_and_position_use_owner_copy_and_relative_clock() {
    with_language(Language::En, || {
        let summary = leaderboard_summary(&rows());
        assert_eq!(summary, "1 rose · 0 fell · 1 new · 1 exited");
        let position = leaderboard_position_text(1, 3, 305_000, 5_000);
        assert_eq!(position, "Sample 2/3 · T+05:00");
    });
    with_language(Language::Zh, || {
        let texts =
            leaderboard_row_texts(&rows(), LeaderboardMetric::Cpu, UnitPreferences::default());
        assert_eq!(texts[0].movement, format!("↑ {}", t("leaderboard.rose")));
    });
}
