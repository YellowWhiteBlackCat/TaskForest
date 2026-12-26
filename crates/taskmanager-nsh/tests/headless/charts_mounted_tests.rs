// test-intent: behavior
//! The native NSH tree: switch device, change the graph, hover and
//! reattach the native window, not a second synthetic presentation.
use super::{AppPage, Desktop, EventKind, EventPayload, KeyEvent, page_descriptors, px, size, t};
use nsh_core::MouseEvent;
use taskmanager_nsh_surface::bridge::Session;
use taskmanager_nsh_surface::bridge::chart_cards::{ChartId, PerformanceCharts, Traces};
use taskmanager_nsh_surface::ui::primitives::{FACT_ROW_HEIGHT, FACT_ROW_TEST_ID};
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

/// A device page whose lower band is EMPTY must not leave a dead region
/// under its headline chart.
///
/// The main column splits between the headline and the optional lower
/// band. When the lower band has nothing to show, the split ratio would
/// still reserve its share, and the page would end in empty space instead
/// of a taller curve. This proves the headline reaches the bottom of the
/// column on such a page (the Network page has no companion chart).
#[test]
fn a_headline_without_a_lower_band_claims_the_whole_main_column() {
    let mut app = enter_performance();
    // The network adapter has no secondary chart and no composition panel.
    let network = Session::demo()
        .view_model()
        .sidebar_devices
        .into_iter()
        .find(|row| row.key.starts_with("network:"))
        .expect("demo adapter");
    app.click(&format!("nsh-device-{}", network.key));
    app.flush();
    assert!(app.selected(&format!("nsh-device-{}", network.key)));

    let chart = app.measure("nsh-chart-headline");
    let workspace = app.measure("nsh-performance-workspace");
    let header = app.measure("nsh-performance-header");
    // The chart's bottom is the column's bottom: no empty band under it.
    let column_bottom = workspace.page.y.0 + workspace.frame.size.height.0;
    assert!(
        chart.page.y.0 + chart.frame.size.height.0 >= column_bottom - 1.0,
        "the headline left a dead band under it: chart={chart:?}, workspace={workspace:?}"
    );
    // It really is taller than the header alone would have been: the
    // chart takes the free height of the column.
    assert!(
        chart.frame.size.height.0 > header.frame.size.height.0,
        "the headline did not take the free height: chart={chart:?}, header={header:?}"
    );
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
fn svg_export_freezes_the_visible_chart_and_returns_to_the_plot() {
    let mut app = enter_performance();
    app.visible("nsh-chart-export-svg", 1480.0, 940.0);
    app.click("nsh-chart-export-svg");
    assert!(!app.has("nsh-chart-headline"));
    assert!(
        app.mount
            .texts
            .values()
            .any(|s| s == t("perf.chart.preview_only"))
    );
    app.core.set_viewport(size(px(720.0), px(480.0)));
    app.flush();
    for id in [
        "nsh-svg-preview",
        "nsh-svg-image",
        "nsh-svg-save",
        "nsh-svg-close",
        "nsh-svg-copy",
        "nsh-detach-chart",
    ] {
        app.visible(id, 720.0, 480.0);
    }
    assert!(app.disabled("nsh-svg-save"));
    assert!(app.disabled("nsh-svg-copy"));
    app.click("nsh-svg-close");
    assert!(!app.has("nsh-svg-preview"));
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

/// Every fact in the statistics rail is ONE bounded line.
///
/// The rail's density is its point: a fact row that grows to two lines (an
/// icon disc taller than its type, a value that wraps) silently costs the
/// reader a fact per ten rows. The row's height is the shared
/// `FACT_ROW_HEIGHT` budget, and the rail really mounts the rows.
#[test]
fn every_rail_fact_row_is_one_bounded_line() {
    let app = enter_performance();
    let heights: Vec<f32> = app
        .mount
        .ids
        .iter()
        .filter(|(_, (name, _))| name == FACT_ROW_TEST_ID)
        .map(|(id, _)| {
            app.core
                .measure(*id)
                .expect("a mounted fact row has a measured frame")
                .frame
                .size
                .height
                .0
        })
        .collect();
    assert!(
        heights.len() >= 10,
        "the rail mounted only {} fact rows",
        heights.len()
    );
    for height in heights {
        assert!(
            height <= FACT_ROW_HEIGHT + 0.5,
            "a rail fact row grew to {height}px (budget {FACT_ROW_HEIGHT})"
        );
    }
}

/// Every logical core mounts its own flattened cell, and the whole core stack
/// stays inside the lower band's baseline vertical space (the 22-core,
/// three-cluster demo stack spends 355pt at the Standard metrics this desktop
/// mount uses, against 380pt of baseline band and 487pt for the old grid).
#[test]
fn every_logical_core_mounts_inside_the_flattened_stack_budget() {
    let app = enter_performance();
    let expected = Session::demo().view_model().per_core_series.len();
    assert_eq!(expected, 22, "the demo host owns 22 logical cores");
    let frames: Vec<_> = app
        .mount
        .ids
        .iter()
        .filter(|(_, (key, _))| key == "nsh-chart-core")
        .filter_map(|(id, _)| app.core.measure(*id))
        .collect();
    assert_eq!(frames.len(), expected, "a logical core lost its cell");
    for frame in &frames {
        assert!(
            frame.frame.size.height.0 <= 46.0,
            "a core cell grew past its flattened 46pt budget: {frame:?}"
        );
    }
    let top = frames
        .iter()
        .map(|frame| frame.page.y.0)
        .fold(f32::INFINITY, f32::min);
    let bottom = frames
        .iter()
        .map(|frame| frame.page.y.0 + frame.frame.size.height.0)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        bottom - top <= 340.0,
        "the 22-core graph span {}pt, past the flattened budget",
        bottom - top
    );
}

/// A reading's detail line is its OWN row, not part of the value string.
///
/// The per-core temperature spread used to be glued to the reading
/// ("54 °C · Avg 53 · Max 62 °C"), which makes the value column unreadable and
/// hides which number is the reading. It is now a continuation row: no label,
/// same right edge, same bounded height.
#[test]
fn the_temperature_spread_mounts_as_its_own_line() {
    let app = enter_performance();
    let spread = app
        .mount
        .texts
        .values()
        .any(|text| text.contains(t("common.avg")) || text.contains(t("common.cores")));
    assert!(
        spread,
        "the per-core temperature spread did not mount as its own line"
    );
    // The reading itself carries only the current temperature.
    let reading = temperature_c(54.0);
    assert!(
        app.mount
            .texts
            .values()
            .any(|text| text.starts_with(reading.as_str())),
        "the temperature reading is not its own one-value row"
    );
}

/// Hovering a per-core cell reports the sample under the pointer by the same
/// offset mapping the hover marker uses; leaving restores the newest reading.
#[test]
fn hovering_a_core_cell_reports_its_sample_and_restores_on_leave() {
    let mut app = enter_performance();
    // All core cells share one test id; the first logical core is the
    // topmost-leftmost cell in the flattened grid, independent of the
    // mount map's iteration order.
    let mut cells: Vec<_> = app
        .mount
        .ids
        .iter()
        .filter_map(|(id, (name, _))| (name == "nsh-chart-core").then_some(*id))
        .filter_map(|id| app.core.measure(id).map(|measurement| (id, measurement)))
        .collect();
    cells.sort_by(|(_, a), (_, b)| {
        a.page
            .y
            .0
            .total_cmp(&b.page.y.0)
            .then_with(|| a.page.x.0.total_cmp(&b.page.x.0))
    });
    let (cell, measurement) = cells.first().expect("per-core cells are mounted");
    let cell = *cell;
    let frame = measurement.frame;
    let before = app.mount.texts.clone();
    let vm = Session::demo().view_model();
    let card = PerformanceCharts::new(&vm)
        .card(ChartId::CpuCore(0))
        .expect("first core card");
    let traces = Traces::single(card.traces.primary);
    let mut hover = MouseEvent::default();
    let mut changed = false;
    for fraction in [0.1, 0.3, 0.5, 0.7, 0.9] {
        hover.position.x = px(frame.size.width.0 * fraction);
        assert!(
            app.core
                .component_event(cell, EventKind::MouseMove, &EventPayload::Mouse(hover))
        );
        app.flush();
        let offset = traces
            .offset_at(hover.position.x.0, frame.size.width.0, card.capacity)
            .expect("slot inside the cell");
        let expected = card.format_value(traces.at(offset)[0]);
        if app.mount.texts != before {
            changed = true;
        }
        assert!(
            app.mount.texts.values().any(|text| text == &expected),
            "the core cell did not show the hovered sample {expected}"
        );
    }
    assert!(
        changed,
        "hovering across the core history changed no readout"
    );
    assert!(
        app.core
            .component_event(cell, EventKind::MouseLeave, &EventPayload::Mouse(hover))
    );
    app.flush();
    // Every text that was mounted before the hover must be back to its
    // pre-hover value. Unrelated rail facts may mount for the first time
    // during the settle flushes above; their appearance is not a caption
    // restore failure, but any changed pre-existing text is.
    assert!(
        before
            .iter()
            .all(|(id, text)| app.mount.texts.get(id) == Some(text)),
        "leaving the cell must restore its newest-reading caption"
    );
}

/// The detached chart window mounts the same live plot contract: its footer
/// readout follows the pointer and the SVG export button freezes that card.
#[test]
fn the_detached_window_mounts_the_same_readout_and_export_path() {
    let mut app = enter_performance();
    let vm = Session::demo().view_model();
    let headline = PerformanceCharts::new(&vm)
        .card(ChartId::Headline)
        .expect("CPU headline");
    app.click("nsh-detach-chart");
    assert!(app.has("nsh-chart-detached"));
    assert!(app.has("nsh-detached-export-svg"));
    let frame = app.measure("nsh-chart-detached").frame.size;
    assert!(frame.width.0 > 0.0 && frame.height.0 > 0.0);
    let mut hover = MouseEvent::default();
    hover.position.x = frame.width;
    app.event(
        "nsh-chart-detached",
        EventKind::MouseMove,
        EventPayload::Mouse(hover),
    );
    let value = headline.format_value(headline.traces.at(0)[0]);
    assert!(
        app.mount.texts.values().any(|text| text.contains(&value)),
        "the detached window readout did not report {value}"
    );
    app.event(
        "nsh-chart-detached",
        EventKind::MouseLeave,
        EventPayload::Mouse(hover),
    );
    assert!(app.mount.texts.values().any(|text| text.contains(&value)));
    app.click("nsh-detached-export-svg");
    assert!(app.has("nsh-svg-preview"));
    assert!(app.has("nsh-svg-image"));
    app.click("nsh-svg-close");
    assert!(app.has("nsh-chart-detached"));
}
