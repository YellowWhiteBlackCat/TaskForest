//! The native NSH tree: switch device, change the graph, hover and
//! reattach the native window, not a second synthetic presentation.
use super::{AppPage, Desktop, EventKind, EventPayload, KeyEvent, page_descriptors, px, size, t};
use nsh_core::MouseEvent;
use taskmanager_nsh_surface::bridge::Session;
use taskmanager_shell::presentation::temperature_c;

fn enter_performance() -> Desktop {
    let mut app = Desktop::new(1480.0, 940.0);
    let route = page_descriptors()
        .iter()
        .find(|page| page.page == AppPage::Performance)
        .expect("Performance")
        .command
        .label_key();
    app.click(route);
    app
}

#[test]
fn gpu_choice_hover_and_detach_work_across_sidebar_and_strip() {
    let mut app = enter_performance();
    let gpu = Session::demo()
        .view_model()
        .sidebar_devices
        .into_iter()
        .find(|row| row.key.starts_with("gpu:"))
        .expect("demo adapter");
    let id = format!("nsh-device-{}", gpu.key);
    app.click(&id);
    assert!(app.selected(&id));
    assert!(app.selected("nsh-gpu-utilization"));
    assert!(
        app.has("nsh-gpu-power"),
        "unavailable choices are not hidden"
    );
    app.click("nsh-gpu-temperature");
    assert!(app.selected("nsh-gpu-temperature"));
    let mut hover = MouseEvent::default();
    hover.position.x = app.measure("nsh-chart-headline").frame.size.width;
    app.event(
        "nsh-chart-headline",
        EventKind::MouseMove,
        EventPayload::Mouse(hover),
    );
    let value = temperature_c(48.0);
    assert!(app.mount.texts.values().any(|line| line == &value));
    app.event(
        "nsh-chart-headline",
        EventKind::MouseLeave,
        EventPayload::Mouse(hover),
    );
    assert!(
        app.mount
            .texts
            .values()
            .any(|line| line.contains(&value) && line.contains('·'))
    );
    app.click("nsh-detach-chart");
    assert!(app.selected("nsh-detach-chart"));
    assert!(
        app.mount
            .texts
            .values()
            .any(|line| line == t("perf.chart.reattach"))
    );
    app.core.set_viewport(size(px(720.0), px(480.0)));
    app.flush();
    app.visible("nsh-device-strip", 720.0, 480.0);
    app.visible("nsh-chart-headline", 720.0, 480.0);
    assert!(app.selected("nsh-gpu-temperature"));
    let frame = app.measure("nsh-chart-headline").frame;
    hover.position.x = frame.size.width;
    hover.position.y = frame.size.height;
    app.event(
        "nsh-chart-headline",
        EventKind::MouseMove,
        EventPayload::Mouse(hover),
    );
    assert_eq!(app.measure("nsh-chart-headline").frame, frame);
    assert!(app.mount.texts.values().any(|line| line == &value));
    app.event(
        "nsh-chart-headline",
        EventKind::MouseLeave,
        EventPayload::Mouse(hover),
    );
    app.click("nsh-device-memory");
    assert!(app.selected("nsh-device-memory"));
    assert!(!app.has("nsh-gpu-metrics"));
    assert!(app.selected("nsh-detach-chart"));
    app.click("nsh-detach-chart");
    assert!(!app.selected("nsh-detach-chart"));
    app.click("nsh-performance-detail-toggle");
    assert!(!app.has("nsh-chart-headline"));
    app.click("nsh-performance-detail-toggle");
    app.visible("nsh-chart-headline", 720.0, 480.0);
}

#[test]
fn sidebar_resize_gutter_accepts_arrow_keys_and_updates_the_real_width() {
    let mut app = enter_performance();
    app.event("nsh-device-resize", EventKind::Focus, EventPayload::None);
    let initial = app.measure("nsh-device-sidebar").frame.size.width.0;

    let mut right = KeyEvent::default();
    right.key = "ArrowRight".into();
    app.event(
        "nsh-device-resize",
        EventKind::KeyDown,
        EventPayload::Key(right),
    );
    let wider = app.measure("nsh-device-sidebar").frame.size.width.0;
    assert_eq!(wider, initial + 10.0);

    let mut left = KeyEvent::default();
    left.key = "ArrowLeft".into();
    app.event(
        "nsh-device-resize",
        EventKind::KeyDown,
        EventPayload::Key(left),
    );
    assert_eq!(
        app.measure("nsh-device-sidebar").frame.size.width.0,
        initial
    );
}

#[test]
fn editing_visibility_updates_existing_device_rows_in_place() {
    let mut app = enter_performance();
    assert!(!app.has("nsh-visibility-memory"));
    app.click("nsh-sidebar-edit");
    assert!(app.has("nsh-visibility-memory"));
    app.click("nsh-visibility-memory");
    assert!(
        app.mount
            .texts
            .values()
            .any(|text| text == t("sidebar.show_device"))
    );
    assert!(app.selected("nsh-device-cpu"));
    app.click("nsh-sidebar-edit");
    assert!(!app.has("nsh-device-memory"));
    app.click("nsh-sidebar-edit");
    app.click("nsh-visibility-memory");
    app.click("nsh-sidebar-edit");
    assert!(app.has("nsh-device-memory"));
}
