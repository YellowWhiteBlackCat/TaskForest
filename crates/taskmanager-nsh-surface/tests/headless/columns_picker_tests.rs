//! test-intent: behavior
use std::sync::Arc;

use taskforest_core::config::ColumnWidthConfig;
use taskmanager_application::i18n::t;
use taskmanager_application::{AppAction, AppPage};
use taskmanager_shell::SortCol;

use crate::snapshot::body_rows_at;

use crate::bridge::{GlobalAction, PageKind, Session};

use super::{CPU_TOKEN, ColumnMove, ColumnPickerAction, NAME_TOKEN};
use taskmanager_ui_contract::PROCESS_COLUMNS;

#[test]
fn the_default_band_shows_every_contract_column_and_honors_explicit_hiding() {
    let mut session = Session::demo();
    let tokens: Vec<&str> = session
        .columns()
        .iter()
        .map(|column| column.token)
        .collect();
    assert_eq!(tokens.len(), PROCESS_COLUMNS.len());
    for spec in PROCESS_COLUMNS {
        assert!(
            tokens.contains(&spec.id),
            "{} is visible by default",
            spec.id
        );
    }
    assert!(session.config_snapshot.process_hidden_columns.is_empty());
    session.open_columns();
    session.column_picker_action(ColumnPickerAction::SetVisible {
        token: "Nice",
        visible: false,
    });
    assert_eq!(
        session.config_snapshot.process_hidden_columns,
        vec!["Nice".to_owned()],
        "only the explicit choice is persisted"
    );
    assert!(
        session
            .columns()
            .iter()
            .all(|column| column.token != "Nice")
    );
}

#[test]
fn column_picker_admits_desired_state_only_from_its_applications_inspector() {
    let mut session = Session::demo();
    let hide_cpu = ColumnPickerAction::SetVisible {
        token: CPU_TOKEN,
        visible: false,
    };
    let hide_name = ColumnPickerAction::SetVisible {
        token: NAME_TOKEN,
        visible: false,
    };
    let visible = |s: &Session, token| s.columns().iter().any(|column| column.token == token);
    assert!(visible(&session, CPU_TOKEN));
    session.column_picker_action(hide_cpu);
    assert!(visible(&session, CPU_TOKEN));
    session.global_action(GlobalAction::Columns);
    assert!(session.view_model().column_toggles.is_some());
    session.column_picker_action(hide_name);
    session.column_picker_action(hide_cpu);
    session.column_picker_action(hide_cpu);
    assert!(visible(&session, NAME_TOKEN));
    assert!(!visible(&session, CPU_TOKEN));

    session.global_action(GlobalAction::Columns);
    assert!(session.view_model().column_toggles.is_none());
    session.act(AppAction::SelectPage(AppPage::Services));
    assert_eq!(session.view_model().page, PageKind::Services);
    assert!(!session.view_model().shortcut_allowed(GlobalAction::Columns));
    session.global_action(GlobalAction::Columns);
    assert!(session.view_model().column_toggles.is_none());
}

