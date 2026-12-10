//! System-page section projections (GPUI System page, text form).
//!
//! The section vocabulary and order mirror GPUI's header pills
//! (Dashboard / Hardware / Health). The Hardware body folds the
//! shared system-information groups — the single cross-frontend owner
//! projection the About surface also binds; GPUI's graphical hero/
//! tile/card rendering, memory-inventory card, and copy affordance
//! stay deferred (NSH-0701). The Health body reuses the system-health
//! builder behind the health bar.

use taskforest_core::core::appearance::DesktopAppearance;
use taskforest_core::core::hardware::HardwareInfo;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_shell::presentation::system_information::groups;

/// The section pill order GPUI's System header renders.
pub(crate) const SYSTEM_SECTIONS: [SystemPageSection; 3] = [
    SystemPageSection::Dashboard,
    SystemPageSection::Hardware,
    SystemPageSection::Health,
];

/// Stable view-model token for one section (pill identity).
#[must_use]
pub(crate) const fn section_token(section: SystemPageSection) -> &'static str {
    match section {
        SystemPageSection::Dashboard => "dashboard",
        SystemPageSection::Hardware => "hardware",
        SystemPageSection::Health => "health",
    }
}

/// Owner locale key for one section pill label (GPUI pill copy).
#[must_use]
pub(crate) const fn section_label_key(section: SystemPageSection) -> &'static str {
    match section {
        SystemPageSection::Dashboard => "dashboard.title",
        SystemPageSection::Hardware => "dashboard.hardware",
        SystemPageSection::Health => "health.title",
    }
}

/// Hardware section body: grouped owner rows in group order. No
/// hardware fact renders the shared unavailable line, never a
/// fabricated group.
pub(super) fn hardware_text(
    hardware: Option<&HardwareInfo>,
    appearance: DesktopAppearance,
) -> String {
    let Some(hardware) = hardware else {
        return t("empty.unavailable_title").to_owned();
    };
    let mut out = String::new();
    for group in groups(hardware, appearance) {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(t(group.title_key));
        for row in group.rows {
            out.push_str(&format!("\n{}: {}", t(row.label_key), row.value));
        }
    }
    out
}
