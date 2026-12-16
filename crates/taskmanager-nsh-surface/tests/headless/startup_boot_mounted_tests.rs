//! test-intent: behavior
use std::collections::{HashMap, HashSet};

use nsh_core::canvas::{CanvasOp, Num};
use nsh_core::element::{JsEvent, Root};
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, MountItem, NodeId};
use taskmanager_application::i18n::t;
use unicode_width::UnicodeWidthStr;

use super::{BootRow, cell_boot_rows, desktop_boot_rows, terminal_boot_row};
use crate::bridge::{BootComparison, BootSegmentView, Session, StartupEvidenceView, ViewModel};

fn observed_report() -> ViewModel {
    let mut model = Session::demo().view_model();
    model.startup_evidence = Some(StartupEvidenceView {
        failed_units: "3".to_owned(),
        critical_chain: "graphical.target".to_owned(),
    });
    model.startup_boot_total_ms = Some(1_000);
    model.startup_boot_lines = vec!["untimed.service".to_owned()];
    model.startup_boot_segments = vec![
        BootSegmentView {
            unit: "zero.service".to_owned(),
            start_ms: 100,
            end_ms: 100,
            duration_ms: Some(0),
            comparison: None,
        },
        BootSegmentView {
            unit: "unknown-duration.service".to_owned(),
            start_ms: 300,
            end_ms: 300,
            duration_ms: None,
            comparison: None,
        },
        BootSegmentView {
            unit: "long-named-服务-late.service".to_owned(),
            start_ms: 500,
            end_ms: 625,
            duration_ms: Some(125),
            comparison: Some(BootComparison {
                previous_ms: 150,
                delta_ms: -25,
            }),
        },
    ];
    model
}

#[component]
fn BootFixture() -> impl IntoElement {
    view()
        .w_full()
        .min_w_0()
        .child(desktop_boot_rows(signal(observed_report())))
}

#[derive(Default)]
struct DrawingCapture {
    canvas_ids: HashMap<String, NodeId>,
    fills: HashMap<NodeId, [f32; 4]>,
    text: HashSet<String>,
}

impl DrawingCapture {
    fn poll(&mut self, core: &mut Core<ApproxTextEngine>) {
        for _ in 0..16 {
            if let Some(batch) = core.commit() {
                for item in batch.items {
                    match item {
                        MountItem::ViewProps { id, props } => {
                            if let Some(name) = props.test_id {
                                self.canvas_ids.insert(name.to_string(), id);
                            }
                        }
                        MountItem::Canvas { id, drawing } => {
                            if let Some(rect) = drawing.ops.iter().find_map(|op| match op {
                                CanvasOp::FillRect(
                                    [Num::Const(x), Num::Const(y), Num::Const(w), Num::Const(h)],
                                ) => Some([*x, *y, *w, *h]),
                                _ => None,
                            }) {
                                self.fills.insert(id, rect);
                            }
                        }
                        MountItem::Text { text, .. } => {
                            self.text.insert(text.text.to_string());
                        }
                        _ => {}
                    }
                }
            }
            let mut events = Vec::new();
            core.take_events(&mut events);
            if events.is_empty() {
                return;
            }
            for event in events {
                match event {
                    JsEvent::Event(id, kind, payload) => {
                        core.component_event(id, kind, &payload);
                    }
                    JsEvent::LayoutListener {
                        host,
                        id,
                        listener,
                        frame,
                    } => {
                        core.component_layout(host, id, &listener, frame);
                    }
                    _ => {}
                }
            }
        }
        panic!("NSH boot layout did not settle");
    }

    fn rect(&self, ordinal: usize) -> [f32; 4] {
        let key = format!("nsh-boot-track-{ordinal}");
        let id = self
            .canvas_ids
            .get(&key)
            .unwrap_or_else(|| panic!("missing mounted track {key}"));
        *self
            .fills
            .get(id)
            .unwrap_or_else(|| panic!("no layout drawing for {key}"))
    }
}

#[test]
fn startup_boot_actual_desktop_canvas_shares_time_axis_and_reflows() {
    let mut core = Core::new(ApproxTextEngine, size(px(750.0), px(420.0)));
    core.mount_root(&Root::of::<BootFixture>());
    let mut mounted = DrawingCapture::default();
    mounted.poll(&mut core);
    let zero = mounted.rect(0);
    let unknown = mounted.rect(1);
    let wide = mounted.rect(2);
    assert!(0.0 < zero[0] && zero[0] < unknown[0] && unknown[0] < wide[0]);
    assert!(
        unknown[3] < zero[3],
        "unmeasured activation is not a zero bar"
    );
    assert!(
        (wide[0] / wide[2] - 4.0).abs() < 0.01,
        "500 ms origin, 125 ms extent: {wide:?}"
    );
    assert!(
        mounted
            .text
            .iter()
            .any(|text| text.contains("150 ms → 125 ms (-25 ms)"))
    );
    assert!(
        mounted
            .text
            .iter()
            .any(|text| text.contains(t("startup.impact_unmeasured")))
    );
    assert!(mounted.text.contains("untimed.service"));
    core.set_viewport(size(px(318.0), px(360.0)));
    mounted.poll(&mut core);
    let narrow = mounted.rect(2);
    assert!(0.0 < narrow[0] && narrow[0] < wide[0]);
    assert!(narrow[2] < wide[2] && (narrow[0] / narrow[2] - 4.0).abs() < 0.01);
}

#[component]
fn TerminalBootFixture() -> impl IntoElement {
    let row = cell_boot_rows(&observed_report(), 36)
        .into_iter()
        .find(|row| matches!(row, BootRow::Timing { ordinal: 1, .. }))
        .expect("position without duration");
    terminal_boot_row(computed(move || row.clone()), || 36, px(16.0))
}

#[test]
fn startup_boot_actual_terminal_renders_distinct_markers_and_narrow_facts() {
    let mut core = Core::new(ApproxTextEngine, size(px(300.0), px(128.0)));
    core.mount_root(&Root::of::<TerminalBootFixture>());
    let mut mounted = DrawingCapture::default();
    mounted.poll(&mut core);
    let line = mounted
        .text
        .iter()
        .find(|line| line.contains('?'))
        .expect("actual NSH marker");
    assert!(line.width() <= 36);
    let rows = cell_boot_rows(&observed_report(), 36);
    let lines: Vec<_> = rows.iter().map(|row| row.cell_text(36)).collect();
    let zero = lines
        .iter()
        .find(|line| line.contains('│'))
        .expect("measured zero");
    let interval = lines
        .iter()
        .find(|line| line.contains('━'))
        .expect("interval");
    assert!(zero.find('│').unwrap() < line.find('?').unwrap());
    let (_, plot) = interval.split_once("  ").expect("label / track");
    assert!(
        plot.starts_with("······"),
        "late interval starts at half of a 12-cell lane: {plot:?}"
    );
    assert!(lines.iter().all(|line| line.width() <= 36));
    let text = lines.join(" ");
    assert!(text.contains("long-named-服务-late.service"), "{text}");
    assert!(text.contains("150 ms → 125 ms (-25 ms)"), "{text}");
    assert!(text.contains(t("startup.impact_unmeasured")));
    assert!(text.contains("untimed.service"));
}
