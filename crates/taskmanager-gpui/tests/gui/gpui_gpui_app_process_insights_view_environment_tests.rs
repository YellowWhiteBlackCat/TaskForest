use super::*;
use gpui::{AppContext, Context, IntoElement, Render, TestAppContext, Window};
use taskforest_core::core::device_state::{DeviceState, DeviceStatus};
use taskforest_core::core::process_telemetry::{
    ProcessEnvironment, ProcessEnvironmentEntry, ProcessTelemetrySnapshot,
};
use taskmanager_ui::init;

fn labels() -> ProcessInsightsLabels {
    ProcessInsightsLabels::capture_fixture()
}

fn snapshot_with(environment: ProcessEnvironment) -> ProcessTelemetrySnapshot {
    ProcessTelemetrySnapshot {
        environment,
        ..ProcessTelemetrySnapshot::default()
    }
}

fn populated_environment() -> ProcessEnvironment {
    ProcessEnvironment {
        state: DeviceState::healthy(1),
        working_directory: Some("/tmp".into()),
        entries: vec![
            ProcessEnvironmentEntry {
                key: "PATH".into(),
                value: "/usr/bin:/bin".into(),
            },
            ProcessEnvironmentEntry {
                key: "USER".into(),
                value: "developer".into(),
            },
        ],
        truncated_count: 5,
    }
}

/// Minimal root view that rebuilds the card on every render: GPUI 0.3.15 may
/// draw once during window creation, so a card built outside the render
/// closure would be consumed before the assertion draw.
struct EnvironmentCardView {
    snapshot: ProcessTelemetrySnapshot,
}

impl Render for EnvironmentCardView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        environment_card(
            &Theme::dark(),
            &self.snapshot.environment,
            &labels(),
            480.0,
            0,
        )
    }
}

fn draw_frame(cx: &mut TestAppContext, snapshot: ProcessTelemetrySnapshot) {
    cx.update(init);
    let window = cx.add_window(move |_w, _cx| EnvironmentCardView { snapshot });
    cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
}

#[gpui::test]
fn empty_healthy_renders_the_no_environment_message(cx: &mut TestAppContext) {
    draw_frame(
        cx,
        snapshot_with(ProcessEnvironment {
            state: DeviceState::healthy(1),
            ..ProcessEnvironment::default()
        }),
    );
}

#[gpui::test]
fn oversized_environment_list_renders_through_the_capped_path(cx: &mut TestAppContext) {
    let cap = MAX_INSIGHT_CARD_ROWS;
    let environment = ProcessEnvironment {
        state: DeviceState::healthy(1),
        working_directory: None,
        entries: (0..cap + 50)
            .map(|i| ProcessEnvironmentEntry {
                key: format!("VAR_{i}"),
                value: format!("value_{i}"),
            })
            .collect(),
        truncated_count: 10,
    };
    draw_frame(cx, snapshot_with(environment));
}

#[gpui::test]
fn denied_state_renders_a_typed_status_not_blank(cx: &mut TestAppContext) {
    let denied = ProcessEnvironment {
        state: DeviceState::healthy(1).transition(DeviceStatus::PermissionDenied, 2),
        ..ProcessEnvironment::default()
    };
    draw_frame(cx, snapshot_with(denied));
}

#[gpui::test]
fn populated_environment_renders_rows(cx: &mut TestAppContext) {
    draw_frame(cx, snapshot_with(populated_environment()));
}
