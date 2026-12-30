//! The single diagnostic-workbench projection vocabulary (UIFRAME-157).
//!
//! Every 0.8.0 diagnostic capability shares this projection instead of
//! growing a frontend-local model: an ordered capability token, the four
//! unavailable states owned by `taskforest-core`, a schema descriptor that
//! matches its exporter, and optional timeline/graph payloads. Unavailable
//! projections never invent an empty timeline or graph; an empty collection
//! is only valid when the evidence was actually observed.
//!
//! `taskmanager-ui-contract` binds each [`DiagnosticCapability`] to its
//! `FeatureId`, scene token, severity and evidence type; localized labels live
//! in [`crate::i18n`] so NSH and TUI resolve the same wording.

use serde::Serialize;
use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::core::diagnostic_workbench::{
    DiagnosticEvidenceState, DiagnosticSchema, PROCESS_LINEAGE_SCHEMA, REDACTION_MANIFEST_SCHEMA,
    SERVICE_GRAPH_SCHEMA, SMART_TREND_SCHEMA, SNAPSHOT_DIFF_SCHEMA, STARTUP_CHAIN_SCHEMA,
    THERMAL_CORRELATION_SCHEMA, TRACE_SCHEMA,
};

/// One diagnostic capability delivered by the 0.8.0 diagnostic workbench.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCapability {
    SnapshotDiff,
    TraceExport,
    ProcessAncestorLineage,
    ServiceDependencyGraph,
    StartupCriticalChain,
    SmartHealthTrend,
    ThermalCorrelation,
    RedactionExport,
}

impl DiagnosticCapability {
    /// Every diagnostic capability, in canonical order.
    pub const ALL: [Self; 8] = [
        Self::SnapshotDiff,
        Self::TraceExport,
        Self::ProcessAncestorLineage,
        Self::ServiceDependencyGraph,
        Self::StartupCriticalChain,
        Self::SmartHealthTrend,
        Self::ThermalCorrelation,
        Self::RedactionExport,
    ];

    /// Stable machine-readable token used by exports and parity gates.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::SnapshotDiff => "snapshot_diff",
            Self::TraceExport => "trace_export",
            Self::ProcessAncestorLineage => "process_ancestor_lineage",
            Self::ServiceDependencyGraph => "service_dependency_graph",
            Self::StartupCriticalChain => "startup_critical_chain",
            Self::SmartHealthTrend => "smart_health_trend",
            Self::ThermalCorrelation => "thermal_correlation",
            Self::RedactionExport => "redaction_export",
        }
    }

    /// Locale-catalog key owned by this vocabulary.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::SnapshotDiff => "diagnostic.capability.snapshot_diff",
            Self::TraceExport => "diagnostic.capability.trace_export",
            Self::ProcessAncestorLineage => "diagnostic.capability.process_ancestor_lineage",
            Self::ServiceDependencyGraph => "diagnostic.capability.service_dependency_graph",
            Self::StartupCriticalChain => "diagnostic.capability.startup_critical_chain",
            Self::SmartHealthTrend => "diagnostic.capability.smart_health_trend",
            Self::ThermalCorrelation => "diagnostic.capability.thermal_correlation",
            Self::RedactionExport => "diagnostic.capability.redaction_export",
        }
    }

    /// Export-schema descriptor owned by this capability. It shares identity
    /// with the concrete exporter so exports and projections cannot drift.
    #[must_use]
    pub const fn schema(self) -> DiagnosticSchema {
        match self {
            Self::SnapshotDiff => SNAPSHOT_DIFF_SCHEMA,
            Self::TraceExport => TRACE_SCHEMA,
            Self::ProcessAncestorLineage => PROCESS_LINEAGE_SCHEMA,
            Self::ServiceDependencyGraph => SERVICE_GRAPH_SCHEMA,
            Self::StartupCriticalChain => STARTUP_CHAIN_SCHEMA,
            Self::SmartHealthTrend => SMART_TREND_SCHEMA,
            Self::ThermalCorrelation => THERMAL_CORRELATION_SCHEMA,
            Self::RedactionExport => REDACTION_MANIFEST_SCHEMA,
        }
    }
}

/// The kind of evidence a diagnostic capability presents. The registry in
/// `taskmanager-ui-contract` registers this per capability beside its
/// `FeatureId`, scene token and severity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticEvidenceKind {
    SnapshotDelta,
    StandardTrace,
    AncestorTimeline,
    DependencyGraph,
    StartupChain,
    SmartTrend,
    ThermalCorrelation,
    RedactionManifest,
}

