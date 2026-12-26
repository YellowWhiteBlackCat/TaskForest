// test-intent: behavior
use std::sync::{Arc, Mutex};

use super::{GlobalAction, GlobalPanel, RunTaskAvailability, Session};
use crate::bridge::{PageKind, section_token};
use taskforest_contract::{
    CapabilityDescriptor, CapabilityId, CapabilitySnapshot, CapabilityStatus, EventEnvelope,
    EventPort, EventPortError, RequestEnvelope, RequestPort, SubmissionError,
};
use taskforest_core::core::identity::ProviderId;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_application::{
    AppPage, CommandLaunchRequest, IntegrationFacets, PlatformClient, PlatformEvent,
    PlatformFacets, PlatformHandle, ShellUiActionState,
};
use taskmanager_shell::fixture::demo_app;

#[test]
fn global_documents_keep_the_single_owner_and_respect_confirmation() {
    let mut session = Session::demo();
    session.global_action(GlobalAction::Settings);
    assert!(session.view_model().settings.is_some());
    session.global_action(GlobalAction::Help);
    assert!(session.view_model().settings.is_none());
    assert_eq!(session.view_model().global_panel(), Some(GlobalPanel::Help));
    session.global_action(GlobalAction::Page(AppPage::Services));
    assert!(!session.view_model().has_panel());
    assert_eq!(session.view_model().page, PageKind::Services);

    session.global_action(GlobalAction::Page(AppPage::Applications));
    session.focus_demo_leaf(4201);
    session.request_end_task();
    let pending = session.shell.pending_end().expect("review").clone();
    for action in [
        GlobalAction::Help,
        GlobalAction::About,
        GlobalAction::SystemInformation,
        GlobalAction::Page(AppPage::Users),
        GlobalAction::SavedViews,
        GlobalAction::Close,
    ] {
        assert!(!session.view_model().shortcut_allowed(action));
        session.global_action(action);
    }
    assert_eq!(session.shell.pending_end(), Some(&pending));
    assert_eq!(session.view_model().page, PageKind::Applications);
    assert!(session.view_model().global_panel().is_none());
}

#[test]
fn surface_entries_are_desktop_global_routes_only() {
    use crate::ui::global::{GlobalHost, shortcuts};

    let mut session = Session::demo();
    assert!(
        session
            .view_model()
            .shortcut_allowed(GlobalAction::Containers)
    );
    assert!(session.view_model().shortcut_allowed(GlobalAction::Health));
    session.global_action(GlobalAction::Containers);
    assert!(session.view_model().containers.is_some());
    session.close_containers();
    session.global_action(GlobalAction::Health);
    assert!(session.view_model().health.is_some());
    session.close_health();

    let desktop = shortcuts(GlobalHost::Desktop);
    assert!(
        desktop
            .iter()
            .any(|key| { key.stroke == "alt+9" && key.action == GlobalAction::Containers })
    );
    assert!(
        desktop
            .iter()
            .any(|key| { key.stroke == "alt+0" && key.action == GlobalAction::Health })
    );
    let terminal = shortcuts(GlobalHost::Terminal);
    assert!(!terminal.iter().any(|key| key.stroke == "alt+9"));
    assert!(!terminal.iter().any(|key| key.stroke == "alt+0"));
}

#[test]
fn saved_views_has_a_direct_desktop_route_on_process_and_system_pages() {
    let mut session = Session::demo();
    assert_eq!(session.view_model().page, PageKind::Applications);
    assert!(
        session
            .view_model()
            .shortcut_allowed(GlobalAction::SavedViews)
    );
    session.global_action(GlobalAction::SavedViews);
    assert!(session.view_model().saved_views.is_some());

    session.close_saved_views();
    session.global_action(GlobalAction::Page(AppPage::Services));
    assert!(
        !session
            .view_model()
            .shortcut_allowed(GlobalAction::SavedViews)
    );
    session.global_action(GlobalAction::SavedViews);
    assert!(session.view_model().saved_views.is_none());

    session.global_action(GlobalAction::Page(AppPage::System));
    assert!(
        session
            .view_model()
            .shortcut_allowed(GlobalAction::SavedViews)
    );
    session.global_action(GlobalAction::SavedViews);
    assert!(session.view_model().saved_views.is_some());
}

