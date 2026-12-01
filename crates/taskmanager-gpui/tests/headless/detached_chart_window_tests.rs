use super::*;

fn key(device: &str, chart: &str) -> DetachedChartKey {
    DetachedChartKey::new(device, chart).expect("valid chart identity")
}

fn detach(mode: ChartWindowDetachMode) -> DetachedChartWindowCommand {
    DetachedChartWindowCommand::Detach {
        key: key("cpu", "main-graph"),
        mode,
    }
}

fn reattach() -> DetachedChartWindowCommand {
    DetachedChartWindowCommand::Reattach {
        key: key("cpu", "main-graph"),
    }
}

fn window(raw: u64) -> WindowId {
    WindowId::from(raw)
}

#[test]
fn chart_identity_rejects_empty_device_or_chart() {
    assert_eq!(
        DetachedChartKey::new("", "main-graph"),
        Err(DetachedChartKeyError::EmptyIdentity)
    );
    assert_eq!(
        DetachedChartKey::new("   ", "main-graph"),
        Err(DetachedChartKeyError::EmptyIdentity)
    );
    assert_eq!(
        DetachedChartKey::new("cpu", "\t"),
        Err(DetachedChartKeyError::EmptyIdentity)
    );

    let frozen = key("nic:0", "rx-tx");
    assert_eq!(frozen.device(), "nic:0");
    assert_eq!(frozen.chart(), "rx-tx");
}

#[test]
fn default_state_is_embedded_and_capability_is_available() {
    let state = DetachedChartWindowState::new();
    assert!(!state.is_detached());
    assert_eq!(state.detached(), None);
    assert_eq!(state.session(), None);
    assert_eq!(state.capability(), ChartWindowCapability::current());
    assert!(state.capability().is_available());
    assert_eq!(state.capability().max_windows(), 1);
    assert!(state.capability().reason().contains("available"));
}

#[test]
fn detach_modes_classify_only_outside_page_requests() {
    assert!(!ChartWindowDetachMode::Embedded.is_detached());
    assert!(ChartWindowDetachMode::SeparateWindow.is_detached());
    assert!(ChartWindowDetachMode::LayerShellSurface.is_detached());
    assert_eq!(
        ChartWindowDetachMode::default(),
        ChartWindowDetachMode::Embedded
    );
}

#[test]
fn a_bare_detach_command_never_grants_a_session() {
    let mut state = DetachedChartWindowState::new();
    for mode in [
        ChartWindowDetachMode::SeparateWindow,
        ChartWindowDetachMode::LayerShellSurface,
    ] {
        for _ in 0..2 {
            assert_eq!(
                state.apply(detach(mode)),
                Err(DetachedChartWindowError::AdapterRequired)
            );
            assert!(!state.is_detached(), "refused request must not detach");
            assert_eq!(state.detached(), None);
        }
    }
}

#[test]
fn embedded_request_is_a_reattach_and_refuses_when_no_session_exists() {
    let mut state = DetachedChartWindowState::new();
    assert_eq!(
        state.apply(detach(ChartWindowDetachMode::Embedded)),
        Err(DetachedChartWindowError::NotDetached)
    );
    assert!(!state.is_detached());
}

#[test]
fn grant_requires_a_real_window_and_records_it() {
    let mut state = DetachedChartWindowState::new();
    assert_eq!(
        state.grant(
            key("cpu", "main-graph"),
            ChartWindowDetachMode::SeparateWindow,
            window(7),
        ),
        Ok(())
    );
    let session = state.session().expect("granted session");
    assert_eq!(session.key(), &key("cpu", "main-graph"));
    assert_eq!(session.mode(), ChartWindowDetachMode::SeparateWindow);
    assert_eq!(session.window(), window(7));
    assert_eq!(
        state.detached(),
        Some((
            &key("cpu", "main-graph"),
            ChartWindowDetachMode::SeparateWindow
        ))
    );
}

