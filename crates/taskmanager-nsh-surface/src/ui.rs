//! TaskForest NSH components and mount policy shared by all TaskForest NSH hosts.
//! A host owns platform units and transport; product selection, controls and
//! the owner palette are defined here rather than copied by each host.

pub mod affinity;
pub mod app_history;
pub mod columns;
pub mod events;
pub mod global;
pub mod inventory;
pub mod lifecycle;
pub mod navigation;
pub mod performance;
pub mod process_menu;
pub mod process_properties;
pub mod process_tree;
pub mod review;
pub mod saved_views;
pub mod scene;
pub mod search;
pub mod service_inspector;
pub mod sidebar_editor;
pub mod settings;
pub mod startup_boot;
pub mod status;
pub mod system;

/// Resolved points supplied by a desktop host's frame budget. The surface
/// never interprets window pixels as cells or decodes a theme preference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromeMetrics {
    pub control: nsh_core::Points,
    pub icon: nsh_core::Points,
    pub section_font: nsh_core::Points,
    pub status_font: nsh_core::Points,
    pub padding: nsh_core::Points,
    pub rail_width: nsh_core::Points,
    pub labeled: bool,
}