#[test]
fn about_system_information_and_unavailable_launch_use_actual_owner_seams() {
    let mut session = Session::demo();
    session.global_action(GlobalAction::Help);
    session.global_action(GlobalAction::About);
    assert_eq!(
        session.view_model().global_panel(),
        Some(GlobalPanel::About)
    );
    assert!(!session.view_model().repository_available);
    session.global_action(GlobalAction::Repository);
    assert!(matches!(
        session.shell.shell_ui_action_state(),
        ShellUiActionState::Closed
    ));
    session.global_action(GlobalAction::SystemInformation);
    let model = session.view_model();
    assert!(!model.has_panel());
    assert_eq!(model.page, PageKind::System);
    assert_eq!(
        model.system_section,
        section_token(SystemPageSection::Hardware)
    );

    assert_eq!(model.run_task_availability, RunTaskAvailability::Demo);
    session.global_action(GlobalAction::RunTask);
    session.set_run_draft("fixture-no-execution");
    session.submit_run_command();
    let rejected = session.view_model();
    assert!(rejected.run_task_active && rejected.run_error.is_some());
    assert!(matches!(
        session.shell.shell_ui_action_state(),
        ShellUiActionState::Closed
    ));
    session.close_run_task();
    session.submit_run_command(); // stale click cannot submit from another surface
    assert!(matches!(
        session.shell.shell_ui_action_state(),
        ShellUiActionState::Closed
    ));
}

#[derive(Default)]
struct RecordingLaunch(Mutex<Vec<String>>);

impl RequestPort for RecordingLaunch {
    type Request = CommandLaunchRequest;

    fn try_submit(&self, request: RequestEnvelope<Self::Request>) -> Result<(), SubmissionError> {
        self.0
            .lock()
            .expect("fixture lane")
            .push(request.payload.command);
        Ok(())
    }
}

struct NoEvents;

impl EventPort for NoEvents {
    type Event = PlatformEvent;

    fn try_recv(&self) -> Result<Option<EventEnvelope<Self::Event>>, EventPortError> {
        Ok(None)
    }
}

#[test]
fn global_run_routes_one_explicit_draft_to_the_existing_registered_port() {
    let lane = Arc::new(RecordingLaunch::default());
    // The real provider catalog starts a new registered one-shot lane in
    // this state. This fake only records the typed request; it never executes.
    let capabilities = CapabilitySnapshot::from_descriptors([CapabilityDescriptor {
        id: CapabilityId::COMMAND_LAUNCH,
        status: CapabilityStatus::TemporarilyUnavailable,
        providers: vec![ProviderId::borrowed("fixture.command")],
        observed_at_ms: 1,
        last_success_at_ms: None,
    }]);
    let platform = PlatformClient::new(PlatformHandle::new(
        Arc::new(capabilities),
        Arc::new(NoEvents),
        PlatformFacets::default()
            .with_integration(IntegrationFacets::default().with_command_launch(lane.clone())),
    ));
    let mut session = Session::with_defaults(demo_app(), Some(platform), false, None);
    assert_eq!(
        session.view_model().run_task_availability,
        RunTaskAvailability::Available
    );
    session.set_run_draft("stale");
    session.submit_run_command();
    session.global_action(GlobalAction::RunTask);
    session.submit_run_command();
    assert!(lane.0.lock().expect("fixture lane").is_empty());

    session.set_run_draft("fixture-lane-record-only");
    session.submit_run_command();
    assert_eq!(
        lane.0.lock().expect("fixture lane").as_slice(),
        ["fixture-lane-record-only"]
    );
    assert!(!session.view_model().run_task_active);
    session.submit_run_command();
    assert_eq!(lane.0.lock().expect("fixture lane").len(), 1);
}
