//! test-intent: behavior
//! Mount the real application-history component and check desktop numeric
//! presentation plus the unchanged terminal cell-mode geometry.

use std::collections::HashMap;
use std::sync::Arc;

use nsh_core::canvas::Drawing;
use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{
    ApproxTextEngine, AttributedText, Core, FontVariant, Measurement, MountItem, NodeId, TextAlign,
};
use taskforest_core::core::history::{ApplicationHistoryIdentity, HistoryWindow};
use taskmanager_application::i18n::t;
use taskmanager_theme::tokens::{FONT_WEIGHT_MEDIUM, FONT_WEIGHT_NORMAL};

use super::{HistoryLayout, app_history};
use crate::bridge::app_history::{HistoryAction, HistoryRowView, HistoryView};
use crate::bridge::{
    LeaderboardAction, LeaderboardEvolutionView, SnapshotDiffAction, SnapshotDiffView,
};
use crate::theme_binding::tokens;
use crate::ui::ChromeMetrics;

const VIEWPORT_WIDTH: f32 = 960.0;
const VIEWPORT_HEIGHT: f32 = 420.0;
const CELL_HEIGHT: f32 = 16.0;

fn row() -> HistoryRowView {
    HistoryRowView {
        id: ApplicationHistoryIdentity::UnverifiedProcessName("demo-app".to_owned()),
        name: "Demo Editor".to_owned(),
        identity_label: t("history.application.unverified"),
        peak_cpu: "42.5%".to_owned(),
        peak_memory: "512 MB".to_owned(),
        peak_processes: "7".to_owned(),
        trend: "▁▄█".to_owned(),
        trend_samples: vec![1.0, 4.0, 9.0, 6.0],
    }
}

fn history() -> Arc<HistoryView> {
    Arc::new(HistoryView {
        window: HistoryWindow::OneHour,
        refreshing: false,
        notice: None,
        replay_enabled: true,
        current_page: 0,
        page_count: 1,
        rows: vec![row()],
    })
}

fn snapshot_diff() -> Arc<SnapshotDiffView> {
    Arc::new(SnapshotDiffView {
        empty: true,
        ..SnapshotDiffView::default()
    })
}

fn leaderboard() -> Arc<LeaderboardEvolutionView> {
    Arc::new(LeaderboardEvolutionView {
        empty: true,
        ..LeaderboardEvolutionView::default()
    })
}

fn application_text() -> String {
    let row = row();
    format!("{} · {}", row.name, row.identity_label)
}

#[component]
fn DesktopHistoryFixture() -> impl IntoElement {
    view().size_full().min_w_0().child(app_history(
        computed(history),
        computed(snapshot_diff),
        computed(leaderboard),
        HistoryLayout {
            compact: computed(|| false),
            cell_height: None,
            band_on_title_line: false,
        },
        |_action: HistoryAction| {},
        |_action: SnapshotDiffAction| {},
        |_action: LeaderboardAction| {},
    ))
}

#[component]
fn CellHistoryFixture() -> impl IntoElement {
    view().size_full().min_w_0().child(app_history(
        computed(history),
        computed(snapshot_diff),
        computed(leaderboard),
        HistoryLayout {
            compact: computed(|| false),
            cell_height: Some(px(CELL_HEIGHT)),
            band_on_title_line: false,
        },
        |_action: HistoryAction| {},
        |_action: SnapshotDiffAction| {},
        |_action: LeaderboardAction| {},
    ))
}

#[derive(Default)]
struct Mounted {
    texts: HashMap<NodeId, Arc<AttributedText>>,
    parents: HashMap<NodeId, NodeId>,
    /// The canvas drawings the mount produced, by node id.
    drawings: HashMap<NodeId, Arc<Drawing>>,
}

impl Mounted {
    fn collect(&mut self, core: &mut Core<ApproxTextEngine>) {
        for _ in 0..8 {
            let Some(batch) = core.commit() else {
                break;
            };
            for item in batch.items {
                match item {
                    MountItem::Insert { parent, child, .. } => {
                        self.parents.insert(child, parent);
                    }
                    MountItem::Text { id, text, .. } => {
                        self.texts.insert(id, text);
                    }
                    MountItem::Delete { id } => {
                        self.texts.remove(&id);
                        self.parents.remove(&id);
                        self.drawings.remove(&id);
                    }
                    MountItem::Canvas { id, drawing } => {
                        self.drawings.insert(id, drawing);
                    }
                    _ => {}
                }
            }
        }
    }

