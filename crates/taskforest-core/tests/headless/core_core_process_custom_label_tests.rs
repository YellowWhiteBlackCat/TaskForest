//! Pure behavior for custom process labels over the shared projection.

use crate::core::ScalarObservation;
use crate::core::process::{
    ProcessCustomLabel, ProcessCustomLabelConfig, ProcessCustomLabelError, ProcessItem,
    ProcessLiveKey, ProcessScalarObservations, process_custom_label_for,
    remove_process_custom_label, sanitize_process_custom_label, set_process_custom_label,
};

fn process(pid: u32, token: u64, name: &str) -> ProcessItem {
    ProcessItem::new(pid, name).with_scalar_observations(ProcessScalarObservations {
        start_token: ScalarObservation::available(token, 1),
        ..ProcessScalarObservations::default()
    })
}

fn config(
    pid: u32,
    token: u64,
    alias: &str,
    category: &str,
    highlight: bool,
) -> ProcessCustomLabelConfig {
    ProcessCustomLabelConfig {
        pid,
        start_token: token,
        alias: alias.to_owned(),
        category: category.to_owned(),
        highlight,
    }
}

#[test]
fn sanitize_trims_collapses_and_bounds_label_text() {
    let raw = config(42, 100, "  Editor   workspace  ", "work\ncategory", true);
    let normalized = sanitize_process_custom_label(&raw).expect("valid label");
    assert_eq!(normalized.alias, "Editor workspace");
    assert_eq!(normalized.category, "work category");
    assert!(normalized.highlight);

    let long_alias = "a".repeat(200);
    let bounded = sanitize_process_custom_label(&config(42, 100, &long_alias, "cat", false))
        .expect("bounded label");
    assert_eq!(
        bounded.alias.chars().count(),
        crate::core::process::MAX_PROCESS_LABEL_ALIAS_CHARS
    );
    assert_eq!(bounded.category, "cat");
}

#[test]
fn invalid_identity_and_empty_text_are_rejected_honestly() {
    assert_eq!(
        sanitize_process_custom_label(&config(0, 100, "Editor", "work", false)),
        Err(ProcessCustomLabelError::MissingIdentity)
    );
    assert_eq!(
        sanitize_process_custom_label(&config(42, 0, "Editor", "work", false)),
        Err(ProcessCustomLabelError::MissingIdentity)
    );
    assert_eq!(
        sanitize_process_custom_label(&config(42, 100, "   ", "\t", true)),
        Err(ProcessCustomLabelError::Empty)
    );
    assert_eq!(
        ProcessCustomLabelError::MissingIdentity.stable_code(),
        "missing_identity"
    );
    assert_eq!(ProcessCustomLabelError::Empty.stable_code(), "empty");
}

#[test]
fn set_replaces_same_identity_and_retains_newest_bounded_windows() {
    let mut labels = Vec::new();
    let first = set_process_custom_label(&mut labels, &config(42, 100, "Old", "work", false))
        .expect("first label");
    set_process_custom_label(&mut labels, &config(42, 100, "New", "focus", true))
        .expect("replacement");
    assert_eq!(labels.len(), 1);
    assert_eq!(first.alias, "Old");
    assert_eq!(labels[0].alias, "New");
    assert!(labels[0].highlight);

    for index in 0..(crate::core::process::MAX_PROCESS_CUSTOM_LABELS + 4) {
        set_process_custom_label(
            &mut labels,
            &config(
                10_000 + index as u32,
                200 + index as u64,
                "alias",
                "cat",
                false,
            ),
        )
        .expect("bounded label");
    }
    assert_eq!(
        labels.len(),
        crate::core::process::MAX_PROCESS_CUSTOM_LABELS
    );
    assert_eq!(labels[0].pid, 10_004);
}

#[test]
fn resolution_is_exact_by_live_identity_and_never_matches_a_recycled_pid() {
    let labels = vec![config(42, 100, "Editor", "work", true)];
    let original = process(42, 100, "zed");
    let resolved = process_custom_label_for(&original, &labels).expect("exact live match");
    assert_eq!(resolved.alias.as_deref(), Some("Editor"));
    assert_eq!(resolved.category.as_deref(), Some("work"));
    assert!(resolved.highlight);

    let recycled = process(42, 101, "zed");
    assert_eq!(process_custom_label_for(&recycled, &labels), None);
    let missing_token = ProcessItem::new(42, "zed");
    assert_eq!(process_custom_label_for(&missing_token, &labels), None);
    assert_eq!(
        process_custom_label_for(&original, &[config(42, 100, " ", " ", true)]),
        None
    );
}

#[test]
fn removal_only_affects_the_exact_identity() {
    let mut labels = vec![
        config(42, 100, "Editor", "work", false),
        config(42, 101, "Other", "util", false),
    ];
    let target = ProcessLiveKey::new(42, 100).expect("valid target");
    assert!(remove_process_custom_label(&mut labels, target));
    assert_eq!(labels.len(), 1);
    assert_eq!(labels[0].start_token, 101);
    assert!(!remove_process_custom_label(&mut labels, target));
}

#[test]
fn resolved_label_exposes_only_configured_fields() {
    let item = process(7, 70, "worker");
    let labels = vec![config(7, 70, "", "batch", false)];
    assert_eq!(
        process_custom_label_for(&item, &labels),
        Some(ProcessCustomLabel {
            alias: None,
            category: Some("batch".to_owned()),
            highlight: false,
        })
    );
}
