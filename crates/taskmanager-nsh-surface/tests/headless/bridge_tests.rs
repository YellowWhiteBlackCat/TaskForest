use super::projections::sparkline;
use super::{GlobalPanel, PageKind, Session, SessionStatus};
use crate::theme_binding::{font_availability, next_font_choice};
use taskmanager_application::i18n::{Language, with_language};
use taskmanager_application::{AppAction, AppPage};
use taskmanager_shell::fixture::edit_processes;
use taskmanager_ui_contract::{COLUMN_WIDTH_MAX, PROCESS_COLUMNS};

#[test]
fn demo_session_projects_fixture_processes() {
    let session = Session::demo();
    let model = session.view_model();
    assert_eq!(model.status, SessionStatus::Demo);
    assert!(!model.rows.is_empty(), "demo fixture carries processes");
    assert!(model.total_processes.is_some());
    assert!(model.cpu_percent.is_some());
    assert!(!session.live_enabled());
}

#[test]
fn failed_session_projects_typed_failure_never_zero() {
    let session = Session::failed("composition unavailable".to_owned());
    let model = session.view_model();
    assert_eq!(model.status, SessionStatus::Failed);
    assert_eq!(model.error.as_deref(), Some("composition unavailable"));
    assert_eq!(model.cpu_percent, None);
    assert_eq!(model.total_processes, None);
    assert!(!session.live_enabled());
}

#[test]
fn demo_rows_carry_typed_scalars_or_honest_absence() {
    let model = Session::focused_flat_demo().view_model();
    for row in &model.rows {
        assert!(row.pid > 0);
        assert!(!row.name.is_empty());
    }
}

#[test]
fn demo_session_projects_service_startup_and_session_pages() {
    let model = Session::demo().view_model();
    assert!(!model.services.is_empty(), "demo fixture carries services");
    assert!(
        !model.startup.is_empty(),
        "demo fixture carries startup rows"
    );
    assert!(!model.sessions.is_empty(), "demo fixture carries sessions");
    for row in &model.services {
        assert!(!row.title.is_empty());
        assert!(row.service_status.is_some());
        assert!(!row.detail.is_empty());
    }
    for row in model.startup.iter().chain(&model.sessions) {
        assert!(!row.title.is_empty());
        assert!(row.inventory_facts.is_some());
    }
}

#[test]
fn failed_session_projects_empty_list_pages() {
    let model = Session::failed("down".to_owned()).view_model();
    assert!(model.services.is_empty());
    assert!(model.startup.is_empty());
    assert!(model.sessions.is_empty());
}

#[test]
fn sparkline_scales_to_peak_and_flattens_zero() {
    assert_eq!(sparkline(&[]), "");
    assert_eq!(sparkline(&[0.0, 0.0, 0.0]), "▁▁▁");
    assert_eq!(sparkline(&[0.0, 5.0, 10.0]), "▁▅█");
    let long = sparkline(&[1.0; 20]);
    assert_eq!(long.chars().count(), 12);
}

#[test]
fn demo_rows_carry_sparkline_text() {
    let mut session = Session::focused_flat_demo();
    edit_processes(&mut session.shell, |rows| {
        if let Some(rows) = rows
            && let Some(first) = rows.first_mut()
        {
            first.cpu_history = vec![0.0, 5.0, 10.0];
        }
    });
    let model = session.view_model();
    assert_eq!(model.rows[0].spark, "▁▅█");
}

#[test]
fn demo_selected_row_projects_detail_panel() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    let model = session.view_model();
    let detail = model.selected_detail.expect("first row is selectable");
    assert!(detail.contains("PID"));
    assert!(model.selected_pid.is_some());
    assert!(model.selected_summary.is_some());
}

#[test]
fn demo_timeline_sparklines_are_nonempty() {
    let model = Session::demo().view_model();
    assert!(!model.cpu_spark.is_empty());
    assert!(!model.mem_spark.is_empty());
}

