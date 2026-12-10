use super::Session;
use taskforest_contract::RequestId;
use taskforest_core::core::process::ProcessAncestorNode;
use taskforest_core::core::process_telemetry::{
    LimitValue, ProcessResourceSnapshot, ProcessTelemetrySnapshot, ResourceLimit, ResourceLimitKind,
};
use taskforest_core::core::services::{
    ServiceDeps, ServiceRelationEdge, ServiceRelationGraph, ServiceRelationKind,
};
use taskforest_core::core::{DeviceState, ProcessResourceObservations, ResourceObservation};
use taskmanager_shell::fixture::process_insights::{
    process_insights_projection_from_snapshot, process_insights_snapshot,
};
use taskmanager_shell::fixture::{ProjectionSeedFact, edit_processes, seed_projection_fact};

/// Seed the shared fixture insights projection for the demo row's frozen
/// properties target, with one snapshot mutation applied first.
fn seed_demo_insights(session: &mut Session, mutate: impl FnOnce(&mut ProcessTelemetrySnapshot)) {
    session.select_row(0);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("demo row freezes a properties target");
    let mut snapshot = process_insights_snapshot();
    mutate(&mut snapshot);
    let projection = process_insights_projection_from_snapshot(target.clone(), snapshot)
        .expect("fixture snapshot projects for the frozen target");
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
}

fn demo_properties_text(session: &Session) -> String {
    session
        .view_model()
        .properties
        .expect("open properties surface projects text")
}

#[test]
fn open_files_facet_renders_entries_with_unreadable_marker() {
    let mut session = Session::demo();
    seed_demo_insights(&mut session, |_| {});
    let text = demo_properties_text(&session);
    assert!(
        text.contains("/var/log/telemetry.log"),
        "populated open-files entries render their targets:\n{text}"
    );
    assert!(
        text.contains("/dev/null") && text.contains("socket:[424242]"),
        "every populated entry renders:\n{text}"
    );
    assert!(
        text.contains("9 —"),
        "the unreadable descriptor renders with the honest dash:\n{text}"
    );
}

#[test]
fn open_files_facet_renders_fd_limit_saturation() {
    let mut session = Session::demo();
    seed_demo_insights(&mut session, |snapshot| {
        snapshot.resources = ProcessResourceSnapshot::from_observations(
            DeviceState::healthy(42_000),
            ProcessResourceObservations {
                limits: ResourceObservation::current(
                    vec![ResourceLimit {
                        kind: ResourceLimitKind::OpenFiles,
                        soft: LimitValue::Value(1024),
                        hard: LimitValue::Value(4096),
                        unit: None,
                    }],
                    42_000,
                ),
                ..ProcessResourceObservations::default()
            },
            Vec::new(),
        );
    });
    let text = demo_properties_text(&session);
    assert!(
        text.contains("4 / 1024"),
        "the fd count renders against the soft limit with its saturation:\n{text}"
    );
    assert!(
        text.contains("[max 4096]"),
        "the hard limit renders beside the soft saturation:\n{text}"
    );
}

#[test]
fn threads_facet_renders_rows_with_missing_cpu_dash() {
    let mut session = Session::demo();
    seed_demo_insights(&mut session, |snapshot| {
        if let Some(thread) = snapshot.threads.threads.get_mut(1) {
            thread.cpu_percent = None;
        }
    });
    let text = demo_properties_text(&session);
    assert!(
        text.contains("4242 18.5%"),
        "a populated thread row renders its observed cpu:\n{text}"
    );
    assert!(
        text.contains("4243 —"),
        "a thread without a cpu sample renders the honest dash:\n{text}"
    );
}

#[test]
fn properties_lineage_renders_the_ancestor_chain() {
    let mut session = Session::demo();
    session.select_row(0);
    edit_processes(&mut session.shell, |rows| {
        if let Some(first) = rows.as_mut().and_then(|rows| rows.first_mut()) {
            first.set_ancestor_lineage(vec![
                ProcessAncestorNode {
                    pid: 1,
                    name: "systemd".to_owned(),
                },
                ProcessAncestorNode {
                    pid: 4242,
                    name: "telemetry-worker".to_owned(),
                },
            ]);
        }
    });
    session.open_properties();
    let text = demo_properties_text(&session);
    assert!(
        text.contains("systemd") && text.contains("telemetry-worker"),
        "the ancestor lineage field renders the whole chain:\n{text}"
    );
}

#[test]
fn service_details_projects_dependency_facts() {
    let mut session = Session::demo();
    session.select_row(0);
    session.open_service_details();
    let service_id = session
        .shell
        .visible_service_at(0)
        .expect("demo fixture carries services")
        .id
        .clone();
    let deps = ServiceDeps::from_relations(ServiceRelationGraph::from_edges([
        ServiceRelationEdge::new(ServiceRelationKind::Requires, "network-online.target"),
        ServiceRelationEdge::new(ServiceRelationKind::After, "db.service"),
        ServiceRelationEdge::new(ServiceRelationKind::Wants, "logging.service"),
    ]));
    let request_id = RequestId::new(77).expect("nonzero request id");
    let attempt = session
        .shell
        .service_dependencies
        .begin_attempt(service_id.clone());
    assert!(
        session
            .shell
            .service_dependencies
            .accept_attempt(attempt, request_id)
    );
    assert!(
        session
            .shell
            .service_dependencies
            .resolve(request_id, service_id, deps)
    );
    let text = session
        .view_model()
        .service_details
        .expect("open service details projects text");
    for target in ["network-online.target", "db.service", "logging.service"] {
        assert!(
            text.contains(target),
            "dependency fact {target} renders in service details:\n{text}"
        );
    }
}

#[test]
fn gpu_series_projects_from_demo_timeline() {
    let model = Session::demo().view_model();
    assert!(
        !model.gpu_series.is_empty(),
        "the demo timeline feeds the gpu performance series"
    );
}
