//! test-intent: behavior
//!
//! Table-anchored capture scenarios must require the dense process-rows root;
//! scenarios that do not anchor real table rows must not. This test body lives
//! under `tests/headless` per the workspace test-layout law.

use super::capture_requires_dense_process_rows;

#[test]
fn table_anchored_capture_scenarios_require_dense_rows() {
    for scenario in [
        "process-context-menu",
        "process-selection",
        "process-force-kill",
        "apps-zero-gray",
    ] {
        assert!(capture_requires_dense_process_rows(Some(scenario)));
    }
    assert!(!capture_requires_dense_process_rows(Some("applications")));
    assert!(!capture_requires_dense_process_rows(None));
}