#[test]
fn demo_timeline_series_feed_the_performance_canvases() {
    let model = Session::demo().view_model();
    assert!(!model.cpu_series.is_empty());
    assert!(!model.mem_series.is_empty());
    assert_eq!(model.cpu_series.len(), model.mem_series.len());
}

#[test]
fn arrow_down_moves_the_shell_selection() {
    let mut session = Session::focused_flat_demo();
    session.select_row(0);
    let first = session.view_model().selected_pid;
    session.handle_key("ArrowDown", false, false, false, false);
    let moved = session.view_model().selected_pid;
    assert!(first.is_some());
    assert_ne!(first, moved);
}

#[test]
fn ctrl_f_opens_shell_search_and_chars_extend_the_query() {
    let mut session = Session::demo();
    session.handle_key("f", true, false, false, false);
    assert!(session.shell.search_active());
    session.handle_key("z", false, false, false, false);
    assert!(session.shell.query.contains('z'));
    session.handle_key("Escape", false, false, false, false);
    assert!(!session.shell.search_active());
}

#[test]
fn alt_digit_selects_shared_pages() {
    let mut session = Session::demo();
    session.handle_key("1", false, true, false, false);
    assert_eq!(session.shell.page(), AppPage::Performance);
}

#[test]
fn set_search_opens_and_replaces_the_applications_query() {
    let mut session = Session::demo();
    session.set_search("zed");
    assert!(session.shell.search_active());
    assert_eq!(session.shell.query, "zed");
    assert_eq!(session.view_model().search_query, "zed");
    session.set_search("");
    assert_eq!(session.shell.query, "");
}

#[test]
fn set_search_on_services_page_edits_the_services_slot() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    session.set_search("pipewire");
    assert_eq!(session.shell.services_query, "pipewire");
    assert_eq!(session.shell.query, "");
}

#[test]
fn demo_session_has_no_overlay_until_a_request_arms_one() {
    let mut session = Session::demo();
    session.select_row(0);
    assert!(session.view_model().overlay.is_none());
    session.confirm_overlay();
    session.dismiss_overlay();
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn end_task_request_arms_overlay_and_confirm_clears_it() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.request_end_task();
    let overlay = session
        .view_model()
        .overlay
        .expect("end-task request arms the shared confirmation");
    assert!(!overlay.title.is_empty());
    assert!(!overlay.body.is_empty());
    assert!(!overlay.confirm_label.is_empty());
    session.confirm_overlay();
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn service_start_enable_disable_arm_their_own_overlay_copy() {
    use taskforest_core::core::services::ServiceAction;
    use taskmanager_application::i18n::t;

    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    assert!(
        !session.view_model().services.is_empty(),
        "demo fixture carries services"
    );
    session.select_list_row(0);
    for (action, title_key) in [
        (ServiceAction::Start, "svc.confirm_start_title"),
        (ServiceAction::Enable, "svc.confirm_enable_title"),
        (ServiceAction::Disable, "svc.confirm_disable_title"),
    ] {
        session.request_service_control(action);
        let overlay = session
            .view_model()
            .overlay
            .unwrap_or_else(|| panic!("{action:?} arms its confirmation overlay"));
        assert_eq!(
            overlay.title,
            t(title_key).to_owned(),
            "{action:?} shows its own confirmation copy, never the stop copy"
        );
        session.dismiss_overlay();
        assert!(
            session.view_model().overlay.is_none(),
            "dismiss clears the {action:?} overlay"
        );
    }
}

#[test]
fn end_task_dismiss_clears_overlay_without_confirming() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.request_end_task();
    assert!(session.view_model().overlay.is_some());
    session.dismiss_overlay();
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn service_stop_request_arms_overlay_and_confirm_clears_it() {
    use taskforest_core::core::services::ServiceAction;

    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Services));
    assert!(
        !session.view_model().services.is_empty(),
        "demo fixture carries services"
    );
    session.select_list_row(0);
    session.request_service_control(ServiceAction::Stop);
    let overlay = session
        .view_model()
        .overlay
        .expect("first demo service is controllable and gated");
    assert!(!overlay.body.is_empty());
    assert!(!overlay.confirm_label.is_empty());
    session.confirm_overlay();
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn startup_toggle_request_arms_overlay_and_confirm_clears_it() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Startup));
    let first = session
        .view_model()
        .startup
        .first()
        .expect("demo fixture carries a startup entry")
        .clone();
    session.select_list_row(0);
    session.request_startup_toggle();
    let overlay = session
        .view_model()
        .overlay
        .expect("startup toggle arms the shared confirmation");
    assert!(overlay.body.contains(&first.title));
    session.confirm_overlay();
    assert!(session.view_model().overlay.is_none());
}