#[test]
fn columns_bar_toggles_visibility_through_config_snapshot() {
    use taskmanager_shell::presentation::swap_column_visible;
    use taskmanager_ui_contract::PROCESS_COLUMNS;
    let mut session = Session::demo();
    assert!(session.view_model().column_toggles.is_none());
    session.open_columns();
    let toggles = session.view_model().column_toggles.expect("bar open");
    assert_eq!(toggles.len(), PROCESS_COLUMNS.len());
    let name = toggles
        .iter()
        .find(|toggle| toggle.token == "Name")
        .expect("Name row");
    assert!(name.disabled && !name.hidden, "identity column cannot hide");
    let swap = toggles
        .iter()
        .find(|toggle| toggle.token == "Swap")
        .expect("Swap row");
    let snapshot = session.shell.projection().snapshot.clone();
    assert_eq!(
        swap.disabled,
        !swap_column_visible(snapshot.as_ref()),
        "swap disabled exactly when policy-hidden"
    );

    // Name toggle is a no-op in the session guard.
    session.toggle_column("Name");
    assert!(session.config_snapshot.process_hidden_columns.is_empty());

    // CPU toggles out of the visible band and back, persisted as tokens.
    // The first toggle persists only the user's explicit choice.
    session.toggle_column("CPU");
    assert_eq!(
        session.config_snapshot.process_hidden_columns,
        vec!["CPU".to_owned()]
    );
    assert!(session.config_snapshot.process_hidden_columns_configured);
    assert!(session.columns().iter().all(|column| column.token != "CPU"));
    let toggles = session.view_model().column_toggles.expect("bar still open");
    let cpu = toggles
        .iter()
        .find(|toggle| toggle.token == "CPU")
        .expect("CPU row");
    assert!(cpu.hidden && !cpu.disabled);
    session.toggle_column("CPU");
    assert!(
        session.config_snapshot.process_hidden_columns.is_empty(),
        "unhiding CPU leaves an empty explicit set, with all columns visible"
    );
    assert!(session.config_snapshot.process_hidden_columns_configured);
    assert!(session.columns().iter().any(|column| column.token == "CPU"));
    session.close_columns();
    assert!(session.view_model().column_toggles.is_none());
}

#[test]
fn a_drag_release_cannot_overwrite_the_newer_published_column_width() {
    let mut session = Session::demo();
    let baseline = session.col_width(CPU_TOKEN);
    session.begin_col_drag(CPU_TOKEN);
    session.drag_col_to(20.0);
    session.drag_col_to(80.0);
    assert_eq!(session.col_width(CPU_TOKEN), baseline + 60.0);
    let mut published = (*session.config_snapshot).clone();
    published.last_page = "apps".to_owned();
    published.process_col_widths = vec![ColumnWidthConfig {
        column: CPU_TOKEN.to_owned(),
        width: 200.0,
    }];
    session.apply_config_snapshot(Arc::new(published));
    assert!(
        !session.column_drag_active(),
        "the old preview is invalidated on the receipt"
    );
    session.end_col_drag();
    assert_eq!(
        session
            .config_snapshot
            .process_col_widths
            .iter()
            .find(|entry| entry.column == CPU_TOKEN)
            .expect("the durable field")
            .width,
        200.0,
    );
    assert_eq!(session.col_width(CPU_TOKEN), 200.0);
}

#[test]
fn a_drag_release_behind_an_inspector_cannot_commit_the_preview() {
    let mut session = Session::demo();
    let baseline = session.col_width(CPU_TOKEN);
    session.begin_col_drag(CPU_TOKEN);
    session.drag_col_to(60.0);
    session.drag_col_to(90.0);
    assert_eq!(session.col_width(CPU_TOKEN), baseline + 30.0);
    session.open_settings();
    session.end_col_drag();
    assert!(session.config_snapshot.process_col_widths.is_empty());
    assert_eq!(session.col_width(CPU_TOKEN), baseline);
    assert!(session.view_model().settings.is_some());
}

#[test]
fn keyboard_sort_never_moves_to_a_hidden_column() {
    let mut session = Session::demo();
    session.sort_by_column(SortCol::Name);
    session.open_columns();
    for hidden in [CPU_TOKEN, "User"] {
        session.column_picker_action(ColumnPickerAction::SetVisible {
            token: hidden,
            visible: false,
        });
    }
    session.close_columns();
    let direction = session.shell.process_sort.1;
    session.handle_key("s", false, false, false, false);

    assert!(session.columns().iter().any(|column| column.sorted));
    assert_eq!(session.shell.process_sort.1, direction);
}

