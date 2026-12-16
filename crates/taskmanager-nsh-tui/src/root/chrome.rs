//! Terminal geometry/keyboard hints for the shared NSH chrome. The terminal
//! never creates a parallel tab, editor or confirmation tree.

use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{PageKind, ServiceLogAction, Session, ViewModel};
use taskmanager_nsh_surface::ui::{
    navigation::{NavigationLayout, active_page, navigation},
    review::{self, ReviewLayout},
    search::{self, SearchField, SearchLayout, search_label},
    status::{self, HeadingLayout, notice},
};
use unicode_width::UnicodeWidthStr;

use super::menu::Menu;
use super::{Controls, Frame, Grid, menu};

pub(super) fn tabs(controls: Controls, height: Points) -> impl IntoElement {
    let grid = controls.grid;
    let model = controls.model;
    let active = computed(move || model.with(|m| active_page(m.page)));
    let columns = computed(move || grid.get().width);
    when(
        move || grid.get().tabs,
        move || {
            let controls = controls.clone();
            navigation(
                NavigationLayout::Cells { columns, height },
                active,
                move |page| controls.goto(page),
                (),
            )
        },
    )
}

pub(super) fn heading(controls: Controls, height: Points) -> impl IntoElement {
    let grid = controls.grid;
    let model = controls.model;
    let page = computed(move || model.with(|m| m.page));
    let notice = computed(move || model.with(|m| notice(m)));
    let layout = HeadingLayout::Cells(height);
    when(
        move || grid.get().heading,
        move || {
            view()
                .h(height)
                .flex_row()
                .min_w_0()
                .child(status::heading(layout, page, || false))
                .child(status::status(layout, notice))
        },
    )
}

pub(super) fn search(controls: Controls, height: Points) -> impl IntoElement {
    let grid = controls.grid;
    let model = controls.model;
    let state = SearchField {
        page: computed(move || model.with(|m| m.page)),
        query: computed(move || model.with(|m| m.search_query.clone())),
        editing: controls.editing,
        composing: signal(false),
        element: element_ref(),
    };
    when(
        move || grid.get().search,
        move || {
            let change = controls.clone();
            let submit = controls.clone();
            let open = controls.clone();
            search::search(
                SearchLayout::Cells(height),
                state,
                move |value| change.edit(value),
                move || open.begin_search(),
                move || submit.finish_search(false),
            )
        },
    )
}

pub(super) fn confirmation(controls: Controls, height: Points) -> impl IntoElement {
    let model = controls.model;
    let grid = controls.grid;
    let frame = controls.frame;
    let accept = controls.clone();
    review::confirmation(
        ReviewLayout::Cells {
            columns: computed(move || grid.get().width),
            rows: computed(move || grid.get().body_height),
            height,
        },
        computed(move || model.with(|m| m.overlay.clone())),
        move || {
            if frame.with_untracked(|f| f.can_confirm) {
                accept.apply(Session::confirm_overlay);
            }
        },
        move || controls.apply(Session::dismiss_overlay),
    )
}

pub(super) fn footer(controls: Controls, height: Points) -> impl IntoElement {
    let grid = controls.grid;
    let frame = controls.frame;
    let editing = controls.editing;
    let model = controls.model;
    let open = controls.menu;
    when(
        move || grid.get().footer,
        move || {
            let controls = controls.clone();
            when(
                move || open.with(Option::is_some),
                move || menu::element(controls.clone(), height),
            )
            .otherwise(move || {
                text(move || {
                    let model = model.get();
                    let grid = grid.get();
                    frame.with(|frame| hints(&model, frame, grid, editing.get()))
                })
                .h(height)
                .number_of_lines(1)
            })
        },
    )
}

/// Never truncate an action mid-label. On small terminals the core
/// commands take priority over secondary shortcuts.
fn hints(model: &ViewModel, frame: &Frame, grid: Grid, editing: bool) -> String {
    let width = usize::from(grid.width);
    let mut out = String::new();
    let mut add = |key: &str, label: &str| {
        let sep = if out.is_empty() { "" } else { " · " };
        let space = if label.is_empty() { "" } else { " " };
        let hint = format!("{sep}{key}{space}{label}");
        if out.width() + hint.width() <= width {
            out.push_str(&hint);
        }
    };
    if model.overlay.is_some() {
        return String::new();
    }
    if editing {
        add("Esc", t("common.clear"));
        add("Enter", t("common.close"));
    } else if model.has_panel() {
        add("Esc", t("common.close"));
        if let Some(details) = &model.service_details {
            for item in details
                .logs
                .controls
                .iter()
                .filter(|c| c.enabled && c.action != ServiceLogAction::Copy)
            {
                let key = if item.action == ServiceLogAction::Refresh {
                    "F5"
                } else {
                    item.action.key()
                };
                add(key, &item.label);
            }
        }
        if model.properties.is_some() {
            add("←→/Tab", "");
        }
        add("PgUp/PgDn", "");
        add("q", t("tray.quit"));
    } else {
        add("q", t("tray.quit"));
        if Menu::available(model, frame, grid) {
            add("F9", t("common.actions"));
        }
        if search_label(model.page).is_some() {
            add("/", t("settings.keys_search"));
            if !model.search_query.is_empty() {
                add("Esc", t("common.clear"));
            }
            let details = frame.focused()
                && (model.page == PageKind::Applications
                    || (model.page == PageKind::Services
                        && model.service_controls.target.is_some()));
            if details {
                add("Enter", t("common.details"));
            }
            if matches!(model.page, PageKind::Applications | PageKind::Services) {
                add("s/S", t("proc.focus_sort"));
            }
            if model.page == PageKind::Applications && frame.focused() {
                add("m", t("help.binding.mark_batch"));
            }
            add("f", t("proc.status_filter"));
            if model.page == PageKind::Applications && frame.focused() {
                add("Delete", t("proc.end_task"));
            }
        }
        if matches!(model.page, PageKind::Performance | PageKind::System) {
            add("↑↓", "");
            add("PgUp/PgDn", "");
            if model.page == PageKind::Performance && model.gpu_metric.is_some() {
                add("g", t("help.binding.gpu_chart_metric"));
            }
        }
        add("F5", t("common.refresh"));
    }
    out
}