#[test]
fn list_cursor_projects_into_the_view_model() {
    let mut session = Session::demo();
    assert_eq!(session.view_model().list_cursor, 0);
    session.select_list_row(2);
    assert_eq!(session.view_model().list_cursor, 2);
    assert_eq!(session.list_cursor(), 2);
}

#[test]
fn about_surface_opens_and_closes_as_frontend_local_state() {
    let mut session = Session::demo();
    assert!(session.view_model().about.is_none());
    session.open_about();
    let about = session
        .view_model()
        .about
        .expect("open about projects system information text");
    assert!(!about.is_empty());
    session.close_about();
    assert!(session.view_model().about.is_none());
}

#[test]
fn app_history_page_projects_disabled_status_in_demo() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::AppHistory));
    assert_eq!(session.view_model().page, super::PageKind::AppHistory);
    let model = session.view_model();
    let status = model
        .history
        .notice
        .as_deref()
        .expect("unrequested history projects its status copy");
    assert!(!status.is_empty());
    assert!(session.view_model().history.rows.is_empty());
    session.set_history_persistence(true);
    session.set_history_persistence(false);
}

#[test]
fn alerts_surface_opens_from_action_and_closes() {
    let mut session = Session::demo();
    assert!(session.view_model().alerts.is_none());
    session.act(AppAction::OpenAlerts);
    assert!(session.view_model().alerts.is_some());
    session.close_alerts();
    assert!(session.view_model().alerts.is_none());
}

#[test]
fn smart_test_request_is_safe_without_supported_disk() {
    let mut session = Session::demo();
    session.act(AppAction::SelectPage(AppPage::Performance));
    for row in &session.view_model().disk_rows {
        assert!(!row.title.is_empty());
        assert!(!row.key.is_empty());
    }
    session.request_smart_test();
    // Unsupported or absent disks arm nothing; the overlay appears only
    // through the owner intent freeze on a supported device.
    if session.view_model().overlay.is_some() {
        session.confirm_overlay();
        assert!(session.view_model().overlay.is_none());
    }
}

#[test]
fn properties_surface_opens_for_selected_row_and_closes() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    assert!(session.view_model().properties.is_none());
    session.open_properties();
    let text = session
        .view_model()
        .properties
        .expect("selected demo row opens the shared properties surface")
        .text();
    assert!(text.contains("PID") || text.contains('\n'));
    session.close_properties();
    assert!(session.view_model().properties.is_none());
}

#[test]
fn enter_key_opens_properties_through_the_shell_router() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.handle_key("Enter", false, false, false, false);
    assert!(
        session.view_model().properties.is_some(),
        "Enter routes to OpenProperties in the shared command spec"
    );
}

#[test]
fn y_key_confirms_the_pending_overlay_through_the_shell_router() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.request_end_task();
    assert!(session.view_model().overlay.is_some());
    session.handle_key("y", false, false, false, false);
    assert!(
        session.view_model().overlay.is_none(),
        "y confirms the armed confirmation in the shared router"
    );
}

#[test]
fn demo_perf_histories_carry_only_observed_samples() {
    let mut session = Session::demo();
    session.drain();
    let model = session.view_model();
    assert!(model.gpu_series.iter().all(|value| value.is_finite()));
    assert!(
        model
            .net_series
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0)
    );
}

