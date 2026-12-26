// test-intent: behavior
use super::Session;
use crate::bridge::GlobalPanel;
use taskmanager_application::{AppAction, AppPage};

#[test]
fn replacing_a_panel_closes_its_request_session_and_releases_its_slot() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    session.select_list_row(0);
    session.open_service_details();
    assert!(session.view_model().has_panel());
    assert!(session.shell.service_log_provider_state().is_some());

    session.open_diagnostic();
    let diagnostic = session.view_model();
    assert!(diagnostic.service_details.is_none());
    assert!(session.shell.service_log_provider_state().is_none());
    assert!(diagnostic.diagnostic.is_some());
    session.open_help();
    assert!(session.diag_state.is_none());
    assert_eq!(session.view_model().global_panel(), Some(GlobalPanel::Help));
    session.dismiss_panel();
    assert!(!session.view_model().has_panel());
}

#[test]
fn properties_and_local_panels_replace_each_other_without_hidden_surfaces() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.open_properties();
    assert!(session.view_model().has_panel());
    session.open_settings();
    let settings = session.view_model();
    assert!(settings.properties.is_none());
    assert!(settings.settings.is_some());
    session.open_properties();
    let properties = session.view_model();
    assert!(properties.settings.is_none());
    assert!(properties.properties.is_some());
    session.dismiss_panel();
    assert!(!session.view_model().has_panel());
    assert!(session.shell.process_properties_target().is_none());
}

#[test]
fn stale_panel_controls_cannot_cancel_or_cover_a_pending_confirmation() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.request_end_task();
    let target = session.shell.pending_end().expect("target frozen").clone();
    assert!(!session.view_model().has_panel());
    session.open_service_details();
    session.open_diagnostic();
    session.open_properties();
    session.dismiss_panel();
    let current = session.view_model();
    assert!(!current.has_panel());
    assert!(current.overlay.is_some());
    assert!(session.diag_state.is_none());
    assert!(session.shell.service_log_provider_state().is_none());
    assert_eq!(session.shell.pending_end(), Some(&target));
    session.dismiss_overlay();
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn typed_properties_keep_the_command_separate_from_observed_history() {
    use taskmanager_application::ProcessDetailsSection;
    use taskmanager_application::i18n::{process_details_section_label, t};
    use taskmanager_shell::fixture::edit_processes;

    let mut session = Session::demo();
    edit_processes(&mut session.shell, |rows| {
        for item in rows.as_mut().expect("demo process list") {
            item.cpu_history = vec![0.0, f32::NAN, 10.0];
            item.cmdline = format!("worker\n{} --demo", t("prop.insights"));
        }
    });
    session.focus_demo_leaf(4201);
    session.open_properties();
    let doc = session.view_model().properties.expect("typed details");
    let overview = doc.section(ProcessDetailsSection::Overview);
    let command = doc.section(ProcessDetailsSection::Command);
    assert!(overview.contains(t("proc.pid")));
    assert!(!overview.contains("--demo"));
    assert!(command.contains(t("prop.command_line")));
    assert!(command.contains("--demo"));
    assert!(!command.contains("worker\n"));
    assert!(
        doc.section(ProcessDetailsSection::Performance)
            .contains("▁ █")
    );
    assert!(
        !doc.section(ProcessDetailsSection::Insights)
            .contains("--demo")
    );
    let text = doc.text();
    for section in ProcessDetailsSection::ALL {
        assert!(text.contains(process_details_section_label(section)));
        assert!(text.contains(doc.section(section)));
    }
}

#[test]
fn reused_pid_releases_properties_instead_of_blocking_invisible_input() {
    use taskforest_core::core::metrics::ScalarObservation;
    use taskmanager_shell::fixture::edit_processes;

    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.open_properties();
    let target = session
        .shell
        .process_properties_target()
        .expect("frozen process")
        .clone();
    let new_token = target
        .live_key()
        .expect("real token")
        .start_token()
        .wrapping_add(1)
        .max(1);
    edit_processes(&mut session.shell, |rows| {
        let process = rows
            .as_mut()
            .expect("demo process list")
            .iter_mut()
            .find(|item| item.pid == target.pid)
            .expect("same PID");
        let mut observations = *process.scalar_observations();
        observations.start_token = ScalarObservation::available(new_token, 2);
        process.apply_scalar_observations(observations);
    });
    session.drain();
    assert!(session.shell.process_properties_target().is_none());
    assert!(session.shell.interaction_surface().is_none());
    assert!(!session.view_model().has_panel());
}
