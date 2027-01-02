// test-intent: behavior
//! Mounted geometry and text-integrity assertions for the shared NSH panels
//! brought into line with the fact-row, single-line and card-elevation
//! contracts: Health, Containers, Service Details, Alerts/Events, Leaderboard,
//! Snapshot Diff, Saved Views, and the confirmation/toast surfaces.

use std::collections::HashMap;
use std::sync::Arc;

use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, MountItem, NodeId, ViewStyle};
use taskforest_core::core::process::{LeaderboardMetric, LeaderboardMovement};
use taskforest_core::core::snapshot_diff::SnapshotProcessDeltaKind;
use taskmanager_application::i18n::t;
use taskmanager_application::{AppAction, AppPage};
use taskmanager_shell::presentation::{LeaderboardRowText, SnapshotDiffProcessRow};
use zhuge_ui_tokens::StatusKind;

use crate::bridge::{
    ContainerRow, ContainerSurface, EventCenterDocument, LeaderboardEvolutionView, Session,
    SnapshotDiffView, SystemGroup, SystemRow, SystemTone,
};
use crate::theme_binding::tokens;
use crate::ui::ChromeMetrics;
use crate::ui::events::{EventLayout, event_center};
use crate::ui::leaderboard::leaderboard_panel;
use crate::ui::primitives::{FACT_ROW_HEIGHT, FACT_ROW_TEST_ID};
use crate::ui::saved_views::{SavedViewsLayout, saved_views};
use crate::ui::service_inspector::desktop_service_inspector;
use crate::ui::snapshot_diff::snapshot_diff_panel;
use crate::ui::system::{containers_panel, health_panel};
use crate::ui::toast::{ToastReceipt, toast};

#[derive(Default)]
struct Mounted {
    ids: HashMap<String, NodeId>,
    rows: Vec<NodeId>,
    styles: HashMap<NodeId, ViewStyle>,
    texts: Vec<String>,
}

impl Mounted {
    fn collect(&mut self, core: &mut Core<ApproxTextEngine>) {
        for _ in 0..8 {
            let Some(batch) = core.commit() else {
                break;
            };
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props } => {
                        if let Some(name) = &props.test_id {
                            if &**name == FACT_ROW_TEST_ID {
                                if !self.rows.contains(&id) {
                                    self.rows.push(id);
                                }
                            } else {
                                self.ids.insert(name.to_string(), id);
                            }
                        }
                    }
                    MountItem::ViewStyle { id, style } => {
                        self.styles.insert(id, *style);
                    }
                    MountItem::Text { text, .. } => self.texts.push(text.text.clone()),
                    _ => {}
                }
            }
        }
    }

    fn id(&self, name: &str) -> NodeId {
        *self
            .ids
            .get(name)
            .unwrap_or_else(|| panic!("{name} did not mount"))
    }

    fn includes(&self, needle: &str) -> bool {
        self.texts.iter().any(|text| text.contains(needle))
    }

    fn fact_heights(&self, core: &Core<ApproxTextEngine>) -> Vec<f32> {
        self.rows
            .iter()
            .map(|id| {
                core.measure(*id)
                    .map(|m| m.frame.size.height.0)
                    .unwrap_or_else(|| panic!("fact row was not measured"))
            })
            .collect()
    }
}

fn mount(root: Root) -> (Core<ApproxTextEngine>, Mounted) {
    let mut core = Core::new(ApproxTextEngine, size(px(1_200.0), px(800.0)));
    core.set_components(nsh_base::registry());
    core.set_tokens(tokens());
    core.mount_root(&root.tokens(tokens()));
    let mut mounted = Mounted::default();
    mounted.collect(&mut core);
    (core, mounted)
}

fn health_groups() -> Vec<SystemGroup> {
    vec![SystemGroup {
        title: Some("Filesystems".into()),
        rows: vec![
            SystemRow::Fact {
                label: "Root /".into(),
                value: "82%".into(),
                tone: SystemTone::Normal,
            },
            SystemRow::Fact {
                label: "Package".into(),
                value: "54 °C".into(),
                tone: SystemTone::Warning,
            },
        ],
        metric: None,
    }]
}

#[component]
fn HealthFixture() -> impl IntoElement {
    view().w_full().child(health_panel(computed(health_groups)))
}

#[component]
fn ContainersFixture() -> impl IntoElement {
    view().w_full().child(containers_panel(computed(|| {
        Some(ContainerSurface {
            state: "2 running".into(),
            rows: vec![
                ContainerRow {
                    key: "demo:one".into(),
                    name: "telemetry-main".into(),
                    runtime: Some("docker".into()),
                    cpu: "3.4%".into(),
                    memory: "256 MiB".into(),
                    processes: Some(4),
                    quota: "cpu.max 200000/100000".into(),
                },
                ContainerRow {
                    key: "demo:two".into(),
                    name: "cache-worker".into(),
                    runtime: Some("podman".into()),
                    cpu: "1.2%".into(),
                    memory: "128 MiB".into(),
                    processes: Some(2),
                    quota: "no quota".into(),
                },
            ],
        })
    })))
}

