//! TaskForest NSH components and mount policy shared by all TaskForest NSH hosts.
//! A host owns platform units and transport; product selection, controls and
//! the owner palette are defined here rather than copied by each host.

pub mod affinity;
pub mod app_history;
pub mod columns;
pub mod events;
pub mod file_occupation;
pub mod global;
pub mod history_bookmarks;
pub mod inventory;
pub mod leaderboard;
pub mod lifecycle;
pub mod navigation;
pub mod performance;
pub mod port_browser;
pub mod primitives;
pub mod process_labels;
pub mod process_menu;
pub mod process_properties;
pub mod process_tree;
pub mod resource_limits;
pub mod review;
pub mod saved_views;
pub mod scene;
pub mod search;
pub mod service_inspector;
pub mod settings;
pub mod sidebar_editor;
pub mod snapshot_diff;
pub mod sparkline;
pub mod startup_boot;
pub mod status;
pub mod system;
pub mod toast;
pub mod workbench;

use nsh_core::Points;
use taskmanager_theme::tokens::{FONT_RATIO_MICRO, SPACE_12, UiSize};

#[cfg(test)]
#[path = "../tests/headless/ui_fact_density_tests.rs"]
mod fact_density_tests;

/// Resolved points supplied by a desktop host's frame budget. The surface
/// never interprets window pixels as cells or decodes a theme preference.
///
/// `nsh-core`'s `rems()` resolves against a compile-time constant
/// (`REM_SIZE = 16.0`), and calling `set_font_scale(UiSize::renderer_scale())`
/// on top of explicit point sizes would double-scale text. Instead, every
/// desktop typography rung and proportional extent derives directly from
/// [`UiSize`] here while leaving `set_font_scale` strictly to the OS or
/// embedding host for accessibility text zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromeMetrics {
    /// Ratio relative to the `UiSize::Small` baseline (`1.0 / 1.143 / 1.286`).
    pub scale: f32,
    pub control: Points,
    pub icon: Points,
    pub body_font: Points,
    pub header_font: Points,
    pub caption_font: Points,
    /// Dense process-table cell/body rung ([`UiSize::table_font_size`]).
    pub table_font: Points,
    /// Dense process-table header rung ([`UiSize::table_header_font_size`]).
    pub table_header_font: Points,
    /// `body_font * FONT_RATIO_MICRO` (`10.5 / 12.0 / 13.5`).
    pub micro_font: Points,
    pub section_font: Points,
    pub status_font: Points,
    pub page_title_font: Points,
    pub padding: Points,
    pub rail_width: Points,
    pub labeled: bool,
}

impl ChromeMetrics {
    /// Derive the full point ladder from the authoritative [`UiSize`] tokens
    /// and the host frame budget.
    #[must_use]
    pub const fn from_size(
        size: UiSize,
        control: Points,
        padding: Points,
        rail_width: Points,
        labeled: bool,
    ) -> Self {
        let body = size.body_font_size().0;
        let header = size.header_font_size().0;
        Self {
            scale: size.renderer_scale(),
            control,
            icon: Points(size.icon_size().0),
            body_font: Points(body),
            header_font: Points(header),
            caption_font: Points(size.caption_font_size().0),
            table_font: Points(size.table_font_size().0),
            table_header_font: Points(size.table_header_font_size().0),
            micro_font: Points(body * FONT_RATIO_MICRO.0),
            section_font: Points(size.section_title_font_size().0),
            status_font: Points(header),
            page_title_font: Points(size.page_title_font_size().0),
            padding,
            rail_width,
            labeled,
        }
    }

    /// Fallback `UiSize::Standard` metrics used only when a leaf component
    /// mounts standalone in tests without a shell root context.
    #[must_use]
    pub const fn standard() -> Self {
        let size = UiSize::Standard;
        Self::from_size(
            size,
            Points(size.control_height().0),
            Points(SPACE_12.0),
            Points(220.0),
            true,
        )
    }
}
