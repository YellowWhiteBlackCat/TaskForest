//! Sidebar device-row icon glyph fallbacks.

use super::device_icon_path;
use taskmanager_assets::icon_path;

#[test]
fn dynamic_health_rows_use_the_gpui_health_glyph() {
    assert_eq!(device_icon_path("battery:BAT0"), icon_path::HEALTH);
    assert_eq!(device_icon_path("fan:cpu_fan"), icon_path::HEALTH);
}

#[test]
fn unknown_sidebar_rows_keep_the_process_fallback() {
    assert_eq!(device_icon_path("other:unknown"), icon_path::PROCESS);
}
