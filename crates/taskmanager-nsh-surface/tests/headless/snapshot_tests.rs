//! test-intent: behavior
//! Exercise the same projection/viewport that paints both NSH snapshots
//! and the terminal, without mounting a window or opening a real terminal.

use taskmanager_application::i18n::{Language, t, with_language};
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::{AppAction, AppPage};
use taskmanager_assets::product::NAME;
use unicode_width::UnicodeWidthStr;

use super::{FrameRow, confirmation_fits, frame_rows, frame_rows_at, frame_text, snapshot_text};
use crate::bridge::Session;

fn assert_bounds(rows: &[FrameRow], width: u16, height: u16) {
    assert!(rows.len() <= usize::from(height));
    for row in rows {
        assert!(row.text.width() <= usize::from(width), "{row:?}");
        assert!(!row.text.contains(char::is_control), "{row:?}");
    }
}

#[test]
fn cli_frame_is_a_fresh_demo_with_real_columns_and_consistent_cell_bounds() {
    for language in Language::ALL {
        with_language(language, || {
            let snapshot = snapshot_text(120, 36);
            assert!(snapshot.contains(NAME));
            assert!(snapshot.contains(t("demo.no_host_actions")));
            assert!(snapshot.contains(t("common.memory")));
            assert!(snapshot.contains("zed") && snapshot.contains("4201"));
            assert!(snapshot.contains("kworker/u64:2"));
            assert_eq!(snapshot, snapshot_text(120, 36));

            let model = Session::demo().view_model();
            for (width, height) in [
                (0, 12),
                (40, 0),
                (1, 1),
                (40, 12),
                (54, 16),
                (80, 24),
                (120, 36),
            ] {
                let rows = frame_rows(&model, width, height);
                assert_bounds(&rows, width, height);
                let painted = rows
                    .iter()
                    .map(|row| row.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                assert_eq!(snapshot_text(width, height), painted);
                if width >= 40 && height >= 12 {
                    assert!(painted.contains(t("tab.apps")));
                    assert!(painted.contains(t("proc.pid")));
                    assert!(painted.contains("4201"));
                    assert!(painted.contains(t("common.cpu")));
                }
            }
        });
    }
}

#[test]
fn search_sort_and_column_changes_reach_the_painted_table() {
    let mut session = Session::demo();
    session.set_search("zed");
    let model = session.view_model();
    let filtered = frame_text(&model, 80, 16);
    assert!(filtered.contains(t("search.processes")));
    assert!(filtered.contains("4201"));
    assert!(!filtered.contains("gnome-shell"));
    session.set_search("definitely-no-such-process");
    let empty = frame_rows(&session.view_model(), 80, 12);
    assert!(
        empty
            .iter()
            .any(|row| row.text == t("proc.no_processes_match"))
    );
    assert!(empty.iter().all(|row| row.target.is_none()));

    session.set_search("");
    session.handle_key("Escape", false, false, false, false);
    let before = session.view_model();
    assert!(frame_text(&before, 120, 36).contains("gnome-shell"));
    session.handle_key("s", false, false, false, false);
    let sorted = session.view_model();
    assert_ne!(sorted.sort_text, before.sort_text);
    assert!(frame_text(&sorted, 120, 36).contains(&sorted.sort_text));
    session.toggle_column("PID");
    let hidden = frame_text(&session.view_model(), 120, 36);
    assert!(!hidden.contains("4201"));
    assert!(hidden.contains("zed"));
}

#[test]
fn compact_viewport_tracks_focus_and_hit_indices_even_at_the_end() {
    let mut session = Session::focused_flat_demo();
    let last = session.view_model().rows.len() - 1;
    session.select_row(last);
    let model = session.view_model();
    let rows = frame_rows(&model, 40, 5);
    let focused = rows
        .iter()
        .find(|row| row.target == Some(last))
        .expect("last hit target");
    assert!(focused.text.starts_with('▸'));
    assert!(focused.text.contains(&model.rows[last].pid.to_string()));
    let previous = rows
        .iter()
        .find_map(|row| row.target)
        .expect("previous row");
    assert!(previous > 0 && previous < last);
    assert!(session.select_process_row(&model.rows[previous]));
    assert_eq!(
        session.view_model().selected_pid,
        Some(model.rows[previous].pid)
    );
}

#[test]
fn confirmation_owns_all_hit_targets_and_never_offers_a_truncated_action() {
    let mut session = Session::focused_flat_demo();
    session.select_row(0);
    let original = session.view_model();
    assert!(!confirmation_fits(&original, 80, 24));
    session.request_end_task();
    let armed = session.view_model();
    let overlay = armed.overlay.as_ref().expect("selected demo process");
    let full = frame_rows(&armed, 40, 10);
    assert_bounds(&full, 40, 10);
    assert!(confirmation_fits(&armed, 40, 10));
    assert!(full.iter().all(|row| row.target.is_none()));
    let text = frame_text(&armed, 40, 10);
    assert!(text.contains(&overlay.title));
    assert!(text.contains(&original.rows[0].pid.to_string()));
    assert!(text.contains(&overlay.confirm_label) && text.contains(t("common.cancel")));

    let clipped = frame_rows(&armed, 40, 2);
    assert!(!confirmation_fits(&armed, 40, 2));
    assert!(clipped.iter().all(|row| row.target.is_none()));
    assert_eq!(clipped[0].text, t("empty.terminal_too_small"));
    session.dismiss_overlay();
    let restored = session.view_model();
    assert!(restored.overlay.is_none());
    assert_eq!(restored.selected_pid, original.selected_pid);
    assert!(
        frame_rows(&restored, 40, 10)
            .iter()
            .any(|row| row.target == Some(0))
    );
}

#[test]
fn switching_pages_replaces_rows_and_pointer_ownership_in_both_locales() {
    for language in Language::ALL {
        with_language(language, || {
            let mut session = Session::demo();
            for (page, label) in [
                (AppPage::Services, "tab.services"),
                (AppPage::Startup, "tab.startup"),
                (AppPage::Users, "tab.users"),
            ] {
                session.act(AppAction::SelectPage(page));
                session.select_list_row(1);
                let model = session.view_model();
                let list = match page {
                    AppPage::Startup => &model.startup,
                    AppPage::Users => &model.sessions,
                    _ => &model.services,
                };
                let rows = frame_rows(&model, 80, 12);
                assert_bounds(&rows, 80, 12);
                assert!(rows[0].text.contains(t(label)));
                let selected = rows
                    .iter()
                    .find(|row| row.target == Some(1))
                    .expect("second target");
                assert!(selected.text.starts_with('▸'));
                assert!(selected.text.contains(&list[1].title));
                assert!(!rows.iter().any(|row| row.text.contains("gnome-shell")));
            }
            session.act(AppAction::SelectPage(AppPage::AppHistory));
            let history = session.view_model();
            let status = history
                .history
                .notice
                .as_deref()
                .expect("no persisted demo history");
            assert!(
                frame_text(&history, 120, 12).contains(status.lines().next().expect("heading"))
            );
            assert!(
                frame_rows(&history, 40, 10)
                    .iter()
                    .all(|row| row.target.is_none())
            );
        });
    }
}

/// Each device row in the terminal leads with its READING: the one number a
/// reader scans for, whichever caption the owner put it on.
#[test]
fn every_device_row_leads_with_its_reading() {
    let mut session = Session::demo();
    // The demo opens on Applications; the device rail lives on Performance.
    session.act(AppAction::SelectPage(AppPage::Performance));
    let model = session.view_model();
    // Wide enough that no row is clipped: this test is about the ORDER of a
    // row's facts, not about how much of it a narrow terminal keeps.
    let rows = frame_rows(&model, 200, 40);
    for (index, device) in model.sidebar_devices.iter().enumerate() {
        if device.reading.is_empty() {
            continue;
        }
        // The rail's own row is the one the frame targets at this device's
        // index; the detail panel beside it repeats the title but is not a
        // navigation target.
        let row = rows
            .iter()
            .find(|row| row.target == Some(index))
            .unwrap_or_else(|| panic!("no terminal row for {}: {rows:?}", device.key));
        let reading = row.text.find(&device.reading).unwrap_or_else(|| {
            panic!(
                "the {} row dropped its reading {:?}: {}",
                device.key, device.reading, row.text
            )
        });
        // The reading comes before the row's other caption, if that one
        // fits at all.
        let other = match device.reading_line {
            crate::bridge::SidebarReadingLine::First => &device.cap2,
            crate::bridge::SidebarReadingLine::Second => &device.cap1,
        };
        if let Some(other_at) = row.text.find(other.as_str()) {
            assert!(
                reading < other_at,
                "the {} row leads with its caption: {}",
                device.key,
                row.text
            );
        }
    }
}

#[test]
fn performance_scroll_keeps_the_selected_device_and_system_changes_the_document() {
    let mut session = Session::demo();
    session.handle_key("1", false, true, false, false);
    session.select_device("memory");
    let model = session.view_model();
    let index = model
        .sidebar_devices
        .iter()
        .position(|device| device.key == "memory")
        .expect("memory");
    let selected = model.perf_detail.as_ref().expect("memory details");
    let (first, _) = frame_rows_at(&model, 40, 10, 0);
    let (last, offset) = frame_rows_at(&model, 40, 10, usize::MAX);
    assert!(offset > 0);
    assert_ne!(first, last);
    for page in [&first, &last] {
        assert_bounds(page, 40, 10);
        assert!(
            page.iter()
                .any(|row| row.target == Some(index) && row.text.starts_with('▸'))
        );
        assert!(page.iter().any(|row| row.text.starts_with(&selected.title)));
    }

    session.act(AppAction::SelectPage(AppPage::System));
    let dashboard = frame_text(&session.view_model(), 80, 24);
    assert!(dashboard.contains(t("dashboard.active_alerts")));
    session.set_system_section(SystemPageSection::Hardware);
    let hardware = session.view_model();
    let first = frame_rows(&hardware, 40, 10);
    assert!(
        first
            .iter()
            .any(|row| row.text.contains(t("dashboard.hardware")))
    );
    let (last, skip) = frame_rows_at(&hardware, 40, 10, usize::MAX);
    assert!(skip > 0);
    assert!(last.iter().all(|row| row.target.is_none()));
    assert_ne!(first, last);
    session.set_system_section(SystemPageSection::Health);
    let health = frame_text(&session.view_model(), 80, 24);
    assert!(health.contains(t("health.title")));
    assert!(!health.contains(t("dashboard.active_alerts")));
}

#[test]
fn property_scroll_clamps_after_resize_and_closing_restores_list_targets() {
    let mut session = Session::focused_flat_demo();
    session.select_row(0);
    session.open_properties();
    let model = session.view_model();
    let first = frame_rows(&model, 40, 10);
    assert!(
        first
            .iter()
            .any(|row| row.text.contains(&model.rows[0].name))
    );
    let (last, bottom) = frame_rows_at(&model, 40, 10, usize::MAX);
    assert!(bottom > 0);
    assert_ne!(first, last);
    assert!(last.iter().all(|row| row.target.is_none()));
    let (up, actual) = frame_rows_at(&model, 40, 10, bottom - 1);
    assert_eq!(actual, bottom - 1);
    assert_ne!(up, last);
    assert_eq!(frame_rows_at(&model, 120, 120, bottom).1, 0);
    session.close_properties();
    assert!(
        frame_rows(&session.view_model(), 40, 10)
            .iter()
            .any(|row| row.target.is_some())
    );

    session.act(AppAction::SelectPage(AppPage::Services));
    session.select_list_row(0);
    session.open_service_details();
    let details = frame_rows(&session.view_model(), 80, 12);
    assert!(details.iter().all(|row| row.target.is_none()));
    assert!(
        details
            .iter()
            .any(|row| row.text.contains(t("dialog.service_details")))
    );
}

#[test]
fn wide_graphemes_and_provider_controls_do_not_shift_or_create_targets() {
    let mut model = Session::focused_flat_demo().view_model();
    model.rows[0].name = "远端\r\n\u{1b}[31m\u{9b}\u{202e}xyz".to_owned();
    let rows = frame_rows(&model, 40, 12);
    assert_bounds(&rows, 40, 12);
    let row = rows
        .iter()
        .find(|row| row.target == Some(0))
        .expect("process row");
    assert!(row.text.contains("远端"));
    assert!(!row.text.contains('\u{202e}'));
    assert!(row.text.contains(&model.rows[0].pid.to_string()));

    let mut failed = Session::failed("e\u{301}画👩‍💻".into()).view_model();
    let split = frame_rows(&failed, 2, 6);
    assert_bounds(&split, 2, 6);
    assert_eq!(
        split
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        ["e\u{301}", "画", "👩‍💻"]
    );
    failed.error = Some("collector not available".to_owned());
    assert_eq!(frame_text(&failed, 40, 10), "collector not available");
}

#[test]
fn selected_gpu_metric_uses_its_own_unit_and_does_not_carry_a_stale_value() {
    use taskmanager_shell::presentation::gpu_chart_metric::GpuChartMetric;
    use taskmanager_shell::presentation::{MISSING_VALUE, temperature_c};

    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    let key = session
        .view_model()
        .sidebar_devices
        .iter()
        .find(|row| row.key.starts_with("gpu:"))
        .expect("demo GPU")
        .key
        .clone();
    session.select_device(&key);
    assert!(session.cycle_gpu_chart_metric());
    let mut model = session.view_model();
    let metric = model.gpu_metric.as_ref().expect("GPU controls").selected;
    assert_eq!(metric, GpuChartMetric::Temperature);
    model.gpu_series = vec![21.0];
    let live = frame_text(&model, 40, 10);
    let label = t(metric.label_key());
    assert!(live.contains(&format!("{label}: {}", temperature_c(21.0))));
    model.gpu_series.push(f32::NAN);
    let gap = frame_text(&model, 40, 10);
    assert!(gap.contains(&format!("{label}: {MISSING_VALUE}")));
    assert!(!gap.contains(&temperature_c(21.0)));
}

#[test]
fn confirmation_preserves_each_frozen_preview_line_and_charges_it_to_the_budget() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.request_end_task();
    let mut model = session.view_model();
    model.overlay.as_mut().expect("confirmed target").body =
        "PID 1 · root\n  PID 2 · child\n  PID 3 · third".to_owned();
    assert!(!confirmation_fits(&model, 80, 4));
    assert!(confirmation_fits(&model, 80, 5));
    let lines = frame_rows(&model, 80, 5);
    assert_eq!(lines[1].text, "PID 1 · root");
    assert_eq!(lines[2].text, "  PID 2 · child");
    assert_eq!(lines[3].text, "  PID 3 · third");
    assert!(
        lines
            .iter()
            .all(|line| line.target.is_none() && !line.document)
    );
}