#[test]
fn grant_refuses_embedded_mode_and_a_second_window() {
    let mut state = DetachedChartWindowState::new();
    assert_eq!(
        state.grant(
            key("cpu", "main-graph"),
            ChartWindowDetachMode::Embedded,
            window(1),
        ),
        Err(DetachedChartWindowError::NotDetached)
    );
    assert!(
        state
            .grant(
                key("cpu", "main-graph"),
                ChartWindowDetachMode::SeparateWindow,
                window(1),
            )
            .is_ok()
    );
    assert_eq!(
        state.grant(
            key("gpu:0", "main-graph"),
            ChartWindowDetachMode::LayerShellSurface,
            window(2),
        ),
        Err(DetachedChartWindowError::WindowLimitReached)
    );
    assert_eq!(
        state.session().map(DetachedChartSession::window),
        Some(window(1)),
        "a refused second grant must not replace the owner"
    );
}

#[test]
fn release_window_only_accepts_the_owning_window() {
    let mut state = DetachedChartWindowState::new();
    state
        .grant(
            key("cpu", "main-graph"),
            ChartWindowDetachMode::SeparateWindow,
            window(3),
        )
        .expect("grant");
    assert_eq!(
        state.release_window(window(4)),
        Err(DetachedChartWindowError::ForeignWindow)
    );
    assert!(state.is_detached(), "a foreign close must not reattach");
    assert_eq!(
        state.release_window(window(3)),
        Ok(ChartWindowDetachMode::Embedded)
    );
    assert!(!state.is_detached());
    assert_eq!(
        state.release_window(window(3)),
        Err(DetachedChartWindowError::NotDetached)
    );
}

#[test]
fn reattach_without_matching_session_is_a_typed_refusal() {
    let mut state = DetachedChartWindowState::new();
    assert_eq!(
        state.apply(reattach()),
        Err(DetachedChartWindowError::NotDetached)
    );
    let other = DetachedChartWindowCommand::Reattach {
        key: key("gpu:0", "main-graph"),
    };
    assert_eq!(
        state.apply(other),
        Err(DetachedChartWindowError::NotDetached)
    );
}

#[test]
fn granted_session_reattaches_only_for_its_frozen_chart() {
    let mut state = DetachedChartWindowState::new();
    state
        .grant(
            key("cpu", "main-graph"),
            ChartWindowDetachMode::SeparateWindow,
            window(5),
        )
        .expect("grant");
    assert!(state.is_detached());
    assert_eq!(
        state.apply(DetachedChartWindowCommand::Detach {
            key: key("cpu", "main-graph"),
            mode: ChartWindowDetachMode::LayerShellSurface,
        }),
        Ok(ChartWindowDetachMode::Embedded)
    );
    assert!(!state.is_detached());

    let other = DetachedChartWindowCommand::Reattach {
        key: key("cpu", "per-core"),
    };
    assert_eq!(
        state.apply(other),
        Err(DetachedChartWindowError::NotDetached)
    );

    assert_eq!(
        state.apply(reattach()),
        Err(DetachedChartWindowError::NotDetached)
    );
}

#[test]
fn granted_session_rejects_a_second_detach_for_a_different_chart() {
    let mut state = DetachedChartWindowState::new();
    state
        .grant(
            key("cpu", "main-graph"),
            ChartWindowDetachMode::SeparateWindow,
            window(6),
        )
        .expect("grant");
    assert_eq!(
        state.apply(DetachedChartWindowCommand::Detach {
            key: key("gpu:0", "main-graph"),
            mode: ChartWindowDetachMode::LayerShellSurface,
        }),
        Err(DetachedChartWindowError::NotDetached)
    );
    assert_eq!(
        state.session().map(DetachedChartSession::window),
        Some(window(6))
    );
    assert_eq!(state.apply(reattach()), Ok(ChartWindowDetachMode::Embedded));
    assert!(!state.is_detached());
    assert_eq!(
        state.apply(reattach()),
        Err(DetachedChartWindowError::NotDetached)
    );
}

#[test]
fn command_errors_are_observable_and_human_readable() {
    assert_eq!(
        DetachedChartWindowError::CapabilityUnavailable.to_string(),
        "detached chart windows are unavailable on this host"
    );
    assert_eq!(
        DetachedChartWindowError::AdapterRequired.to_string(),
        "detaching a chart requires the window adapter"
    );
    assert_eq!(
        DetachedChartWindowError::ForeignWindow.to_string(),
        "that window does not own the detached chart"
    );
    assert_eq!(
        DetachedChartKeyError::EmptyIdentity.to_string(),
        "chart identity cannot be empty"
    );
}