#[test]
fn ui_size_density_motion_cycles_persist_tokens() {
    let mut session = Session::demo();
    session.open_settings();
    let info = |session: &Session| session.view_model().settings.expect("settings open");
    let (size0, density0, motion0) = (
        info(&session).ui_size.clone(),
        info(&session).density.clone(),
        info(&session).motion.clone(),
    );
    session.cycle_ui_size();
    assert_ne!(info(&session).ui_size, size0);
    assert!(session.view_model().ui_font_size > 0.0);
    session.cycle_density();
    assert_ne!(info(&session).density, density0);
    assert!(session.view_model().density_line_height > 0.0);
    session.cycle_motion();
    assert_ne!(info(&session).motion, motion0);
    assert_eq!(session.view_model().motion_token, info(&session).motion);
}

#[test]
fn font_cycles_toggle_bundled_and_system_tokens() {
    use taskmanager_theme::{FontChoice, FontRole};
    let mut session = Session::demo();
    session.open_settings();
    let before = session
        .view_model()
        .settings
        .expect("settings open")
        .ui_font
        .clone();
    session.cycle_ui_font();
    let after = session
        .view_model()
        .settings
        .expect("settings stay open")
        .ui_font
        .clone();
    assert_ne!(before, after);
    session.cycle_ui_font();
    // The second step leaves System for the first observed custom
    // family (or wraps to Bundled on a catalog without customs): either
    // way it is the owner ladder's next choice, never System again.
    let availability = font_availability();
    let expected = next_font_choice(FontChoice::System, availability);
    assert_eq!(
        session
            .view_model()
            .settings
            .expect("settings stay open")
            .ui_font,
        expected.config_token(FontRole::Ui)
    );
    let mono_before = session
        .view_model()
        .settings
        .expect("settings open")
        .mono_font
        .clone();
    session.cycle_mono_font();
    assert_ne!(
        session
            .view_model()
            .settings
            .expect("settings stay open")
            .mono_font,
        mono_before
    );
}

#[test]
fn text_rendering_cycle_walks_the_owner_ladder() {
    let mut session = Session::demo();
    session.open_settings();
    let info = |session: &Session| session.view_model().settings.expect("settings open");
    assert_eq!(info(&session).text_rendering, "");
    assert_eq!(session.view_model().text_rendering, "");
    session.cycle_text_rendering();
    assert_eq!(info(&session).text_rendering, "subpixel");
    assert_eq!(session.view_model().text_rendering, "subpixel");
    session.cycle_text_rendering();
    assert_eq!(info(&session).text_rendering, "grayscale");
    session.cycle_text_rendering();
    assert_eq!(info(&session).text_rendering, "");
}

#[test]
fn column_drag_previews_then_persists_clamped_width() {
    let width_of = |session: &Session, token: &str| {
        session
            .view_model()
            .columns
            .iter()
            .find(|column| column.token == token)
            .map(|column| column.width)
            .expect("column visible")
    };
    let cpu_default = PROCESS_COLUMNS
        .iter()
        .find(|spec| spec.id == "CPU")
        .expect("CPU column spec")
        .default_width;
    let mut session = Session::demo();
    assert_eq!(width_of(&session, "CPU"), cpu_default);
    assert!(width_of(&session, "PID") > 0.0);
    assert!(width_of(&session, "Memory") > 0.0);
    session.begin_col_drag("CPU");
    session.drag_col_to(200.0);
    assert_eq!(
        width_of(&session, "CPU"),
        cpu_default,
        "the first move anchors the drag without moving the column"
    );
    session.drag_col_to(260.0);
    assert_eq!(width_of(&session, "CPU"), cpu_default + 60.0);
    session.end_col_drag();
    let persisted = session
        .config_snapshot
        .process_col_widths
        .iter()
        .find(|entry| entry.column == "CPU")
        .expect("drag end persists the CPU width");
    assert_eq!(persisted.width, cpu_default + 60.0);
    // A second drag clamps at the shared policy ceiling.
    session.begin_col_drag("CPU");
    session.drag_col_to(0.0);
    session.drag_col_to(100_000.0);
    session.end_col_drag();
    let clamped = session
        .config_snapshot
        .process_col_widths
        .iter()
        .find(|entry| entry.column == "CPU")
        .expect("CPU width stays persisted");
    assert_eq!(clamped.width, COLUMN_WIDTH_MAX);
    assert_eq!(width_of(&session, "CPU"), COLUMN_WIDTH_MAX);
}

