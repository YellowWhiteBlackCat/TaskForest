//! One typed facet and bounded document for each display of Process Properties.

use taskforest_core::core::metrics::ListeningSocket;
use taskforest_core::core::process_telemetry::{
    MutexContentionProjection, SocketConnectionAuditHistory, VmaSnapshotState,
};
use taskforest_core::core::units::UnitPreferences;
use taskmanager_application::i18n::t;
use taskmanager_application::{
    ProcessInsightFacet, ProcessInsightFacetState, ProcessInsightUnavailable,
    ProjectedProcessInsights,
};
use taskmanager_shell::presentation::{missing_value, process_insight_facet_label};
use zhuge_ui_core::row_page::{RowPage, page_of};

use super::PropertiesAction;
use super::facets::{
    environment_facet_text, gpu_facet_text, is_healthy, isolation_facet_text,
    memory_maps_facet_text, network_facet_text, open_files_facet_text, resources_facet_text,
    threads_facet_text, unavailable_label,
};

/// Matches the original Properties cards' budget; this limits presentation,
/// never the number of entries collected by the owner.
const PAGE_ROWS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InsightDirection {
    Previous,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsightState {
    Pending,
    Current,
    Unavailable(ProcessInsightUnavailable),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InsightPage {
    pub rows: RowPage,
    pub total: usize,
}

impl InsightPage {
    fn new(total: usize, requested: usize) -> Self {
        Self {
            rows: RowPage::page(total, PAGE_ROWS, requested),
            total,
        }
    }

    #[must_use]
    pub const fn number(self) -> usize {
        page_of(self.rows.first(), PAGE_ROWS)
    }

    #[must_use]
    pub const fn paginated(self) -> bool {
        self.total > PAGE_ROWS
    }

    #[must_use]
    pub fn label(self) -> String {
        if self.rows.is_empty() {
            return "0 / 0".to_owned();
        }
        format!(
            "{}–{} / {}",
            self.rows.first() + 1,
            self.rows.last(),
            self.total
        )
    }

    pub(super) const fn neighbor(self, direction: InsightDirection) -> Option<usize> {
        match direction {
            InsightDirection::Previous if self.rows.first() > 0 => Some(self.number() - 1),
            InsightDirection::Next if self.rows.last() < self.total => Some(self.number() + 1),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessInsightView {
    pub facet: ProcessInsightFacet,
    pub state: InsightState,
    pub page: InsightPage,
    pub body: String,
}

impl ProcessInsightView {
    #[must_use]
    pub fn page_action(&self, direction: InsightDirection) -> Option<PropertiesAction> {
        self.page
            .neighbor(direction)
            .map(|_| PropertiesAction::Page {
                facet: self.facet,
                number: self.page.number(),
                direction,
            })
    }
}

pub(super) fn page(
    projection: &ProjectedProcessInsights,
    facet: ProcessInsightFacet,
    requested: usize,
) -> Option<InsightPage> {
    let total = match facet {
        ProcessInsightFacet::Network => current_count(&projection.network, |v| v.connections.len()),
        ProcessInsightFacet::Gpu => current_count(&projection.gpu, |_| 0),
        ProcessInsightFacet::Resources => current_count(&projection.resources, |_| 0),
        ProcessInsightFacet::Isolation => current_count(&projection.isolation, |_| 0),
        ProcessInsightFacet::Threads => current_count(&projection.threads, |v| {
            count_when(is_healthy(v.state.status), v.threads.len())
        }),
        ProcessInsightFacet::OpenFiles => current_count(&projection.open_files, |v| {
            count_when(is_healthy(v.state.status), v.entries.len())
        }),
        ProcessInsightFacet::Environment => current_count(&projection.environment, |v| {
            count_when(is_healthy(v.state.status), v.entries.len())
        }),
        ProcessInsightFacet::MemoryMaps => current_count(&projection.memory_maps, |v| {
            count_when(is_healthy(v.state.status), v.regions.len())
        }),
    };
    total.map(|total| InsightPage::new(total, requested))
}

fn count_when(condition: bool, count: usize) -> usize {
    if condition { count } else { 0 }
}

fn current_count<T>(
    state: &ProcessInsightFacetState<T>,
    count: impl FnOnce(&T) -> usize,
) -> Option<usize> {
    match state {
        ProcessInsightFacetState::Current(value) => Some(count(value)),
        ProcessInsightFacetState::Pending | ProcessInsightFacetState::Unavailable(_) => None,
    }
}

/// Read-only context every facet formatter spends: unit preferences, the
/// snapshot-owned socket/VMA/mutex/connection reads, and the local pid the
/// open-files facet compares against. Bundled so the projections take one
/// context instead of a parameter list that grows with every facet input.
#[derive(Clone, Copy)]
pub(super) struct InsightContext<'a> {
    pub(super) prefs: UnitPreferences,
    pub(super) listening: &'a [ListeningSocket],
    pub(super) vma_state: Option<&'a VmaSnapshotState>,
    pub(super) mutex_projection: Option<&'a MutexContentionProjection>,
    pub(super) connection_audit: Option<&'a SocketConnectionAuditHistory>,
    pub(super) local_pid: Option<u32>,
}

pub(super) fn project(
    projection: Option<&ProjectedProcessInsights>,
    facet: ProcessInsightFacet,
    requested: usize,
    context: InsightContext<'_>,
) -> ProcessInsightView {
    let InsightContext {
        prefs,
        listening,
        vma_state,
        mutex_projection,
        connection_audit,
        local_pid,
    } = context;
    let window = projection
        .and_then(|p| page(p, facet, requested))
        .unwrap_or_else(|| InsightPage::new(0, 0));
    let (state, body) = match projection {
        None => (InsightState::Pending, pending(facet)),
        Some(p) => match facet {
            ProcessInsightFacet::Network => render(facet, &p.network, |v| {
                network_facet_text(v, prefs, window.rows, listening, connection_audit)
            }),
            ProcessInsightFacet::Gpu => render(facet, &p.gpu, |v| gpu_facet_text(v, prefs)),
            ProcessInsightFacet::Resources => {
                render(facet, &p.resources, |v| resources_facet_text(v, prefs))
            }
            ProcessInsightFacet::Isolation => render(facet, &p.isolation, isolation_facet_text),
            ProcessInsightFacet::Threads => {
                let gpu = match &p.gpu {
                    ProcessInsightFacetState::Current(gpu) => Some(gpu),
                    ProcessInsightFacetState::Pending
                    | ProcessInsightFacetState::Unavailable(_) => None,
                };
                render(facet, &p.threads, |v| {
                    threads_facet_text(v, gpu, mutex_projection, window.rows)
                })
            }
            ProcessInsightFacet::OpenFiles => {
                let resources = match &p.resources {
                    ProcessInsightFacetState::Current(resources) => Some(resources),
                    ProcessInsightFacetState::Pending
                    | ProcessInsightFacetState::Unavailable(_) => None,
                };
                render(facet, &p.open_files, |v| {
                    open_files_facet_text(v, resources, local_pid, window.rows)
                })
            }
            ProcessInsightFacet::Environment => render(facet, &p.environment, |v| {
                environment_facet_text(v, window.rows)
            }),
            ProcessInsightFacet::MemoryMaps => render(facet, &p.memory_maps, |v| {
                memory_maps_facet_text(v, vma_state, window.rows)
            }),
        },
    };
    ProcessInsightView {
        facet,
        state,
        page: window,
        body,
    }
}

fn pending(facet: ProcessInsightFacet) -> String {
    format!(
        "{}: {}",
        process_insight_facet_label(facet),
        t("proc_insights.loading")
    )
}

/// The existing all-facets text snapshot remains useful outside the live
/// inspector. Reuse the same formatter and page cap, with the old compact
/// pending dash and honest ready count.
pub(super) fn summary(
    projection: Option<&ProjectedProcessInsights>,
    active: &ProcessInsightView,
    context: InsightContext<'_>,
) -> String {
    let Some(projection) = projection else {
        return missing_value();
    };
    let mut output = String::new();
    let mut ready = 0_usize;
    for facet in ProcessInsightFacet::ALL {
        let view;
        let current = if facet == active.facet {
            active
        } else {
            view = project(Some(projection), facet, 0, context);
            &view
        };
        if !output.is_empty() {
            output.push('\n');
        }
        if current.state == InsightState::Pending {
            output.push_str(process_insight_facet_label(facet));
            output.push_str(": ");
            output.push_str(&missing_value());
        } else {
            ready += usize::from(current.state == InsightState::Current);
            output.push_str(&current.body);
            if current.page.paginated() {
                output.push('\n');
                output.push_str(&current.page.label());
            }
        }
    }
    output.push_str(&format!(
        "\n{}: {ready}/{}",
        t("prop.insights"),
        ProcessInsightFacet::ALL.len()
    ));
    output
}

fn render<T>(
    facet: ProcessInsightFacet,
    state: &ProcessInsightFacetState<T>,
    body: impl FnOnce(&T) -> String,
) -> (InsightState, String) {
    match state {
        ProcessInsightFacetState::Current(value) => (InsightState::Current, body(value)),
        ProcessInsightFacetState::Pending => (InsightState::Pending, pending(facet)),
        ProcessInsightFacetState::Unavailable(reason) => (
            InsightState::Unavailable(*reason),
            format!(
                "{}: {}",
                process_insight_facet_label(facet),
                unavailable_label(reason)
            ),
        ),
    }
}
