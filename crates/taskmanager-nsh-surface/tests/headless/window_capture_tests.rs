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