#[test]
fn full_column_set_projects_contract_defaults_and_cells() {
    let session = Session::focused_flat_demo();
    let model = session.view_model();
    assert_eq!(
        model.columns.len(),
        PROCESS_COLUMNS.len(),
        "demo config hides nothing: the full contract set is visible"
    );
    for (column, spec) in model.columns.iter().zip(PROCESS_COLUMNS) {
        assert_eq!(column.token, spec.id);
        assert_eq!(column.width, spec.default_width);
        assert_eq!(column.resizable, spec.id != "Name");
        assert_eq!(column.numeric, spec.numeric);
    }
    assert!(model.table_width > 1180.0, "table band exceeds the window");
    let row = &model.rows[0];
    assert_eq!(row.cells.len(), PROCESS_COLUMNS.len() - 1);
    let cell = |token: &str| {
        row.cells
            .iter()
            .find(|(cell_token, _)| *cell_token == token)
            .map(|(_, value)| value.as_str())
            .expect("cell present")
    };
    assert_eq!(cell("PID"), row.pid.to_string());
    assert!(cell("CPU").ends_with('%') || cell("CPU") == "—");
    for token in ["Threads", "Status", "Swap", "MemoryPss", "Nice"] {
        assert!(
            !cell(token).is_empty(),
            "{token} cell formats a value or dash"
        );
    }
}

#[test]
fn hidden_columns_from_config_are_honored_and_name_stays() {
    let mut session = Session::demo();
    let snapshot = std::sync::Arc::make_mut(&mut session.config_snapshot);
    snapshot.process_hidden_columns = vec!["CPU".to_owned(), "Nice".to_owned()];
    snapshot.process_hidden_columns_configured = true;
    let tokens: Vec<&str> = session
        .view_model()
        .columns
        .iter()
        .map(|column| column.token)
        .collect();
    assert!(!tokens.contains(&"CPU"));
    assert!(!tokens.contains(&"Nice"));
    assert!(tokens.contains(&"Name"), "identity column is never hidden");
    // An invalid hidden set (Name listed) drops wholesale, like GPUI.
    let snapshot = std::sync::Arc::make_mut(&mut session.config_snapshot);
    snapshot.process_hidden_columns = vec!["Name".to_owned()];
    assert_eq!(session.view_model().columns.len(), PROCESS_COLUMNS.len());
}

#[test]
fn chart_dialog_opens_for_each_series_and_closes() {
    use super::ChartKind;

    let mut session = Session::demo();
    assert!(session.view_model().chart_dialog.is_none());
    session.open_chart(ChartKind::Cpu);
    let info = session.view_model().chart_dialog.expect("cpu chart dialog");
    assert_eq!(info.kind, ChartKind::Cpu);
    assert_eq!(info.peak, 100.0);
    assert!(!info.series.is_empty());
    session.open_chart(ChartKind::Network);
    assert_eq!(
        session
            .view_model()
            .chart_dialog
            .expect("still detached")
            .kind,
        ChartKind::Cpu
    );
    session.close_chart();
    let network = session
        .view_model()
        .sidebar_devices
        .into_iter()
        .find(|row| row.key.starts_with("network:"))
        .expect("demo adapter");
    session.select_device(&network.key);
    session.open_chart(ChartKind::Network);
    let info = session
        .view_model()
        .chart_dialog
        .expect("network chart dialog");
    assert_eq!(info.kind, ChartKind::Network);
    assert!(info.title.contains("wlan0"));
    assert!(info.series.iter().any(|value| *value > 0.0));
    session.close_chart();
    assert!(session.view_model().chart_dialog.is_none());
}