#[test]
fn picker_moves_hidden_neighbors_without_moving_identity_or_retargeting_stale_steps() {
    let mut session = Session::demo();
    let band = |s: &Session| s.columns().into_iter().map(|c| c.token).collect::<Vec<_>>();
    let before = band(&session);
    let width = session.col_width("User");
    let sort = session.shell.process_sort;
    let move_user = ColumnPickerAction::Move {
        token: "User",
        direction: ColumnMove::Later,
        neighbor: "Threads",
    };
    session.column_picker_action(move_user);
    assert_eq!(band(&session), before, "the picker is not open");

    session.open_columns();
    let opening = session.view_model().column_toggles.expect("visible picker");
    let user = opening
        .iter()
        .find(|row| row.token == "User")
        .expect("User");
    assert!(user.earlier.is_none());
    assert_eq!(user.later, Some("Threads"));
    assert!(
        opening
            .iter()
            .filter(|row| matches!(row.token, "Name" | "PID" | "CPU"))
            .all(|row| row.earlier.is_none() && row.later.is_none())
    );
    session.column_picker_action(ColumnPickerAction::SetVisible {
        token: "Threads",
        visible: false,
    });
    assert!(!band(&session).contains(&"Threads"));
    session.column_picker_action(move_user);
    let moved = session.config_snapshot.process_column_order.clone();
    assert_eq!(&moved[..2], ["Threads", "User"]);
    session.column_picker_action(move_user);
    assert_eq!(
        session.config_snapshot.process_column_order, moved,
        "the painted neighbor is stale"
    );

    session.column_picker_action(ColumnPickerAction::SetVisible {
        token: "Threads",
        visible: true,
    });
    let after = band(&session);
    let at = |columns: &[&str], token| {
        columns
            .iter()
            .position(|column| *column == token)
            .expect("present")
    };
    for fixed in ["Name", "PID", "CPU"] {
        assert_eq!(at(&before, fixed), at(&after, fixed));
    }
    assert!(at(&after, "Threads") < at(&after, "User"));
    assert_eq!(session.col_width("User"), width);
    assert_eq!(session.shell.process_sort, sort);
    session.close_columns();
    let (rows, _) = body_rows_at(&session.view_model(), 240, 8, 0);
    let header = &rows[1].text;
    assert!(
        header.find(t("common.threads")).expect("terminal Threads")
            < header.find(t("common.user")).expect("terminal User"),
        "{header}"
    );
}

#[test]
fn a_hidden_active_sort_uses_a_visible_fallback_without_forgetting_the_preference() {
    let mut session = Session::demo();
    session.sort_by_column(SortCol::Cpu);
    let preferred = session.shell.process_sort;
    assert_eq!(preferred.0, SortCol::Cpu);
    session.open_columns();
    session.column_picker_action(ColumnPickerAction::SetVisible {
        token: CPU_TOKEN,
        visible: false,
    });
    session.close_columns();
    let fallback = (SortCol::Name, preferred.1);
    assert_eq!(session.shell.process_sort, fallback);
    assert_eq!(session.config_snapshot.process_sort_col, CPU_TOKEN);
    session.sort_by_column(SortCol::Cpu);
    assert_eq!(
        session.shell.process_sort, fallback,
        "old header cannot bypass visibility"
    );

    session.open_columns();
    session.column_picker_action(ColumnPickerAction::SetVisible {
        token: CPU_TOKEN,
        visible: true,
    });
    session.close_columns();
    assert_eq!(session.shell.process_sort, preferred);
    assert!(
        session
            .columns()
            .iter()
            .any(|column| column.token == CPU_TOKEN && column.sorted)
    );
}

#[test]
fn opening_and_closing_an_inspector_never_rearms_an_old_width_preview() {
    let mut session = Session::demo();
    let width = session.col_width(CPU_TOKEN);
    session.begin_col_drag(CPU_TOKEN);
    session.drag_col_to(0.0);
    session.drag_col_to(30.0);
    session.open_settings();
    session.dismiss_panel();
    session.end_col_drag();
    assert_eq!(session.col_width(CPU_TOKEN), width);
    assert!(session.config_snapshot.process_col_widths.is_empty());
}
