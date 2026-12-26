// test-intent: behavior
//! Memory composition keeps the owner segment fallback, swap annotation, and
//! shared terminal rows on the selected Memory Performance page.

use taskmanager_application::{AppAction, AppPage};

use super::memory_composition;
use crate::bridge::Session;

#[test]
fn selected_memory_projects_segments_and_swap_from_typed_facts() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    session.select_device("memory");
    let view = session.view_model();
    let detail = view.perf_detail.as_ref().expect("memory detail");
    let composition = detail
        .memory_composition
        .as_ref()
        .expect("typed memory composition");
    assert!(composition.total_bytes > 0);
    assert!(composition.segments.len() >= 2);
    assert!(composition.swap.is_some(), "demo has configured swap");
    let raw = session
        .shell
        .projection()
        .snapshot
        .as_ref()
        .expect("demo snapshot")
        .memory
        .clone();
    assert!(memory_composition(&raw).is_some());
}