#[test]
fn first_run_bar_opens_discovers_and_closes() {
    use taskforest_core::core::setup::SetupScriptAction;

    let mut session = Session::demo();
    assert!(session.view_model().first_run.is_none());
    session.open_first_run();
    let text = session
        .view_model()
        .first_run
        .expect("first-run bar projects controller state");
    assert!(!text.is_empty());
    session.run_setup_action(SetupScriptAction::Run);
    session.close_first_run();
    assert!(session.view_model().first_run.is_none());
}

#[test]
fn diagnostic_bar_previews_and_confirms_through_the_session() {
    let mut session = Session::demo();
    session.open_diagnostic();
    let text = session
        .view_model()
        .diagnostic
        .expect("diagnostic bar projects the prepared plan or its failure");
    assert!(!text.is_empty());
    session.confirm_diagnostic();
    assert!(
        session.view_model().diagnostic.is_some(),
        "demo has no bundle client: confirm lands in the typed failed state"
    );
    session.close_diagnostic();
    assert!(session.view_model().diagnostic.is_none());
}

#[test]
fn header_sort_switches_column_and_toggles_direction() {
    use taskmanager_shell::SortCol;

    // The host locale owns the copy; the sort label is spelled by the
    // English catalog, so the test pins it instead of following the
    // machine.
    with_language(Language::En, || {
        let mut session = Session::demo();
        let initial = session.view_model().sort_text.clone();
        session.sort_by_column(SortCol::Name);
        let by_name = session.view_model().sort_text.clone();
        assert!(
            by_name.contains("Name"),
            "sort label names the column: {by_name}"
        );
        assert_ne!(by_name, initial);
        session.sort_by_column(SortCol::Name);
        let toggled = session.view_model().sort_text.clone();
        assert!(toggled.contains("Name"));
        assert_ne!(toggled, by_name, "same-column click flips the arrow");
    })
}

#[test]
fn run_task_bar_rejects_empty_draft_and_demo_submit_stays_open() {
    let mut session = Session::demo();
    session.open_run_task();
    assert!(session.view_model().run_task_active);
    session.submit_run_command();
    assert!(
        session.view_model().run_error.is_some(),
        "empty draft surfaces the owner run-command error"
    );
    session.set_run_draft("true");
    session.submit_run_command();
    assert!(
        session.view_model().run_task_active,
        "demo has no platform client, so the submission is rejected typed"
    );
    assert!(
        session.view_model().run_error.is_some(),
        "demo submission surfaces typed unavailability feedback"
    );
    session.close_run_task();
    assert!(!session.view_model().run_task_active);
}

#[test]
fn affinity_bar_opens_with_waiting_state_and_closes() {
    let mut session = Session::demo();
    session.focus_demo_leaf(4201);
    session.open_affinity();
    let text = session
        .view_model()
        .affinity
        .expect("affinity bar projects state text");
    assert!(!text.status.is_empty());
    assert!(!text.apply);
    session.set_affinity_draft("0,1");
    session.apply_affinity();
    session.close_affinity();
    assert!(session.view_model().affinity.is_none());
}

#[test]
fn about_help_and_service_details_bars_project_and_close() {
    let mut session = Session::demo();
    session.open_about_app();
    assert_eq!(
        session.view_model().global_panel(),
        Some(GlobalPanel::About)
    );
    session.close_about_app();
    assert!(session.view_model().global_panel().is_none());
    session.open_help();
    assert_eq!(session.view_model().global_panel(), Some(GlobalPanel::Help));
    session.close_help();
    assert!(session.view_model().global_panel().is_none());
    session.act(AppAction::SelectPage(AppPage::Services));
    assert!(!session.view_model().services.is_empty());
    session.open_service_details();
    let details = session
        .view_model()
        .service_details
        .expect("service details bar projects the cursor service");
    assert!(!details.sections.is_empty());
    session.close_service_details();
    assert!(session.view_model().service_details.is_none());
}

