use taskforest_core::core::process::custom_label::{ProcessCustomLabel, ProcessCustomLabelError};
use taskmanager_application::i18n::{Language, t, with_language};

use super::{
    process_custom_label_badge, process_custom_label_error_text, process_custom_label_name,
    process_custom_label_row_text,
};

#[test]
fn alias_replaces_the_row_name_only_when_configured() {
    let label = ProcessCustomLabel {
        alias: Some("Editor".into()),
        category: Some("work".into()),
        highlight: false,
    };
    assert_eq!(process_custom_label_name("zed", None), "zed");
    assert_eq!(process_custom_label_name("zed", Some(&label)), "Editor");
    assert_eq!(process_custom_label_row_text("zed", None), "zed");
    assert_eq!(
        process_custom_label_row_text("zed", Some(&label)),
        "Editor · work"
    );
}

#[test]
fn highlight_badge_uses_the_shared_localized_marker_and_category() {
    let plain = ProcessCustomLabel {
        alias: None,
        category: Some("batch".into()),
        highlight: false,
    };
    let highlighted = ProcessCustomLabel {
        highlight: true,
        ..plain.clone()
    };
    with_language(Language::En, || {
        assert_eq!(process_custom_label_badge(&plain).as_deref(), Some("batch"));
        assert_eq!(
            process_custom_label_badge(&highlighted),
            Some(t("proc.custom_label_highlight_badge").replace("{label}", "batch"))
        );
        assert_eq!(
            process_custom_label_row_text("zed", Some(&highlighted)),
            format!(
                "zed · {}",
                t("proc.custom_label_highlight_badge").replace("{label}", "batch")
            )
        );
    });
}

#[test]
fn absent_category_has_no_badge_and_validation_errors_resolve_to_copy() {
    let alias_only = ProcessCustomLabel {
        alias: Some("Editor".into()),
        category: None,
        highlight: true,
    };
    assert_eq!(process_custom_label_badge(&alias_only), None);
    assert_eq!(
        process_custom_label_row_text("zed", Some(&alias_only)),
        "Editor"
    );
    with_language(Language::En, || {
        assert_eq!(
            process_custom_label_error_text(ProcessCustomLabelError::Empty),
            t("proc.custom_label_empty")
        );
        assert_eq!(
            process_custom_label_error_text(ProcessCustomLabelError::MissingIdentity),
            t("proc.custom_label_identity_unavailable")
        );
    });
}
