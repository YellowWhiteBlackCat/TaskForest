//! test-intent: behavior
//! Drive actual NSH mounts, including a filtered provider row and
//! the shared explicit review rather than invoking shell methods alone.

use super::Desktop;
use taskmanager_application::i18n::t;

#[test]
fn services_table_and_explicit_review_stay_bound_to_the_filtered_service() {
    let mut app = Desktop::new(1020.0, 700.0);
    app.click("command.show_services.label");
    app.visible("nsh-services-header", 1020.0, 700.0);
    assert!(
        app.mount
            .texts
            .values()
            .any(|value| value == t("common.description"))
    );
    assert!(
        app.mount
            .texts
            .values()
            .any(|value| value == &format!("[{}] Network manager", t("svc.scope_system")))
    );
    app.click("nsh-service-sort-name");
    assert!(
        app.mount
            .texts
            .values()
            .any(|value| value == &format!("{} ↑", t("common.name")))
    );

    app.click("nsh-service-filter-failed");
    assert!(app.selected("nsh-service-filter-failed"));
    assert!(app.has("nsh-item-0"));
    assert!(!app.has("nsh-item-1"));
    assert!(
        app.mount
            .texts
            .values()
            .any(|value| value == &format!("[{}] Recovery required", t("svc.scope_user")))
    );
    app.click("svc.restart");
    app.visible("nsh-confirmation", 1020.0, 700.0);
    assert!(
        app.mount
            .texts
            .values()
            .any(|value| value.contains("demo-failed.service"))
    );
    app.raw_key("Enter");
    assert!(app.has("nsh-confirmation"), "Enter is not authorization");
    app.click("nsh-cancel");
    assert!(app.selected("nsh-item-0"));

    app.click("dialog.service_details");
    assert!(app.has("nsh-service-details"));
    assert!(
        app.mount
            .texts
            .values()
            .any(|value| value == t("svc.scope_user"))
    );
    assert!(
        app.mount
            .texts
            .values()
            .any(|value| value == t("svc.load_state"))
    );
    assert!(
        app.mount
            .texts
            .values()
            .any(|value| value == t("svc.dependencies"))
    );
    app.click("nsh-service-log-l");
    assert!(
        app.mount
            .texts
            .values()
            .any(|value| value == t("svc.logs_level_errors"))
    );
    app.click("nsh-panel-close");
    assert!(app.selected("nsh-item-0"));
}