#[test]
fn cycle_skin_advances_through_the_owner_catalog_and_wraps() {
    let mut session = Session::demo();
    let skin_of = |session: &Session| session.view_model().appearance.skin;
    let start = skin_of(&session);
    for _ in 0..4 {
        session.cycle_skin();
    }
    assert_eq!(skin_of(&session), start, "four cycles wrap the catalog");
    session.cycle_skin();
    assert_ne!(skin_of(&session), start);
}

#[test]
fn settings_bar_projects_snapshot_and_toggles_persist_locally() {
    use taskmanager_application::i18n::{Language, current_language};

    let mut session = Session::demo();
    assert!(session.view_model().settings.is_none());
    session.open_settings();
    let info = session
        .view_model()
        .settings
        .clone()
        .expect("open settings projects the configuration snapshot");
    assert!(!info.language.is_empty());
    assert!(!info.history_persistence);
    let before = current_language();
    session.toggle_language();
    assert_ne!(current_language(), before);
    session.toggle_language();
    assert_eq!(current_language(), before);
    assert_eq!(Language::ALL.len(), 2);
    session.toggle_history_persistence();
    assert!(
        session
            .view_model()
            .settings
            .expect("settings stay open")
            .history_persistence
    );
    session.close_settings();
    assert!(session.view_model().settings.is_none());
}

#[test]
fn mode_contrast_refresh_decorations_startup_cycles_persist() {
    use taskmanager_theme::ModePreference;

    let mut session = Session::demo();
    session.open_settings();
    let info = |session: &Session| session.view_model().settings.expect("settings open");
    let mode0 = info(&session).mode.clone();
    session.cycle_mode();
    assert_ne!(info(&session).mode, mode0);
    assert_eq!(
        session.view_model().appearance.mode.config_token(),
        info(&session).mode
    );
    for _ in 0..3 {
        session.cycle_mode();
    }
    assert_eq!(
        info(&session).mode,
        ModePreference::from_config_token(&mode0)
            .config_token()
            .to_owned(),
        "four cycles wrap the picker back to the canonical token"
    );
    assert!(!info(&session).high_contrast);
    session.toggle_high_contrast();
    assert!(info(&session).high_contrast);
    assert!(session.view_model().appearance.high_contrast);
    let refresh0 = info(&session).refresh_ms;
    session.cycle_refresh();
    assert_ne!(info(&session).refresh_ms, refresh0);
    assert_eq!(
        session.shell.telemetry_interval().duration().as_millis() as u64,
        info(&session).refresh_ms,
        "cycle applies the interval to the shell immediately"
    );
    let decor0 = info(&session).window_decorations.clone();
    session.cycle_window_decorations();
    assert_ne!(info(&session).window_decorations, decor0);
    let startup0 = info(&session).startup_page.clone();
    session.cycle_startup_page();
    assert_ne!(info(&session).startup_page, startup0);
}

#[test]
fn config_snapshot_folds_interval_policy_and_startup_page_once() {
    let mut session = Session::demo();
    let mut snapshot = (*session.config_snapshot).clone();
    snapshot.refresh_ms = 2000;
    snapshot.notify_enabled = true;
    snapshot.notify_quiet_hours = Some((1320, 420));
    snapshot.startup_page = "apps".to_owned();
    session.apply_config_snapshot(std::sync::Arc::new(snapshot));
    assert_eq!(
        session.shell.telemetry_interval().duration().as_millis(),
        2000
    );
    let policy = session.shell.projection().alert_center.policy();
    assert!(policy.enabled);
    assert_eq!(
        policy.quiet_hours.map(|h| (h.start_minutes, h.end_minutes)),
        Some((1320, 420))
    );
    assert_eq!(session.view_model().page, PageKind::Applications);
    session.act(AppAction::SelectPage(AppPage::Performance));
    assert_eq!(session.view_model().page, PageKind::Performance);
    // Second snapshot must not re-apply the startup policy.
    let again = (*session.config_snapshot).clone();
    session.apply_config_snapshot(std::sync::Arc::new(again));
    assert_eq!(session.view_model().page, PageKind::Performance);
    assert_eq!(session.config_snapshot.last_page, "performance");
}

