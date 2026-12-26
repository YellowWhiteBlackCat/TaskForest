use taskmanager_application::i18n::t;

use super::Session;

#[test]
fn unavailable_capture_reports_the_owner_notice() {
    let mut session = Session::demo();
    assert!(!session.request_current_window_capture());
    assert_eq!(
        session.view_model().feedback_line,
        t("window_capture.unavailable")
    );
}

/// The floating toast is the OWNER's notice, not a local copy.
///
/// The demo session starts with the fixture's snapshot notice; a capture
/// request replaces it with the typed receipt, and dismissing the toast
/// goes through the shell so the notice's lifecycle stays the owner's.
#[test]
fn the_toast_reads_the_owners_notice_and_dismisses_through_it() {
    let mut session = Session::demo();
    assert_eq!(
        session
            .view_model()
            .feedback_toast
            .expect("the demo session starts with its snapshot notice")
            .text,
        t("status.demo_snapshot")
    );
    assert!(!session.request_current_window_capture());
    let receipt = session
        .view_model()
        .feedback_toast
        .clone()
        .expect("the capture receipt is a toast");
    assert_eq!(receipt.text, t("window_capture.unavailable"));
    // The toast and the status band carry the SAME copy.
    assert_eq!(receipt.text, session.view_model().feedback_line);
    session.clear_feedback_notice();
    assert!(
        session.view_model().feedback_toast.is_none(),
        "dismissing the toast dismisses the owner's notice"
    );
}