    fn node(&self, rendered: &str) -> NodeId {
        let mut matching = self
            .texts
            .iter()
            .filter_map(|(id, text)| (text.text == rendered).then_some(*id));
        let id = matching.next().unwrap_or_else(|| {
            let available: Vec<&str> = self.texts.values().map(|text| text.text.as_str()).collect();
            panic!("missing rendered text {rendered:?}; available {available:?}")
        });
        assert!(matching.next().is_none(), "duplicate text {rendered:?}");
        id
    }

    fn attributed(&self, rendered: &str) -> &AttributedText {
        let id = self.node(rendered);
        self.texts.get(&id).expect("mounted text node")
    }
}

fn mount(root: Root) -> (Core<ApproxTextEngine>, Mounted) {
    let window = size(px(VIEWPORT_WIDTH), px(VIEWPORT_HEIGHT));
    let mut core = Core::new(ApproxTextEngine, window);
    core.set_components(nsh_base::registry());
    let root = root.tokens(tokens());
    core.mount_root(&root);
    let mut mounted = Mounted::default();
    mounted.collect(&mut core);
    (core, mounted)
}

fn measured(core: &Core<ApproxTextEngine>, id: NodeId) -> Measurement {
    core.measure(id)
        .unwrap_or_else(|| panic!("missing layout frame for {id:?}"))
}

/// The desktop history paints the trend as a real curve on the canvas, not
/// as a character ramp: the reader sees the shape of the trend.
#[test]
fn desktop_history_paints_the_trend_as_a_drawn_curve() {
    let (_core, mounted) = mount(Root::of::<DesktopHistoryFixture>());
    let drawings: Vec<&Arc<Drawing>> = mounted.drawings.values().collect();
    assert!(
        !drawings.is_empty(),
        "the desktop history paints a canvas for the trend column"
    );
    assert!(
        drawings.iter().all(|drawing| !drawing.ops.is_empty()),
        "every mounted trend canvas carries its own paint"
    );
}