impl DiagnosticEvidenceKind {
    /// Every evidence kind, in canonical order.
    pub const ALL: [Self; 8] = [
        Self::SnapshotDelta,
        Self::StandardTrace,
        Self::AncestorTimeline,
        Self::DependencyGraph,
        Self::StartupChain,
        Self::SmartTrend,
        Self::ThermalCorrelation,
        Self::RedactionManifest,
    ];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::SnapshotDelta => "snapshot_delta",
            Self::StandardTrace => "standard_trace",
            Self::AncestorTimeline => "ancestor_timeline",
            Self::DependencyGraph => "dependency_graph",
            Self::StartupChain => "startup_chain",
            Self::SmartTrend => "smart_trend",
            Self::ThermalCorrelation => "thermal_correlation",
            Self::RedactionManifest => "redaction_manifest",
        }
    }

    /// Locale-catalog key owned by this vocabulary.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::SnapshotDelta => "diagnostic.evidence.snapshot_delta",
            Self::StandardTrace => "diagnostic.evidence.standard_trace",
            Self::AncestorTimeline => "diagnostic.evidence.ancestor_timeline",
            Self::DependencyGraph => "diagnostic.evidence.dependency_graph",
            Self::StartupChain => "diagnostic.evidence.startup_chain",
            Self::SmartTrend => "diagnostic.evidence.smart_trend",
            Self::ThermalCorrelation => "diagnostic.evidence.thermal_correlation",
            Self::RedactionManifest => "diagnostic.evidence.redaction_manifest",
        }
    }
}

/// Severity shared by the diagnostic-workbench registry and presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Info,
    Warning,
    Critical,
}

impl DiagnosticSeverity {
    /// Every severity, from least to most urgent.
    pub const ALL: [Self; 3] = [Self::Info, Self::Warning, Self::Critical];

    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }

    /// Locale-catalog key owned by this vocabulary.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Info => "diagnostic.severity.info",
            Self::Warning => "diagnostic.severity.warning",
            Self::Critical => "diagnostic.severity.critical",
        }
    }
}

/// One point on a diagnostic timeline. The state is carried per point so a
/// gap stays visible instead of disappearing into an empty series.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticTimelinePoint {
    pub timestamp_ms: u64,
    pub label: String,
    pub state: DiagnosticEvidenceState,
}

/// Bounded timeline projection shared by lineage, startup chains and trends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticTimeline {
    pub entries: Vec<DiagnosticTimelinePoint>,
    pub truncated: bool,
}

impl DiagnosticTimeline {
    #[must_use]
    pub fn new(entries: Vec<DiagnosticTimelinePoint>, truncated: bool) -> Self {
        Self { entries, truncated }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// One relation edge in a diagnostic graph (for example a service
/// dependency). The relation token stays renderer-neutral.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticGraphRelation {
    Requires,
    Wants,
    After,
    Before,
    Other,
}

impl DiagnosticGraphRelation {
    /// Stable machine-readable token.
    #[must_use]
    pub const fn stable_code(self) -> &'static str {
        match self {
            Self::Requires => "requires",
            Self::Wants => "wants",
            Self::After => "after",
            Self::Before => "before",
            Self::Other => "other",
        }
    }

    /// Locale-catalog key owned by this vocabulary.
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Requires => "diagnostic.relation.requires",
            Self::Wants => "diagnostic.relation.wants",
            Self::After => "diagnostic.relation.after",
            Self::Before => "diagnostic.relation.before",
            Self::Other => "diagnostic.relation.other",
        }
    }
}

/// One node of a diagnostic graph. A node-level state records missing or
/// blocked observations without deleting the node from the topology.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticGraphNode {
    pub id: String,
    pub label: String,
    pub state: DiagnosticEvidenceState,
}

impl DiagnosticGraphNode {
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            state: DiagnosticEvidenceState::Observed,
        }
    }

    #[must_use]
    pub fn with_state(
        id: impl Into<String>,
        label: impl Into<String>,
        state: DiagnosticEvidenceState,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            state,
        }
    }
}

/// One directed relation edge in a diagnostic graph.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticGraphEdge {
    pub from: String,
    pub to: String,
    pub relation: DiagnosticGraphRelation,
    pub state: DiagnosticEvidenceState,
}

impl DiagnosticGraphEdge {
    #[must_use]
    pub fn new(
        from: impl Into<String>,
        to: impl Into<String>,
        relation: DiagnosticGraphRelation,
    ) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            relation,
            state: DiagnosticEvidenceState::Observed,
        }
    }
}

