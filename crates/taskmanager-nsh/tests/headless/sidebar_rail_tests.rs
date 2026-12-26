// test-intent: behavior
//! The device rail's real geometry: every device the rail owns must fit
//! without the reader having to scroll, and each row must stay inside the
//! rail's bounds.
//!
//! These assertions run against the PRODUCTION root, mounted by the same
//! desktop engine the product ships, so a row that grew past its budget
//! fails here instead of pushing the last device out of sight in a capture.

use super::{Desktop, EventKind, EventPayload, KeyEvent, px, size};
use taskmanager_nsh_surface::bridge::Session;

/// The Performance page, in its rail form.
fn performance_rail(width: f32, height: f32) -> Desktop {
    let mut app = Desktop::new(width, height);
    app.click("command.show_performance.label");
    app.flush();
    app
}

/// One mounted device row: its owner key, its top edge and its height.
struct DeviceRow {
    key: String,
    top: f32,
    height: f32,
}

/// The device rows the rail mounts, in the order the owner projects them.
fn device_rows(app: &Desktop) -> Vec<DeviceRow> {
    Session::demo()
        .view_model()
        .sidebar_devices
        .iter()
        .map(|row| {
            let measured = app.measure(&format!("nsh-device-{}", row.key));
            DeviceRow {
                key: row.key.clone(),
                top: measured.page.y.0,
                height: measured.frame.size.height.0,
            }
        })
        .collect()
}

/// The rail's bottom edge: where its rows must stay above.
fn rail_bottom(app: &Desktop) -> f32 {
    let sidebar = app.measure("nsh-device-sidebar");
    sidebar.page.y.0 + sidebar.frame.size.height.0
}

/// Every device the rail owns is mounted, and every one of them ends above
/// the rail's bottom edge: the last device must not be pushed out of sight.
#[test]
fn every_device_row_stays_inside_the_rail() {
    let app = performance_rail(1180.0, 780.0);
    let rows = device_rows(&app);
    assert!(rows.len() >= 5, "the demo rail owns no devices");
    let bottom = rail_bottom(&app);
    for row in &rows {
        assert!(
            row.top + row.height <= bottom + 1.0,
            "the {} row ends at {}pt, past the rail's {bottom}pt bottom",
            row.key,
            row.top + row.height
        );
    }
    let last = rows.last().expect("a device row");
    assert!(
        last.top + last.height <= bottom + 1.0,
        "the last device ({}) is cut off by the {bottom}pt rail",
        last.key
    );
}

/// The row pitch leaves room for the reference's device count: the GPUI
/// rail shows seven devices, so NSH's rail must hold the same count at the
/// same window height. The pitch is MEASURED from the real rows.
#[test]
fn the_rail_pitch_holds_the_reference_device_count() {
    let app = performance_rail(1180.0, 780.0);
    let rows = device_rows(&app);
    assert!(rows.len() >= 2, "the rail has no rows to measure");
    let pitch = rows[1].top - rows[0].top;
    assert!(pitch > 0.0, "the rail stacks its rows without a gap");
    let viewport = rail_bottom(&app) - rows[0].top;
    let capacity = ((viewport - rows[0].height) / pitch).floor() as usize + 1;
    assert!(
        capacity >= 7,
        "the rail holds only {capacity} devices at a {pitch}pt pitch in a {viewport}pt viewport"
    );
}

/// A device row spends a bounded height, so the rail's capacity does not
/// collapse when the UI size grows.
#[test]
fn one_device_row_stays_within_its_height_budget() {
    let app = performance_rail(1180.0, 780.0);
    for row in device_rows(&app) {
        assert!(
            row.height <= 72.0,
            "the {} row spends {}pt, past the rail's budget",
            row.key,
            row.height
        );
    }
}