#[test]
fn desktop_history_weights_application_and_right_aligns_tabular_numeric_columns() {
    let (core, mounted) = mount(Root::of::<DesktopHistoryFixture>());
    let fixture = history();
    let row = &fixture.rows[0];
    let application = application_text();
    let numeric_values = [
        row.peak_cpu.as_str(),
        row.peak_memory.as_str(),
        row.peak_processes.as_str(),
    ];
    for &value in &numeric_values {
        let text = mounted.attributed(value);
        assert_eq!(
            text.align,
            TextAlign::Right,
            "numeric cell {value:?} is right-aligned"
        );
        assert!(
            !text.spans.is_empty()
                && text
                    .spans
                    .iter()
                    .all(|span| span.style.font_variant.has(FontVariant::TABULAR_NUMS)),
            "numeric cell {value:?} uses tabular numerals"
        );
    }

    let header_labels = [
        t("common.name"),
        t("history.application.peak_cpu"),
        t("history.application.peak_memory"),
        t("history.application.peak_processes"),
        t("history.application.cpu_trend"),
    ];
    let caption = ChromeMetrics::standard().caption_font;
    let medium = FONT_WEIGHT_MEDIUM.0 as u16;
    for label in header_labels {
        let text = mounted.attributed(label);
        let span = text.spans.first().expect("column header span");
        assert_eq!(
            span.style.font_size, caption,
            "header {label:?} uses the caption token size"
        );
        assert_eq!(
            span.style.font_weight, medium,
            "header {label:?} uses the medium token weight"
        );
    }
    for label in [
        t("history.application.peak_cpu"),
        t("history.application.peak_memory"),
        t("history.application.peak_processes"),
    ] {
        assert_eq!(
            mounted.attributed(label).align,
            TextAlign::Right,
            "numeric header {label:?} aligns with its values"
        );
    }
    for label in [t("common.name"), t("history.application.cpu_trend")] {
        assert_ne!(
            mounted.attributed(label).align,
            TextAlign::Right,
            "non-numeric header {label:?} stays leading-aligned"
        );
    }

    assert_ne!(
        mounted.attributed(&application).align,
        TextAlign::Right,
        "application identity stays leading-aligned"
    );
    let application_id = mounted.node(&application);
    let parent = *mounted
        .parents
        .get(&application_id)
        .expect("application cell row");
    let row_height = measured(&core, parent).frame.size.height.0;
    let application_width = measured(&core, application_id).frame.size.width.0;
    let mut numeric_widths = Vec::new();
    for &value in &numeric_values {
        let id = mounted.node(value);
        assert_eq!(
            mounted.parents.get(&id),
            Some(&parent),
            "numeric cell {value:?} shares the row"
        );
        let frame = measured(&core, id).frame;
        assert!(
            frame.size.height.0 <= row_height + 0.01,
            "row height {row_height} clips numeric cell {value:?}"
        );
        numeric_widths.push(frame.size.width.0);
    }
    for width in &numeric_widths {
        assert!(
            application_width > width * 1.5,
            "application width {application_width} should exceed numeric width {width}"
        );
    }
    for width in &numeric_widths[1..] {
        assert!(
            (width - numeric_widths[0]).abs() <= 1.5,
            "numeric columns share a flex weight: {numeric_widths:?}"
        );
    }

    let header_parent = *mounted
        .parents
        .get(&mounted.node(header_labels[0]))
        .expect("header row");
    let header_height = measured(&core, header_parent).frame.size.height.0;
    for label in header_labels {
        let frame = measured(&core, mounted.node(label)).frame;
        assert!(
            frame.size.height.0 <= header_height + 0.01,
            "header row height {header_height} clips {label:?}"
        );
    }
}

#[test]
fn cell_mode_history_preserves_equal_columns_and_fixed_row_height() {
    let (core, mounted) = mount(Root::of::<CellHistoryFixture>());
    let fixture = history();
    let row = &fixture.rows[0];
    let application = application_text();
    let values = [
        application.as_str(),
        row.peak_cpu.as_str(),
        row.peak_memory.as_str(),
        row.peak_processes.as_str(),
        row.trend.as_str(),
    ];
    let first_id = mounted.node(values[0]);
    let parent = *mounted.parents.get(&first_id).expect("cell row");
    let row_height = measured(&core, parent).frame.size.height.0;
    assert!(
        (row_height - CELL_HEIGHT).abs() < 0.01,
        "cell-mode row keeps its configured height: {row_height}"
    );
    let mut widths = Vec::new();
    for (index, &value) in values.iter().enumerate() {
        let id = mounted.node(value);
        assert_eq!(
            mounted.parents.get(&id),
            Some(&parent),
            "cell column {index} shares the row"
        );
        let text = mounted.attributed(value);
        assert_ne!(
            text.align,
            TextAlign::Right,
            "cell-mode value {value:?} is not right-aligned"
        );
        assert!(
            text.spans
                .iter()
                .all(|span| !span.style.font_variant.has(FontVariant::TABULAR_NUMS)),
            "cell-mode value {value:?} keeps proportional numerals"
        );
        let frame = measured(&core, id).frame;
        assert!(
            frame.size.height.0 <= CELL_HEIGHT + 0.01,
            "cell-mode value {value:?} stays inside the row height"
        );
        widths.push(frame.size.width.0);
    }
    assert!(
        widths.iter().all(|width| (*width - widths[0]).abs() <= 1.5),
        "cell-mode columns keep equal widths: {widths:?}"
    );

    let header = mounted.attributed(t("history.application.peak_cpu"));
    assert_ne!(
        header.align,
        TextAlign::Right,
        "cell-mode header keeps its original alignment"
    );
    assert_eq!(
        header.spans.first().expect("header span").style.font_weight,
        FONT_WEIGHT_NORMAL.0 as u16,
        "cell-mode header keeps its original weight"
    );
}
