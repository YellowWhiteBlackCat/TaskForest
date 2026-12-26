// test-intent: behavior
//! Reuse application fixture facts and drive the same property commands as the hosts.

use super::*;
use taskforest_core::core::{FailureKind, device_state::DeviceState, metrics::ScalarObservation};
use taskmanager_application::{ProcessInsightFacetState, ProcessInsightUnavailable};
use taskmanager_shell::fixture::{ProjectionSeedFact, edit_processes, seed_projection_fact};

fn doc(session: &Session) -> Arc<ProcessProperties> {
    session
        .view_model()
        .properties
        .expect("open typed process properties")
}

fn open(session: &mut Session) -> PropertiesLease {
    session.focus_demo_leaf(4201);
    session.open_properties();
    let lease = doc(session).lease;
    assert!(session.apply_process_properties(
        lease,
        PropertiesAction::Section(ProcessDetailsSection::Insights)
    ));
    lease
}

#[test]
fn all_facets_and_rows_after_the_reference_budget_are_reachable() {
    let mut session = Session::demo();
    let lease = open(&mut session);
    for facet in ProcessInsightFacet::ALL {
        assert!(session.apply_process_properties(lease, PropertiesAction::Facet(facet)));
        let current = doc(&session);
        assert_eq!(current.insight.facet, facet);
        assert_eq!(current.insight.state, InsightState::Current);
        assert_eq!(current.insight.page.rows.first(), 0);
        assert!(!current.insight.body.is_empty());
    }
    assert!(session.apply_process_properties(
        lease,
        PropertiesAction::Facet(ProcessInsightFacet::OpenFiles)
    ));
    let first = doc(&session);
    assert_eq!(first.insight.page.rows.range(), 0..200);
    assert_eq!(first.insight.page.total, 205);
    assert!(first.insight.body.contains("file-0200.log"));
    assert!(!first.insight.body.contains("file-0201.log"));
    let next = first
        .insight
        .page_action(InsightDirection::Next)
        .expect("next page");
    assert!(session.apply_process_properties(lease, next));
    assert!(
        !session.apply_process_properties(lease, next),
        "action came from the first page"
    );
    let last = doc(&session);
    assert_eq!(last.insight.page.rows.range(), 200..205);
    assert!(last.insight.body.contains("file-0201.log"));
    assert!(last.insight.body.contains("file-0205.log"));
    assert!(!last.insight.body.contains("file-0200.log"));
    assert!(last.insight.page_action(InsightDirection::Next).is_none());
    let previous = last
        .insight
        .page_action(InsightDirection::Previous)
        .expect("previous page");
    assert!(session.apply_process_properties(lease, previous));
    assert_eq!(doc(&session).insight.page.rows.range(), 0..200);
}

#[test]
fn shrinking_data_and_typed_unavailability_never_show_old_facet_rows() {
    let mut session = Session::demo();
    let lease = open(&mut session);
    assert!(session.apply_process_properties(
        lease,
        PropertiesAction::Facet(ProcessInsightFacet::OpenFiles)
    ));
    let next = doc(&session)
        .insight
        .page_action(InsightDirection::Next)
        .expect("next page");
    assert!(session.apply_process_properties(lease, next));
    let mut projection = session
        .shell
        .projection()
        .process_insights
        .clone()
        .expect("demo sample");
    let ProcessInsightFacetState::Current(files) = &mut projection.open_files else {
        panic!("demo open-files fixture is not current");
    };
    let tail = files.entries.split_off(30);
    projection.network = ProcessInsightFacetState::Unavailable(
        ProcessInsightUnavailable::Provider(FailureKind::RequiresEscalation),
    );
    projection.gpu = ProcessInsightFacetState::Pending;
    if let ProcessInsightFacetState::Current(threads) = &mut projection.threads {
        threads.state = DeviceState::default();
    }
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(projection))),
    );
    let clamped = doc(&session);
    assert_eq!(clamped.insight.page.rows.range(), 0..30);
    assert!(!clamped.insight.body.contains("file-0201.log"));
    session.drain();
    let mut refreshed = session
        .shell
        .projection()
        .process_insights
        .clone()
        .expect("sample");
    let ProcessInsightFacetState::Current(files) = &mut refreshed.open_files else {
        panic!("demo open-files fixture is not current");
    };
    files.entries.extend(tail);
    seed_projection_fact(
        &mut session.shell,
        ProjectionSeedFact::ProcessInsights(Box::new(Some(refreshed))),
    );
    assert_eq!(doc(&session).insight.page.rows.range(), 0..200);
    assert!(
        session
            .apply_process_properties(lease, PropertiesAction::Facet(ProcessInsightFacet::Network))
    );
    let denied = doc(&session);
    assert_eq!(
        denied.insight.state,
        InsightState::Unavailable(ProcessInsightUnavailable::Provider(
            FailureKind::RequiresEscalation
        ),)
    );
    assert!(
        denied
            .insight
            .body
            .contains(t("proc_insights.permission_denied"))
    );
    assert!(
        session.apply_process_properties(lease, PropertiesAction::Facet(ProcessInsightFacet::Gpu))
    );
    let pending = doc(&session);
    assert_eq!(pending.insight.state, InsightState::Pending);
    assert!(pending.insight.body.contains(t("proc_insights.loading")));
    assert!(
        session
            .apply_process_properties(lease, PropertiesAction::Facet(ProcessInsightFacet::Threads))
    );
    let unsupported = doc(&session);
    assert!(
        unsupported
            .insight
            .body
            .contains(t("proc_insights.unsupported"))
    );
    assert!(unsupported.insight.page.rows.is_empty());
    assert!(session.apply_process_properties(
        lease,
        PropertiesAction::Facet(ProcessInsightFacet::OpenFiles)
    ));
    assert_eq!(doc(&session).insight.page.rows.range(), 0..200);
}

#[test]
fn old_property_widgets_never_cross_openings_or_a_reused_pid() {
    let mut session = Session::demo();
    let old = open(&mut session);
    let pid = old.target.pid();
    assert!(session.apply_process_properties(old, PropertiesAction::Close));
    let current = open(&mut session);
    assert_eq!(current.target, old.target);
    assert_ne!(current, old);
    for action in [
        PropertiesAction::Facet(ProcessInsightFacet::OpenFiles),
        PropertiesAction::Refresh,
        PropertiesAction::Close,
    ] {
        assert!(!session.apply_process_properties(old, action));
    }
    assert_eq!(doc(&session).insight.facet, ProcessInsightFacet::Network);
    edit_processes(&mut session.shell, |rows| {
        let item = rows
            .as_mut()
            .unwrap()
            .iter_mut()
            .find(|item| item.pid == pid)
            .unwrap();
        let mut observed = *item.scalar_observations();
        observed.start_token = ScalarObservation::available(current.target.start_token() + 1, 100);
        item.apply_scalar_observations(observed);
    });
    assert!(session.view_model().properties.is_none());
    assert!(!session.apply_process_properties(current, PropertiesAction::Refresh));
    session.drain();
    assert!(!session.view_model().has_panel());
}
