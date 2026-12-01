use super::apply_capture_target;
use crate::app::{IcedApp, LocalSurfaceKind, Message};
use iced::advanced::layout::{Layout, Limits};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{Element, Point, Rectangle, Size, Vector};
use std::time::Instant;
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::metrics::ScalarAvailability;
use taskmanager_application::AppPage;
use taskmanager_assets::embedded_fonts;
use taskmanager_shell::ProcessRowId;

fn software_renderer() -> iced::Renderer {
    {
        let mut fonts = iced::advanced::graphics::text::font_system()
            .write()
            .expect("font system");
        for font in embedded_fonts() {
            fonts.load_font(font);
        }
    }
    iced::futures::executor::block_on(iced::Renderer::new(
        crate::theme_binding::BUNDLED_UI_FONT,
        iced::Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer")
}

#[test]
fn startup_failure_scene_requires_failed_units_and_their_boot_chain() {
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    let mut app = IcedApp::demo();
    apply_capture_target(&mut app, "startup-failure-evidence");
    assert_eq!(app.shell.page(), AppPage::Startup);
    let evidence = app
        .shell
        .projection()
        .startup_boot_evidence
        .as_ref()
        .expect("boot evidence");
    assert_eq!(evidence.failed_units.len(), 3);
    assert_eq!(evidence.critical_chain.len(), 2);
    assert!(
        evidence
            .failed_units
            .iter()
            .all(|unit| unit.active_state == "failed")
    );
    seed_projection_fact(
        &mut app.shell,
        ProjectionSeedFact::StartupBootEvidence(None),
    );
    for _ in 0..3 {
        let _ = app.update(Message::Frame(Instant::now()));
    }
    assert!(
        !app.capture.emitted,
        "an empty boot panel cannot certify failure evidence"
    );
}

#[test]
fn alert_scenes_open_the_normal_rule_page_and_require_their_actual_content() {
    let mut app = IcedApp::demo();
    apply_capture_target(&mut app, "active-alert");
    assert!(app.alerts_page_open());
    assert!(app.local_surface_kind().is_none());
    let lines = crate::app::alerts::active_alert_lines(&app);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].text.contains("94.0%"));

    app.shell.reset_alert_center();
    for _ in 0..3 {
        let _ = app.update(Message::Frame(Instant::now()));
    }
    assert!(
        !app.capture.emitted,
        "an empty alert page cannot certify an active alert"
    );

    apply_capture_target(&mut app, "active-alert");
    let _ = app.update(Message::Frame(Instant::now()));
    assert!(!app.capture.emitted);
    let _ = app.update(Message::Frame(Instant::now()));
    assert!(app.capture.emitted);

    let mut rules = IcedApp::demo();
    apply_capture_target(&mut rules, "alert-rules-manager");
    assert!(rules.alerts_page_open());
    assert_eq!(crate::app::alerts::rule_rows(&rules).len(), 5);
}

#[test]
fn battery_scenes_ingest_both_real_chart_windows_before_the_presented_marker() {
    for scenario in ["battery-fan-performance", "battery-live-performance"] {
        let mut app = IcedApp::demo();
        apply_capture_target(&mut app, scenario);
        let power = app
            .shell
            .projection()
            .power_supplies
            .as_ref()
            .expect("power facts");
        let battery = power.batteries.first().expect("battery");
        let charge = app.cached_battery_series(&battery.id);
        let watts = app.cached_battery_power_series(&battery.id);
        assert_eq!(charge.len(), 8);
        assert_eq!(charge.first().copied(), Some(85.0));
        assert_eq!(charge.last().copied(), Some(78.0));
        assert_eq!(watts.len(), 8);
        assert_eq!(watts.first().copied(), Some(12.0));
        assert!((watts.last().copied().expect("latest power") - 14.8).abs() < 0.01);
        let _ = app.update(Message::Frame(Instant::now()));
        assert!(!app.capture.emitted);
        let _ = app.update(Message::Frame(Instant::now()));
        assert!(app.capture.emitted);
    }
}

#[test]
fn smart_failure_scenes_open_the_normal_detail_and_do_not_accept_another_status() {
    use taskforest_core::core::device_state::DeviceStatus;
    use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};
    use taskmanager_shell::presentation::effective_smart_status;

    for (scenario, status) in [
        ("smart-missing-tool", DeviceStatus::MissingTool),
        ("smart-permission", DeviceStatus::PermissionDenied),
    ] {
        let mut app = IcedApp::demo();
        apply_capture_target(&mut app, scenario);
        assert_eq!(app.local_surface_kind(), Some(LocalSurfaceKind::DiskSmart));
        let disk = app
            .shell
            .projection()
            .snapshot
            .as_ref()
            .expect("snapshot")
            .disks
            .first()
            .expect("disk");
        assert_eq!(effective_smart_status(disk), status);
        seed_projection_fact(
            &mut app.shell,
            ProjectionSeedFact::Snapshot(Box::new(
                IcedApp::demo().shell.projection().snapshot.clone(),
            )),
        );
        for _ in 0..3 {
            let _ = app.update(Message::Frame(Instant::now()));
        }
        assert!(
            !app.capture.emitted,
            "another SMART state cannot certify {scenario}"
        );
    }
}

