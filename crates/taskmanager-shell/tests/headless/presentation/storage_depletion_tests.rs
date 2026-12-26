use super::*;
use crate::fixture::{demo_app, health::seed_shell_health};
use taskforest_core::core::storage_depletion::{
    StorageAxisDepletion, StorageDepletionProjection, StorageDepletionTracker,
};
use taskmanager_application::i18n::{Language, set_language};

fn axis(rate: Option<f64>, hours: Option<f64>) -> StorageAxisDepletion {
    StorageAxisDepletion {
        used: 200,
        capacity: 1_000,
        observed_at_ms: 3_601_000,
        rate_per_hour: rate,
        hours_remaining: hours,
    }
}

#[test]
fn depletion_rows_render_countdown_stable_and_collecting_states() {
    set_language(Language::En);
    let countdown = depletion_rows(&StorageDepletionProjection {
        space: Some(axis(Some(100.0), Some(8.0))),
        inodes: Some(axis(Some(1_000.0), Some(0.5))),
    });
    assert_eq!(countdown.len(), 2);
    assert_eq!(countdown[0].0, t("health.space_countdown"));
    assert!(countdown[0].1.contains(&duration(8 * 3_600)));
    assert!(countdown[0].1.ends_with(&format!("{}/h", bytes(100))));
    assert_eq!(countdown[1].0, t("health.inode_countdown"));
    assert!(countdown[1].1.contains(&duration(1_800)));
    assert!(countdown[1].1.ends_with("1000.0/h"));

    let stable = space_depletion_text(axis(Some(0.0), None));
    assert_eq!(stable, t("health.depletion_stable"));
    let collecting = inode_depletion_text(axis(None, None));
    assert_eq!(collecting, t("health.depletion_collecting"));

    let empty = depletion_rows(&StorageDepletionProjection::default());
    assert!(
        empty.is_empty(),
        "an unobserved axis adds no fabricated row"
    );
}

#[test]
fn seed_shell_health_folds_space_and_inode_depletion_history() {
    let mut app = demo_app();
    seed_shell_health(&mut app);
    let root = app
        .projection()
        .storage_depletion_projection(std::path::Path::new("/"))
        .expect("root depletion projection");
    let space = root.space.expect("root space history");
    let expected_space_rate = 2.0 * 1024.0 * 1024.0 * 1024.0;
    assert!((space.rate_per_hour.expect("space rate") - expected_space_rate).abs() < 0.001);
    assert!(space.hours_remaining.expect("space countdown") > 200.0);
    assert_eq!(
        root.inodes, None,
        "root inode count is absent in the fixture"
    );

    let archive = app
        .projection()
        .storage_depletion_projection(std::path::Path::new("/srv/archive"))
        .expect("archive depletion projection");
    assert_eq!(
        archive.space, None,
        "archive has no measured partition space"
    );
    let inodes = archive.inodes.expect("archive inode history");
    assert!((inodes.rate_per_hour.expect("inode rate") - 1_000.0).abs() < 0.001);
    assert!((inodes.hours_remaining.expect("inode countdown") - 76.0).abs() < 0.001);
}

#[test]
fn tracker_projects_independently_observed_axes_without_fabricating_rates() {
    let tracker = StorageDepletionTracker::default();
    assert_eq!(tracker.projection_for(std::path::Path::new("/")), None);
    set_language(Language::Zh);
    let rows = depletion_rows(&StorageDepletionProjection {
        space: Some(axis(Some(100.0), Some(8.0))),
        inodes: None,
    });
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, t("health.space_countdown"));
    set_language(Language::En);
}