/// Bounded diagnostic graph projection shared by service dependencies and
/// future relation views. Edges whose endpoint node is absent stay in the
/// graph and are reported by [`Self::missing_edge_targets`] instead of being
/// silently dropped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticGraph {
    pub nodes: Vec<DiagnosticGraphNode>,
    pub edges: Vec<DiagnosticGraphEdge>,
    pub truncated: bool,
}

impl DiagnosticGraph {
    #[must_use]
    pub fn new(
        nodes: Vec<DiagnosticGraphNode>,
        edges: Vec<DiagnosticGraphEdge>,
        truncated: bool,
    ) -> Self {
        Self {
            nodes,
            edges,
            truncated,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.edges.is_empty()
    }

    /// Edges that reference a node id absent from [`Self::nodes`].
    #[must_use]
    pub fn missing_edge_targets(&self) -> Vec<&DiagnosticGraphEdge> {
        let known: std::collections::BTreeSet<&str> =
            self.nodes.iter().map(|node| node.id.as_str()).collect();
        self.edges
            .iter()
            .filter(|edge| !known.contains(edge.from.as_str()) || !known.contains(edge.to.as_str()))
            .collect()
    }

    /// Whether the directed graph contains a cycle among its known nodes.
    /// Kahn's algorithm is used so the result is deterministic and bounded.
    #[must_use]
    pub fn has_cycle(&self) -> bool {
        let known: std::collections::BTreeSet<&str> =
            self.nodes.iter().map(|node| node.id.as_str()).collect();
        let mut indegree = std::collections::BTreeMap::<&str, usize>::new();
        let mut outgoing = std::collections::BTreeMap::<&str, Vec<&str>>::new();
        for node in &self.nodes {
            indegree.entry(node.id.as_str()).or_insert(0);
        }
        for edge in &self.edges {
            if known.contains(edge.from.as_str()) && known.contains(edge.to.as_str()) {
                outgoing
                    .entry(edge.from.as_str())
                    .or_default()
                    .push(edge.to.as_str());
                *indegree.entry(edge.to.as_str()).or_insert(0) += 1;
            }
        }
        let mut ready: Vec<&str> = indegree
            .iter()
            .filter_map(|(node, degree)| (*degree == 0).then_some(*node))
            .collect();
        let mut visited = 0usize;
        while let Some(node) = ready.pop() {
            visited += 1;
            if let Some(targets) = outgoing.get(node) {
                for target in targets {
                    if let Some(degree) = indegree.get_mut(target) {
                        *degree -= 1;
                        if *degree == 0 {
                            ready.push(target);
                        }
                    }
                }
            }
        }
        visited != indegree.len()
    }
}

/// The one renderer-neutral projection consumed by every diagnostic surface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticProjection {
    pub capability: DiagnosticCapability,
    pub state: DiagnosticEvidenceState,
    pub schema: DiagnosticSchema,
    pub source: Option<DiagnosticSourceIdentity>,
    pub timeline: Option<DiagnosticTimeline>,
    pub graph: Option<DiagnosticGraph>,
    pub detail: Option<String>,
}

impl DiagnosticProjection {
    /// An observed projection. Timeline and graph start absent until evidence
    /// is attached; an empty payload is never synthesized on its behalf.
    #[must_use]
    pub fn observed(
        capability: DiagnosticCapability,
        source: Option<DiagnosticSourceIdentity>,
    ) -> Self {
        Self {
            capability,
            state: DiagnosticEvidenceState::Observed,
            schema: capability.schema(),
            source,
            timeline: None,
            graph: None,
            detail: None,
        }
    }

    /// An honest unavailable projection. The four unavailable states remain
    /// typed and never get an empty graph or timeline attached.
    #[must_use]
    pub fn unavailable(capability: DiagnosticCapability, reason: DiagnosticEvidenceState) -> Self {
        debug_assert!(!reason.is_observed());
        Self {
            capability,
            state: reason,
            schema: capability.schema(),
            source: None,
            timeline: None,
            graph: None,
            detail: None,
        }
    }

    /// Attach a timeline only to an observed projection.
    #[must_use]
    pub fn with_timeline(mut self, timeline: DiagnosticTimeline) -> Self {
        if self.state.is_observed() {
            self.timeline = Some(timeline);
        }
        self
    }

    /// Attach a graph only to an observed projection.
    #[must_use]
    pub fn with_graph(mut self, graph: DiagnosticGraph) -> Self {
        if self.state.is_observed() {
            self.graph = Some(graph);
        }
        self
    }

    /// Attach a bounded detail text only to an observed projection.
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        if self.state.is_observed() {
            self.detail = Some(detail.into());
        }
        self
    }
}

#[cfg(test)]
#[path = "../tests/headless/application_diagnostic_workbench_tests.rs"]
mod tests;
