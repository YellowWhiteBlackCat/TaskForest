//! test-intent: behavior
use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId};
use taskforest_core::core::services::ServiceLogLevel;
use taskmanager_application::i18n::t;
use taskmanager_application::{AppAction, AppPage};
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, FONT_WEIGHT_NORMAL};

use super::{ServiceLogLayout, desktop_service_inspector, service_log_controls};
use crate::bridge::{ServiceDetailsView, ServiceLogAction, ServiceLogLine, Session};

fn report() -> ServiceDetailsView {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    session.open_service_details();
    let mut view = session.view_model().service_details.expect("fixture logs");
    view.logs
        .controls
        .iter_mut()
        .find(|item| item.action == ServiceLogAction::Follow)
        .expect("shared Follow")
        .enabled = false;
    view.logs.rows.push(ServiceLogLine {
        level: ServiceLogLevel::Error,
        text: "[Error] selected-unit sample".to_owned(),
    });
    view
}

#[component]
fn DesktopLogFixture() -> impl IntoElement {
    let model = report();
    let frozen = model.lease.clone();
    let response = signal(String::new());
    view()
        .child(desktop_service_inspector(
            computed(move || Some(model.clone())),
            move |lease, action| {
                assert_eq!(lease, frozen);
                response.set(format!("dispatch:{}", action.key()));
            },
        ))
        .child(text(move || response.get()))
}

#[component]
fn CellLogFixture() -> impl IntoElement {
    let model = report();
    let frozen = model.lease.clone();
    let response = signal(String::new());
    view()
        .child(service_log_controls(
            computed(move || Some(model.clone())),
            ServiceLogLayout::Cells {
                available_columns: Rc::new(|| 16),
                row_height: px(15.0),
            },
            move |lease, action| {
                assert_eq!(lease, frozen);
                response.set(format!("dispatch:{}", action.key()));
            },
        ))
        .child(text(move || response.get()))
}

#[derive(Default)]
struct Seen {
    ids: HashMap<String, NodeId>,
    text: HashMap<NodeId, String>,
    weights: HashMap<NodeId, u16>,
}

impl Seen {
    fn collect(&mut self, core: &mut Core<ApproxTextEngine>) {
        for _ in 0..3 {
            let Some(batch) = core.commit() else {
                break;
            };
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props } => {
                        if let Some(name) = props.test_id {
                            self.ids.insert(name.to_string(), id);
                        }
                    }
                    MountItem::Text { id, text, .. } => {
                        if let Some(span) = text.spans.first() {
                            self.weights.insert(id, span.style.font_weight);
                        }
                        self.text.insert(id, text.text.clone());
                    }
                    _ => {}
                }
            }
        }
    }

    fn includes(&self, text: &str) -> bool {
        self.text.values().any(|line| line.contains(text))
    }

    fn weight_of(&self, text: &str) -> Option<u16> {
        self.text
            .iter()
            .find(|(_, line)| line.as_str() == text)
            .and_then(|(id, _)| self.weights.get(id).copied())
    }
}

#[test]
fn actual_service_inspector_layouts_share_the_frozen_controls_and_labels() {
    for (root, cells) in [
        (Root::of::<DesktopLogFixture>(), false),
        (Root::of::<CellLogFixture>(), true),
    ] {
        let mut core = Core::new(ApproxTextEngine, size(px(640.0), px(700.0)));
        core.set_components(nsh_base::registry());
        core.mount_root(&root);
        let mut seen = Seen::default();
        seen.collect(&mut core);
        assert_eq!(seen.ids.contains_key("nsh-service-details"), !cells);
        assert!(
            !seen.ids.contains_key("nsh-service-log-c"),
            "demo does not offer clipboard"
        );
        assert!(
            !seen.ids.contains_key("nsh-service-log-e"),
            "no export runtime"
        );
        for action in ["f5", "f", "p", "t", "l"] {
            assert!(
                seen.ids.contains_key(&format!("nsh-service-log-{action}")),
                "{action} at narrow size"
            );
        }
        if cells {
            assert!(seen.text.values().any(|line| line == "F5"));
        } else {
            assert!(seen.includes(t("svc.logs_read_only")));
            assert!(seen.includes(t("svc.logs_source_snapshot")));
            assert!(seen.includes("selected-unit sample"));
            let header = FONT_WEIGHT_HEADER.0 as u16;
            let body = FONT_WEIGHT_NORMAL.0 as u16;
            assert_ne!(header, body);
            assert_eq!(seen.weight_of(t("svc.lifecycle")), Some(header));
            assert_eq!(seen.weight_of(t("svc.dependencies")), Some(header));
            assert_eq!(seen.weight_of(t("svc.logs")), Some(header));
            let fixture = report();
            let (fact_label, fact_value) = &fixture.sections[0].facts[0];
            assert_eq!(seen.weight_of(fact_label), Some(body));
            assert_eq!(seen.weight_of(fact_value), Some(body));
        }
        let denied = seen.ids["nsh-service-log-f"];
        core.component_event(denied, EventKind::Press, &EventPayload::None);
        seen.collect(&mut core);
        assert!(!seen.includes("dispatch:f"));
        let refresh = seen.ids["nsh-service-log-f5"];
        assert!(core.component_event(refresh, EventKind::Press, &EventPayload::None));
        seen.collect(&mut core);
        assert!(seen.includes("dispatch:f5"));
    }
}
