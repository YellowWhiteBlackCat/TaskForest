use super::{AppPage, Desktop, page_descriptors, t};

fn start() -> Desktop {
    let mut app = Desktop::new(1440.0, 900.0);
    let route = page_descriptors()
        .into_iter()
        .find(|entry| entry.page == AppPage::System)
        .expect("System route")
        .command
        .label_key();
    app.click(route);
    app
}

#[test]
fn system_dashboard_clicks_route_window_page_and_selected_metric_once() {
    let mut app = start();
    assert!(app.selected("nsh-system-dashboard"));
    assert!(app.selected("nsh-system-history-15m"));
    app.visible("nsh-system-plot-cpu", 1440.0, 900.0);
    app.click("nsh-system-history-1m");
    assert!(app.selected("nsh-system-history-1m"));
    app.click("nsh-system-dashboard.next_metrics");
    assert!(!app.has("nsh-system-plot-cpu"));
    assert!(app.has("nsh-system-plot-disk"));
    assert!(app.has("nsh-system-plot-network"));
    app.click("nsh-system-network-dashboard.peak");
    assert!(app.selected("nsh-system-network-dashboard.peak"));
    assert!(app.mount.texts.values().any(|text| text.contains("MiB/s")));
    app.click("nsh-system-summary-cpu");
    assert!(app.has("nsh-chart-headline"));
    assert!(!app.has("nsh-system-report"));
}

#[test]
fn system_section_switches_the_mounted_document_and_retains_copy_export() {
    let mut app = start();
    app.click("nsh-system-hardware");
    assert!(app.selected("nsh-system-hardware"));
    assert!(!app.has("nsh-system-history-1m"));
    assert!(app.has("nsh-system-hardware-copy"));
    app.click("nsh-system-hardware-export");
    assert!(
        app.mount
            .texts
            .values()
            .any(|text| text == t("system.export_unavailable"))
    );
    app.click("nsh-system-health");
    assert!(app.selected("nsh-system-health"));
    assert!(!app.has("nsh-system-hardware-copy"));
    assert!(
        app.mount
            .texts
            .values()
            .any(|text| text == t("health.storage"))
    );
    assert!(
        app.mount
            .texts
            .values()
            .any(|text| text == t("health.sensors"))
    );
    app.visible("nsh-system-report", 1440.0, 900.0);
}