#[test]
fn resource_limits_panel_projects_into_the_cell_body_instead_of_the_page() {
    for language in Language::ALL {
        with_language(language, || {
            let mut session = Session::demo();
            session.focus_demo_leaf(4201);
            session.open_resource_limits();
            let model = session.view_model();
            assert!(
                model.resource_limits.is_some(),
                "the process action opens the shared resource-limits editor"
            );
            let rows = frame_rows(&model, 80, 24);
            assert_bounds(&rows, 80, 24);
            let text = rows
                .iter()
                .map(|row| row.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(text.contains(t("proc.resource_limits")));
            assert!(text.contains(&format!("{}: ", t("proc.resource_memory_max"))));
            assert!(text.contains(&format!("{}: ", t("proc.resource_cpu_max"))));
            assert!(text.contains(t("common.close")));
            assert!(
                rows.iter().all(|row| row.document),
                "the page body is not painted beneath the panel"
            );
            // The terminal body uses the same Content-mode projection, with no
            // floating layer and no extra status band (ADR-066).
            let (content, offset) = super::body_rows_at(&model, 80, 24, 0);
            assert_eq!(offset, 0);
            let content_text = content
                .iter()
                .map(|row| row.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(content_text.contains(t("proc.resource_limits")));
            assert!(content_text.contains(&format!("{}: ", t("proc.resource_memory_max"))));
            assert!(
                content.iter().all(|row| row.document),
                "the terminal body paints only the panel lines"
            );
            session.dismiss_panel();
            assert!(session.view_model().resource_limits.is_none());
        });
    }
}
