//! test-intent: behavior
//! Default column visibility and the invalid-hidden-set load gate.

use super::Session;
use taskmanager_ui_contract::presentation::vocabulary::LayoutProfile;
use taskmanager_ui_contract::{COLUMN_WIDTH_MAX, PROCESS_COLUMNS};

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
    // No recorded preference: all sixteen columns show, every one at its
    // contract floor.
    let visible: Vec<_> = PROCESS_COLUMNS.iter().collect();
    assert_eq!(
        model.columns.len(),
        visible.len(),
        "the demo session shows every declared column"
    );
    for (column, spec) in model.columns.iter().zip(&visible) {
        assert_eq!(column.token, spec.id);
        assert_eq!(column.width, spec.default_width);
        assert_eq!(column.resizable, spec.id != "Name");
        assert_eq!(column.numeric, spec.numeric);
    }
    // All sixteen columns fit the standard 1280px viewport once the page
    // inset and the table border are spent, so the table never needs a
    // scroll there. The identity column is the band's only elastic part and
    // takes the remainder above this floor.
    let page_padding = LayoutProfile::Standard.page_padding();
    let available = 1280.0 - 2.0 * page_padding - 2.0;
    assert!(
        model.table_width <= available,
        "the full column set's floors exceed the 1280px window: band={} available={available}",
        model.table_width
    );
    let band = crate::bridge::columns::ColumnBand::of(&model.columns);
    assert!(
        band.fits(available),
        "the flexed band does not fit the window: {band:?}"
    );
    assert!(
        band.name_width(available) > band.name_floor,
        "the identity column did not absorb the spare width"
    );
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
    let cpu_default = PROCESS_COLUMNS
        .iter()
        .find(|spec| spec.id == "CPU")
        .expect("CPU column spec")
        .default_width;
    let mut dragged = Session::focused_flat_demo();
    dragged.begin_col_drag("CPU");
    dragged.drag_col_to(200.0);
    dragged.drag_col_to(260.0);
    assert_eq!(
        dragged.col_width("CPU"),
        cpu_default + 60.0,
        "drag preview keeps the same default floor"
    );
    dragged.cancel_col_drag();
    assert_eq!(
        dragged.col_width("CPU"),
        cpu_default,
        "cancel restores the default floor"
    );
    assert!(COLUMN_WIDTH_MAX > cpu_default);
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
    // An invalid hidden set (Name listed) drops wholesale to no hidden
    // columns, like GPUI's load gate.
    let snapshot = std::sync::Arc::make_mut(&mut session.config_snapshot);
    snapshot.process_hidden_columns = vec!["Name".to_owned()];
    assert_eq!(
        session.view_model().columns.len(),
        PROCESS_COLUMNS.len(),
        "an invalid set falls back to all columns"
    );
}