#[test]
fn performance_capture_waits_for_received_viewport_and_records_its_budget() {
    let directory = crate::test_support::temp_dir("capture-performance-viewport");
    let marker = directory.join("markers.log");
    let mut app = IcedApp::demo_for_capture_with(Some("en".to_owned()), None);
    app.capture.marker = Some(marker.clone());
    apply_capture_target(&mut app, "cpu");
    assert_eq!(app.shell.page(), AppPage::Performance);

    let _ = app.update(Message::Frame(Instant::now()));
    let _ = app.update(Message::Frame(Instant::now()));
    assert!(
        !app.capture.emitted && !marker.exists(),
        "the configured startup size is not capture evidence until a client resize reaches the app"
    );

    let _ = app.update(Message::WindowResized(Size::new(1180.0, 780.0)));
    let _ = app.update(Message::Frame(Instant::now()));
    assert!(app.capture.emitted);
    let markers = std::fs::read_to_string(&marker).expect("capture markers are written");
    // The line ends with the appended shared resolution record, so the
    // stable prefix is asserted instead of the whole line.
    assert!(markers.contains(
        "ICED_CAPTURE_MARKER event=viewport_ready mode=demo page=performance device=cpu \
         width=1180.00 height=780.00 page_width=1180.00 page_height=780.00 rung=Charts inventory=Full "
    ));
    assert!(markers.contains("ICED_CAPTURE_MARKER event=frame_ready mode=demo page=performance\n"));
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn tooltip_overlay_capture_mounts_the_real_partial_cpu_aggregate_surface() {
    let directory = crate::test_support::temp_dir("capture-tooltip-overlay");
    let marker = directory.join("markers.log");
    let mut app = IcedApp::demo_for_capture_with(Some("en".to_owned()), None);
    app.capture.marker = Some(marker.clone());
    apply_capture_target(&mut app, "tooltip-overlay");

    assert_eq!(app.shell.page(), AppPage::Applications);
    assert!(app.projected_rows().rows().iter().any(|row| {
        matches!(
            row,
            crate::ui::process_projection::ProjectedRow::GroupHeader {
                row_key: Some(ProcessRowId::Application(_)),
                metrics,
                ..
            } if matches!(
                metrics.cpu().availability(),
                ScalarAvailability::Partial(FailureKind::PermissionDenied)
            ) && metrics.cpu().current_member_count() + 1 == metrics.cpu().member_count()
        )
    }));

    let _ = app.update(Message::Frame(Instant::now()));
    assert!(!app.capture.emitted);
    let _ = app.update(Message::Frame(Instant::now()));
    assert!(app.capture.emitted);

    let renderer = software_renderer();
    let viewport = Rectangle::new(Point::ORIGIN, Size::new(1180.0, 780.0));
    let mut view: Element<'_, Message, iced::Theme, iced::Renderer> = crate::ui::view(&app);
    let mut tree = Tree::new(&view);
    let node = view.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &Limits::new(Size::ZERO, viewport.size()),
    );
    for _ in 0..2 {
        let overlay = view.as_widget_mut().overlay(
            &mut tree,
            Layout::new(&node),
            &renderer,
            &viewport,
            Vector::ZERO,
        );
        assert!(
            overlay.is_some(),
            "the capture scenario must mount the real tooltip overlay"
        );
        drop(overlay);
    }

    let markers = std::fs::read_to_string(&marker).expect("capture markers are written");
    assert_eq!(
        markers
            .lines()
            .filter(|line| *line == crate::capture::tooltip_overlay_marker_line().trim_end())
            .count(),
        1,
        "the real mounted surface emits exactly one tooltip marker: {markers:?}"
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn container_group_capture_seeds_two_expanded_runtime_badges() {
    let mut app = IcedApp::demo();
    apply_capture_target(&mut app, "apps-container-group");
    assert_eq!(app.shell.page(), AppPage::Applications);
    let rows = app.projected_rows();
    let containers: Vec<_> = rows
        .rows()
        .iter()
        .filter_map(|row| match row {
            crate::ui::process_projection::ProjectedRow::GroupHeader {
                container_badge: Some(badge),
                expanded: true,
                member_count,
                ..
            } => Some((badge.as_str(), *member_count)),
            _ => None,
        })
        .collect();
    assert_eq!(
        containers.len(),
        2,
        "both observed runtimes must be present"
    );
    assert!(
        containers
            .iter()
            .any(|(badge, count)| *badge == "Docker" && *count == 2)
    );
    assert!(
        containers
            .iter()
            .any(|(badge, count)| *badge == "Podman" && *count == 2)
    );
    assert!(
        rows.rows()
            .iter()
            .filter(|row| matches!(
                row,
                crate::ui::process_projection::ProjectedRow::Tree { .. }
            ))
            .count()
            >= 4
    );
}
