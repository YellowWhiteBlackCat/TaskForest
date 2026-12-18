//! Settings field policy: section order and the effective-font summary.

use super::{
    FontRole, SETTINGS_SECTION_ADDITIONAL_SETUP, SETTINGS_SECTION_APPS, SETTINGS_SECTION_DEVICES,
    SETTINGS_SECTION_GRAPH_SETTINGS, SETTINGS_SECTION_HISTORY, SETTINGS_SECTION_PERFORMANCE,
    SETTINGS_SECTION_PRIVILEGES, effective_font_summary_tokens,
};

#[test]
fn legacy_system_order_keeps_setup_optional() {
    let without_setup = [
        SETTINGS_SECTION_DEVICES,
        SETTINGS_SECTION_PRIVILEGES,
        SETTINGS_SECTION_PERFORMANCE,
        SETTINGS_SECTION_GRAPH_SETTINGS,
        SETTINGS_SECTION_APPS,
        SETTINGS_SECTION_HISTORY,
    ];
    let with_setup = [
        SETTINGS_SECTION_DEVICES,
        SETTINGS_SECTION_ADDITIONAL_SETUP,
        SETTINGS_SECTION_PRIVILEGES,
        SETTINGS_SECTION_PERFORMANCE,
        SETTINGS_SECTION_GRAPH_SETTINGS,
        SETTINGS_SECTION_APPS,
        SETTINGS_SECTION_HISTORY,
    ];
    assert_eq!(
        without_setup,
        [
            "settings.section.devices",
            "settings.section.privileges",
            "settings.section.performance",
            "settings.section.graph_settings",
            "settings.section.apps",
            "settings.section.history_persistence",
        ]
    );
    assert_eq!(
        with_setup,
        [
            "settings.section.devices",
            "settings.section.additional_setup",
            "settings.section.privileges",
            "settings.section.performance",
            "settings.section.graph_settings",
            "settings.section.apps",
            "settings.section.history_persistence",
        ]
    );
}

#[test]
fn resolves_bundled_roles_into_the_localized_summary() {
    let summary = effective_font_summary_tokens(
        FontRole::Ui.bundled_family(),
        FontRole::Mono.bundled_family(),
        "GNOME",
    );
    assert!(summary.contains(FontRole::Ui.bundled_family()));
    assert!(summary.contains(FontRole::Mono.bundled_family()));
    assert!(!summary.contains("{ui}"));
    assert!(!summary.contains("{mono}"));
}