#[component]
fn ServiceDetailsFixture() -> impl IntoElement {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    session.open_service_details();
    let model = session
        .view_model()
        .service_details
        .expect("demo service details");
    desktop_service_inspector(computed(move || Some(model.clone())), |_, _| {})
}

#[component]
fn LeaderboardFixture() -> impl IntoElement {
    let view = Arc::new(LeaderboardEvolutionView {
        empty: false,
        metric: LeaderboardMetric::Cpu,
        position: "1 / 2".into(),
        summary: "Top movers".into(),
        rows: vec![
            LeaderboardRowText {
                movement: "↑ Rose".into(),
                movement_kind: LeaderboardMovement::Rose,
                rank: "#1 of 347".into(),
                identity: "code-indexer".into(),
                detail: "6 threads · 512 MiB".into(),
                metric_value: "128.4%".into(),
                bar_fraction: 0.85,
            },
            LeaderboardRowText {
                movement: "↓ Fell dramatically".into(),
                movement_kind: LeaderboardMovement::Fell,
                rank: "#12 of 347".into(),
                identity: "telemetry-main".into(),
                detail: "12 threads · 1.2 GiB".into(),
                metric_value: "7.9%".into(),
                bar_fraction: 0.08,
            },
        ],
        can_previous: true,
        can_next: true,
        playing: false,
    });
    leaderboard_panel(computed(move || Arc::clone(&view)), |_| {})
}

#[component]
fn SnapshotDiffFixture() -> impl IntoElement {
    let view = Arc::new(SnapshotDiffView {
        empty: false,
        base_label: "T+00:00".into(),
        target_label: "T+00:05".into(),
        can_step_base_previous: true,
        can_step_base_next: true,
        can_step_target_previous: true,
        can_step_target_next: true,
        can_swap: true,
        can_export_trace: true,
        trace_export_notice: None,
        can_export_diff: true,
        diff_export_notice: None,
        process_summary: "1 added".into(),
        service_summary: "Services".into(),
        group_summary: "CPU Observed / Observed".into(),
        resources: Vec::new(),
        services: Vec::new(),
        processes: vec![SnapshotDiffProcessRow {
            kind: SnapshotProcessDeltaKind::Added,
            movement: "+ Added".into(),
            identity: "code-indexer".into(),
            detail: "42.0% CPU".into(),
        }],
    });
    snapshot_diff_panel(computed(move || Arc::clone(&view)), |_| {})
}

fn event_doc() -> Arc<EventCenterDocument> {
    let mut session = Session::demo();
    session.open_alert_events();
    let mut doc = (*session
        .view_model()
        .event_center
        .expect("demo event center"))
    .clone();
    doc.changed = true;
    Arc::new(doc)
}

#[component]
fn EventsFixture() -> impl IntoElement {
    let doc = event_doc();
    event_center(
        computed(move || Some(Arc::clone(&doc))),
        EventLayout::Points(computed(ChromeMetrics::standard)),
        |_| {},
    )
}

#[component]
fn SavedViewsFixture() -> impl IntoElement {
    let mut session = Session::demo();
    session.open_saved_views();
    let doc = session.view_model().saved_views;
    saved_views(
        computed(move || doc.clone()),
        SavedViewsLayout::Points,
        |_| {},
    )
}

#[component]
fn ToastFixture() -> impl IntoElement {
    toast(
        computed(ChromeMetrics::standard),
        computed(|| {
            Some(ToastReceipt {
                text: "Window capture queued".into(),
                severity: StatusKind::Info,
            })
        }),
        || {},
    )
}

#[test]
fn health_and_containers_facts_mount_on_fixed_22pt_rows() {
    let (core, mounted) = mount(Root::of::<HealthFixture>());
    assert_eq!(mounted.rows.len(), 2, "two typed health facts mount");
    for height in mounted.fact_heights(&core) {
        assert!(
            (height - FACT_ROW_HEIGHT).abs() < 0.5,
            "health fact row spends {height}pt, expected {FACT_ROW_HEIGHT}pt"
        );
    }
    assert!(mounted.includes("Root /") && mounted.includes("82%"));
    assert!(mounted.includes("Package") && mounted.includes("54 °C"));

    let (core, mounted) = mount(Root::of::<ContainersFixture>());
    assert_eq!(mounted.rows.len(), 2, "two typed container rows mount");
    for height in mounted.fact_heights(&core) {
        assert!(
            (height - FACT_ROW_HEIGHT).abs() < 0.5,
            "container fact row spends {height}pt, expected {FACT_ROW_HEIGHT}pt"
        );
    }
    for text in [
        "telemetry-main",
        "docker",
        "3.4%",
        "256 MiB",
        "cpu.max 200000/100000",
        "cache-worker",
        "podman",
    ] {
        assert!(mounted.includes(text), "container text {text:?} is intact");
    }
}

