//! Environment facet projection and the generic facet-state formatter.

use super::*;

pub(crate) fn environment_facet_text(
    environment: &taskforest_core::core::process_telemetry::ProcessEnvironment,
) -> String {
    let title = t("prop.environment");
    if !is_healthy(environment.state.status) {
        return format!("{title}: {}", status_label(environment.state.status));
    }
    if environment.entries.is_empty() {
        return format!("{title}: {}", t("proc_insights.no_environment"));
    }
    let header = if environment.truncated_count > 0 {
        format!(
            "{title} · {} · +{}",
            environment.entries.len(),
            environment.truncated_count,
        )
    } else {
        format!("{title} · {}", environment.entries.len())
    };
    let mut out = header;
    for entry in environment.entries.iter().take(MAX_FACET_ROWS) {
        out.push_str(&format!(
            "\n{} {}",
            entry.key,
            render_environment_value(&entry.key, &entry.value),
        ));
    }
    out.push_str(&more_rows_suffix(
        environment.entries.len().saturating_sub(MAX_FACET_ROWS),
    ));
    out
}

/// One facet line: owner label plus its typed summary, honest absence
/// for pending, and the typed reason kind when unavailable.
pub(crate) fn facet_text<T>(
    facet: ProcessInsightFacet,
    state: &ProcessInsightFacetState<T>,
    summarize: impl Fn(&T) -> String,
) -> (String, bool) {
    let label = process_insight_facet_label(facet);
    match state {
        ProcessInsightFacetState::Current(snapshot) => (summarize(snapshot), true),
        ProcessInsightFacetState::Pending => (format!("{label}: —"), false),
        ProcessInsightFacetState::Unavailable(kind) => {
            (format!("{label}: {}", unavailable_label(kind)), false)
        }
    }
}
