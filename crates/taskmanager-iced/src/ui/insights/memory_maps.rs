//! Memory-maps facet section for the process-insights block: bounded
//! VMA inventory rows over the shared process-insights projection.

use iced::Element;
use taskmanager_application::{ProcessInsightFacetState, ProjectedProcessInsights, i18n::t};
use taskmanager_shell::presentation::missing_value;
use taskmanager_theme::Theme;

use super::helpers::{facet_unavailable_text, kv_row, muted_text, section_column};
use crate::app::Message;

/// The memory-maps facet: bounded VMA inventory rows (pathname +
/// permission/size value). A truncated provider inventory keeps its
/// true total in the heading; anonymous regions render the shared
/// dash instead of a fabricated path.
pub(super) fn memory_maps_section<'a>(
    theme_snapshot: &'a Theme,
    projection: Option<&ProjectedProcessInsights>,
) -> Element<'a, Message, iced::Theme, iced::Renderer> {
    let state = projection.map(|projection| &projection.memory_maps);
    let (heading, body) = match state {
        None | Some(ProcessInsightFacetState::Pending) => (
            t("proc_insights.memory_maps").to_string(),
            vec![muted_text(theme_snapshot, t("proc_insights.collecting"))],
        ),
        Some(ProcessInsightFacetState::Unavailable(reason)) => (
            t("proc_insights.memory_maps").to_string(),
            vec![muted_text(theme_snapshot, facet_unavailable_text(reason))],
        ),
        Some(ProcessInsightFacetState::Current(maps)) => {
            let heading = if maps.truncated_count > 0 {
                format!(
                    "{} · {} · +{}",
                    t("proc_insights.memory_maps"),
                    maps.regions.len(),
                    maps.truncated_count,
                )
            } else if maps.regions.is_empty() {
                t("proc_insights.memory_maps").to_string()
            } else {
                format!(
                    "{} · {}",
                    t("proc_insights.memory_maps"),
                    maps.regions.len()
                )
            };
            if maps.regions.is_empty() {
                (
                    heading,
                    vec![muted_text(
                        theme_snapshot,
                        t("proc_insights.no_memory_regions"),
                    )],
                )
            } else {
                let mut rows = Vec::new();
                for region in &maps.regions {
                    let perms = format!(
                        "{}{}{}{} {}",
                        if region.readable { "r" } else { "-" },
                        if region.writable { "w" } else { "-" },
                        if region.executable { "x" } else { "-" },
                        if region.shared { "s" } else { "p" },
                        region.size_bytes()
                    );
                    rows.push(kv_row(
                        theme_snapshot,
                        region
                            .pathname
                            .clone()
                            .unwrap_or_else(|| missing_value().to_string()),
                        perms,
                    ));
                }
                (heading, rows)
            }
        }
    };
    section_column(theme_snapshot, &heading, body)
}