/// Every device paints its title and its reading as their own lines, with
/// exactly the owner's content: the rail never paints the full caption with
/// its trailing qualifier in place of the bounded reading.
#[test]
fn every_device_paints_its_title_and_its_bounded_reading() {
    let app = performance_rail(1180.0, 780.0);
    for row in Session::demo().view_model().sidebar_devices {
        assert!(
            !row.title.is_empty() && app.mount.texts.values().any(|text| *text == row.title),
            "the title {:?} of {} is not painted",
            row.title,
            row.key
        );
        if row.reading.is_empty() {
            continue;
        }
        assert!(
            app.mount.texts.values().any(|text| *text == row.reading),
            "the reading {:?} of {} is not painted",
            row.reading,
            row.key
        );
        assert!(
            !row.reading.contains('…'),
            "the reading of {} carries an ellipsis: {:?}",
            row.key,
            row.reading
        );
    }
}

/// The processor's per-core temperature spread is a second measurement: the
/// rail keeps it out of the reading line, so the reading never ends in the
/// dangling `· co…` the old row painted.
#[test]
fn the_reading_never_ends_in_a_dangling_qualifier() {
    for row in Session::demo().view_model().sidebar_devices {
        assert!(
            !row.reading.contains('…'),
            "the reading of {} carries an ellipsis: {:?}",
            row.key,
            row.reading
        );
        assert!(
            !row.reading.trim_end().ends_with('·'),
            "the reading of {} ends in a separator: {:?}",
            row.key,
            row.reading
        );
    }
    let cpu = Session::demo()
        .view_model()
        .sidebar_devices
        .into_iter()
        .find(|row| row.key == "cpu")
        .expect("cpu row");
    assert!(
        !cpu.reading.contains("cores"),
        "the core spread is a qualifier, not the reading: {:?}",
        cpu.reading
    );
    assert!(
        cpu.reading.contains('%') && cpu.reading.contains("GHz"),
        "the CPU reading keeps its usage and clock: {:?}",
        cpu.reading
    );
}

/// The rail keeps working as a horizontal strip: the same rows mount, and
/// the strip still carries the edit control.
#[test]
fn the_device_strip_keeps_every_row_reachable() {
    let mut app = Desktop::new(1180.0, 780.0);
    app.click("command.show_performance.label");
    app.flush();
    // Narrow the window until the rail folds into the strip.
    app.core.set_viewport(size(px(720.0), px(480.0)));
    app.flush();
    app.visible("nsh-device-strip", 720.0, 480.0);
    for row in Session::demo().view_model().sidebar_devices {
        assert!(
            app.has(&format!("nsh-device-{}", row.key)),
            "the strip dropped the {} row",
            row.key
        );
    }
    assert!(
        app.has("nsh-sidebar-edit"),
        "the strip lost its edit control"
    );
}

/// The rail's resize gutter still resizes the rail, and the rows keep their
/// identity across the new width.
#[test]
fn resizing_the_rail_keeps_every_row_mounted() {
    let mut app = performance_rail(1180.0, 780.0);
    let before = app.measure("nsh-device-sidebar").frame.size.width.0;
    app.event("nsh-device-resize", EventKind::Focus, EventPayload::None);
    let mut right = KeyEvent::default();
    right.key = "ArrowRight".into();
    app.event(
        "nsh-device-resize",
        EventKind::KeyDown,
        EventPayload::Key(right),
    );
    let after = app.measure("nsh-device-sidebar").frame.size.width.0;
    assert!(
        after > before,
        "the rail did not widen: {before} -> {after}"
    );
    for row in device_rows(&app) {
        assert!(
            app.has(&format!("nsh-device-{}", row.key)),
            "the {} row vanished",
            row.key
        );
    }
}

/// The edit mode still mounts the per-device visibility controls on the rows
/// it shows, so a denser row did not drop the editor.
#[test]
fn the_dense_row_keeps_the_visibility_controls() {
    let mut app = performance_rail(1180.0, 780.0);
    assert!(!app.has("nsh-visibility-memory"));
    app.click("nsh-sidebar-edit");
    for row in Session::demo().view_model().sidebar_devices {
        assert!(
            app.has(&format!("nsh-visibility-{}", row.key)),
            "the {} row lost its visibility control",
            row.key
        );
    }
}