#[test]
fn quiet_bound_cycle_and_equal_bounds_clear_window() {
    let mut session = Session::demo();
    session.open_settings();
    let mut snapshot = (*session.config_snapshot).clone();
    snapshot.notify_enabled = true;
    snapshot.notify_quiet_hours = Some((1320, 420));
    session.apply_config_snapshot(std::sync::Arc::new(snapshot));
    session.cycle_quiet_start();
    assert_eq!(
        session.config_snapshot.notify_quiet_hours,
        Some((1380, 420))
    );
    for _ in 0..16 {
        session.cycle_quiet_end();
    }
    assert_eq!(
        session.config_snapshot.notify_quiet_hours, None,
        "end reaching start clears quiet hours"
    );
    session.toggle_notifications();
    assert!(!session.shell.projection().alert_center.policy().enabled);
    assert!(!session.config_snapshot.notify_enabled);
}

#[test]
fn gray_zero_graphs_shows_and_units_bind() {
    let mut session = Session::demo();
    session.open_settings();
    let info = |session: &Session| session.view_model().settings.expect("settings open");
    for row in &session.view_model().rows {
        assert_eq!(
            row.zero.len(),
            row.cells.len(),
            "zero flags align with cells"
        );
    }
    session.toggle_gray_zero_values();
    assert!(session.view_model().gray_zero_values);
    let points0 = info(&session).graph_data_points;
    session.cycle_graph_points();
    assert_ne!(info(&session).graph_data_points, points0);
    assert!(session.view_model().cpu_series.len() <= info(&session).graph_data_points as usize);
    session.toggle_show_gpus();
    assert!(!session.view_model().show_gpus);
    let base0 = info(&session).mem_use_base2;
    session.toggle_memory_use_base2();
    assert_eq!(info(&session).mem_use_base2, !base0);
    let bytes0 = info(&session).mem_use_bytes;
    session.toggle_memory_use_bytes();
    assert_eq!(info(&session).mem_use_bytes, !bytes0);
    session.toggle_sliding_graphs();
    session.toggle_network_dynamic_scaling();
    assert_ne!(info(&session).sliding_graphs, {
        let mut probe = Session::demo();
        probe.open_settings();
        probe.view_model().settings.expect("probe").sliding_graphs
    });
    // Privilege authorization is a safe no-op without actionable rows.
    session.authorize_privilege(0);
    session.authorize_privilege(999);
}

#[test]
fn containers_and_health_bars_project_typed_text() {
    let mut session = Session::demo();
    assert!(session.view_model().containers.is_none());
    assert!(session.view_model().health.is_none());
    session.open_containers();
    let containers = session
        .view_model()
        .containers
        .clone()
        .expect("containers bar projects text");
    assert!(!containers.is_empty());
    session.close_containers();
    assert!(session.view_model().containers.is_none());
    session.open_health();
    let health = session
        .view_model()
        .health
        .clone()
        .expect("health bar projects text");
    assert!(!health.is_empty());
    session.close_health();
    assert!(session.view_model().health.is_none());
}

#[cfg(test)]
#[path = "bridge_census_tests.rs"]
mod census_tests;

#[path = "bridge_pages_tests.rs"]
mod pages_tests;

#[cfg(test)]
#[path = "bridge_hardware_tests.rs"]
mod hardware_tests;

#[cfg(test)]
#[path = "bridge_settings_tests.rs"]
mod settings_tests;

#[path = "bridge_sidebar_edit_tests.rs"]
mod sidebar_edit_tests;
#[cfg(test)]
#[path = "bridge_sidebar_tests.rs"]
mod sidebar_tests;

#[cfg(test)]
#[path = "bridge_detail_tests.rs"]
mod detail_tests;
