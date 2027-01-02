//! Stable scene and route tokens for the 0.9 operations settings surfaces
//! (UIFRAME-159).
//!
//! These tokens are the shared registration points NSH and TUI bind for the
//! ops settings page, the consent gate, each per-setting panel and the
//! multi-host inventory. The registry references existing `FeatureId`s where
//! one is suitable and never mutates the feature-coverage registry.

use crate::feature_coverage::FeatureId;

use super::vocabulary::{OPS_SETTINGS, OpsSettingId, OpsSettingSpec, ops_setting_spec};

/// Stable scene token of the 0.9 operations settings page.
pub const OPS_SETTINGS_PAGE_SCENE: &str = "ops.settings.page";
/// Stable scene token of the shared consent-gate panel.
pub const OPS_SETTINGS_CONSENT_SCENE: &str = "ops.settings.consent-gate";
/// Stable scene token of the multi-host identity inventory panel.
pub const OPS_MULTI_HOST_SCENE: &str = "ops.hosts.inventory";

/// One registered ops-settings scene or panel route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpsSceneSpec {
    pub scene_token: &'static str,
    pub setting: Option<OpsSettingId>,
    pub feature: Option<FeatureId>,
}

const fn panel(setting: OpsSettingId) -> OpsSceneSpec {
    let spec = ops_setting_spec(setting);
    OpsSceneSpec {
        scene_token: spec.scene_token,
        setting: Some(setting),
        feature: spec.feature,
    }
}

/// The one registry of ops-settings scenes and panels, in canonical order.
pub const OPS_SCENES: [OpsSceneSpec; 13] = [
    OpsSceneSpec {
        scene_token: OPS_SETTINGS_PAGE_SCENE,
        setting: None,
        feature: None,
    },
    OpsSceneSpec {
        scene_token: OPS_SETTINGS_CONSENT_SCENE,
        setting: None,
        feature: None,
    },
    panel(OpsSettingId::Exporter),
    panel(OpsSettingId::ScheduledSnapshots),
    panel(OpsSettingId::AlertRouting),
    panel(OpsSettingId::HistoryRetention),
    panel(OpsSettingId::RemoteHosts),
    panel(OpsSettingId::McpService),
    panel(OpsSettingId::LocalWebDashboard),
    panel(OpsSettingId::ResidentMonitoring),
    panel(OpsSettingId::ProcessAutomation),
    panel(OpsSettingId::ResourceBudget),
    OpsSceneSpec {
        scene_token: OPS_MULTI_HOST_SCENE,
        setting: None,
        feature: None,
    },
];

/// Resolve one registered ops scene by its stable token.
#[must_use]
pub fn ops_scene_spec(scene_token: &str) -> Option<OpsSceneSpec> {
    OPS_SCENES
        .iter()
        .find(|spec| spec.scene_token == scene_token)
        .copied()
}

/// Resolve the setting panel registered for one stable scene token.
#[must_use]
pub fn ops_setting_for_scene(scene_token: &str) -> Option<OpsSettingSpec> {
    OPS_SETTINGS
        .iter()
        .find(|spec| spec.scene_token == scene_token)
        .copied()
}