#[test]
fn service_details_card_carries_owner_shadow_and_fixed_fact_rows() {
    let (core, mounted) = mount(Root::of::<ServiceDetailsFixture>());
    let card = mounted.styles[&mounted.id("nsh-service-details")].clone();
    let effects = card.effects.as_ref().expect("surface_card shadow layers");
    assert_eq!(
        effects
            .box_shadows
            .iter()
            .filter(|shadow| !shadow.inset)
            .count(),
        2,
        "the service inspector binds the owner's two-layer card shadow"
    );
    assert!(!mounted.rows.is_empty(), "the inspector mounts fact rows");
    for height in mounted.fact_heights(&core) {
        assert!(
            (height - FACT_ROW_HEIGHT).abs() < 0.5,
            "service fact row spends {height}pt, expected {FACT_ROW_HEIGHT}pt"
        );
    }
    assert!(mounted.includes(t("svc.logs_read_only")));
    assert!(mounted.includes(t("svc.lifecycle")));
}

#[test]
fn leaderboard_and_snapshot_diff_keep_long_values_inside_22pt_rows() {
    let (core, mounted) = mount(Root::of::<LeaderboardFixture>());
    assert_eq!(mounted.rows.len(), 2, "two leaderboard rows mount");
    for height in mounted.fact_heights(&core) {
        assert!(
            (height - FACT_ROW_HEIGHT).abs() < 0.5,
            "leaderboard row spends {height}pt, expected {FACT_ROW_HEIGHT}pt"
        );
    }
    for text in [
        "↑ Rose",
        "#1 of 347",
        "↓ Fell dramatically",
        "#12 of 347",
        "128.4%",
    ] {
        assert!(
            mounted.includes(text),
            "leaderboard text {text:?} is intact"
        );
    }

    let (core, mounted) = mount(Root::of::<SnapshotDiffFixture>());
    assert_eq!(mounted.rows.len(), 1, "one process delta row mounts");
    for height in mounted.fact_heights(&core) {
        assert!(
            (height - FACT_ROW_HEIGHT).abs() < 0.5,
            "snapshot diff row spends {height}pt, expected {FACT_ROW_HEIGHT}pt"
        );
    }
    assert!(mounted.includes("+ Added") && mounted.includes("code-indexer"));
}

#[test]
fn event_controls_filters_actions_and_notice_share_one_line() {
    let (core, mounted) = mount(Root::of::<EventsFixture>());
    let y = |id: &str| core.measure(mounted.id(id)).map(|m| m.page.y.0);
    let filter = y("nsh-events-filter-all").expect("filter button measured");
    let mark_read = y("nsh-events-mark-read").expect("mark-read button measured");
    let clear = y("nsh-events-clear").expect("clear button measured");
    let changed = y("nsh-events-changed").expect("changed notice measured");
    let ys = [filter, mark_read, clear, changed];
    let spread = ys.into_iter().max_by(f32::total_cmp).unwrap_or(0.0)
        - ys.into_iter().min_by(f32::total_cmp).unwrap_or(0.0);
    // Same baseline within a line box: no second control or notice row.
    assert!(spread < 12.0, "event controls occupy {spread}pt vertically");
    assert!(!mounted.rows.is_empty(), "alert rows mount as fact rows");
    for height in mounted.fact_heights(&core) {
        assert!(
            (height - FACT_ROW_HEIGHT).abs() < 0.5,
            "alert fact row spends {height}pt, expected {FACT_ROW_HEIGHT}pt"
        );
    }
    assert!(mounted.includes(t("events.cleared")));
}

#[test]
fn saved_views_and_toast_bind_the_shared_card_elevation() {
    let (_core, mounted) = mount(Root::of::<SavedViewsFixture>());
    let save = core_shadow_count(&mounted, "nsh-saved-views-save");
    assert_eq!(save, 0, "action controls stay flat");
    assert!(mounted.includes(t("saved_views.help")));

    let (_core, mounted) = mount(Root::of::<ToastFixture>());
    let shadows = core_shadow_count(&mounted, "nsh-toast-card");
    assert_eq!(
        shadows, 2,
        "the toast binds the owner's two-layer card shadow, not shadow_lg"
    );
    assert!(mounted.includes("Window capture queued"));
}

fn core_shadow_count(mounted: &Mounted, id: &str) -> usize {
    mounted
        .styles
        .get(&mounted.id(id))
        .and_then(|style| style.effects.as_ref())
        .map_or(0, |effects| {
            effects
                .box_shadows
                .iter()
                .filter(|shadow| !shadow.inset)
                .count()
        })
}
