//! Terminal geometry/keyboard hints for the shared NSH chrome. The terminal
//! never creates a parallel tab, editor or confirmation tree.

use nsh_core::prelude::*;
use taskmanager_application::ProcessDetailsSection;
use taskmanager_application::i18n::t;
use taskmanager_application::system_timeline::SystemPageSection;
use taskmanager_nsh_surface::bridge::{
    EventCenterIntent, PageKind, ProcessAction, Session, ViewModel, section_token,
};
use taskmanager_nsh_surface::ui::performance::directory_usage::directory_usage_rows;
use taskmanager_nsh_surface::ui::performance::gpu_engine_action_label;
use taskmanager_nsh_surface::ui::process_tree::view_toggle_label;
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
                // The terminal's heading row is ONE cell wide and its body
                // viewport is a fixed budget: the page's own status line
                // stays in the body here, not in the heading.
                .child(status::status(layout, notice, computed(|| None)))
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
    let clear = model.with_untracked(|vm| vm.event_center.as_deref().and_then(|doc| doc.review));
    review::confirmation(
        ReviewLayout::Cells {
            columns: computed(move || grid.get().width),
            rows: computed(move || grid.get().body_height),
            height,
        },
        computed(move || model.with(|m| m.overlay.clone())),
        move || {
            if frame.with_untracked(|f| f.can_confirm) {
                if let Some(review) = clear {
                    accept.apply(|session| {
                        session.event_center_action(EventCenterIntent::ConfirmClear(review))
                    });
                } else {
                    accept.apply(Session::confirm_overlay);
                }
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
        if model.settings.is_some() {
            add("F3", t("sidebar.edit_devices"));
            add("F4", t("saved_views.title"));
        }
        if let Some(properties) = &model.properties {
            add("←→/Tab", "");
            if properties.section_selected == ProcessDetailsSection::Insights {
                add("1–8", t("prop.insights"));
                if properties.insight.page.paginated() {
                    add("[ ]", "");
                }
            }
        }
        if model.settings.is_some()
            || model.affinity.is_some()
            || model.global_panel().is_some()
            || model.event_center.is_some()
            || model.column_toggles.is_some()
            || model.saved_views.is_some()
            || model.service_details.is_some()
            || model.smart_details.is_some()
        {
            add("Tab/Enter", "");
        }
        add("PgUp/PgDn", "");
        add("q", t("tray.quit"));
    } else if model.page == PageKind::Performance && model.performance_replay.is_replay() {
        add("Esc/r", t("perf.replay.back_to_live"));
        add("1/2/3", "");
        add("w", t("history.application.loaded_window"));
        add("f/F5", t("common.refresh"));
        add("Tab/Enter", "");
        add("PgUp/PgDn", "");
    } else {
        add("q", t("tray.quit"));
        if model.page == PageKind::Performance
            && let Some(action) = model.gpu_engine_rows_action()
            && let Some(label) = gpu_engine_action_label(action)
        {
            add("e", t(label));
        }

        if model.page == PageKind::AppHistory {
            add("1/2/3", "");
            add("w", t("history.application.loaded_window"));
            add("f", t("perf.replay.refresh"));
            add("PgUp/PgDn", "");
        }
        add(
            "F1/?",
            if width >= 60 {
                t("settings.keyboard")
            } else {
                ""
            },
        );
        add("F2", t("tab.settings"));
        if Menu::available(model, frame, grid) {
            add("F9", t("common.actions"));
        }
        if model.page == PageKind::Applications {
            add("t", view_toggle_label(model.process_view));
            add("C", t("proc.choose_columns"));
            add("F4", t("saved_views.title"));
        }
        if model.page == PageKind::Startup && model.startup_evidence.is_some() {
            add("b", t("startup.timeline"));
        }
        if matches!(model.page, PageKind::Startup | PageKind::Users) {
            add("s/S", t("proc.focus_sort"));
        }
        if search_label(model.page).is_some() {
            add("/", t("settings.keys_search"));
            if !model.search_query.is_empty() {
                add("Esc", t("common.clear"));
            }
            let process = model.rows.iter().find(|row| row.focused);
            if frame.focused() {
                if let Some(expanded) = process
                    .and_then(|row| row.tree.as_ref())
                    .and_then(|cell| cell.expanded)
                {
                    add(
                        "Enter",
                        t(if expanded {
                            "proc.collapse_branch"
                        } else {
                            "proc.expand_branch"
                        }),
                    );
                } else if process.is_some_and(|row| row.anchor.is_some())
                    || (model.page == PageKind::Services && model.service_controls.target.is_some())
                {
                    add("Enter", t("common.details"));
                }
            }
            if matches!(model.page, PageKind::Applications | PageKind::Services) {
                add("s/S", t("proc.focus_sort"));
            }
            if frame.focused() && process.is_some_and(|row| row.anchor.is_some()) {
                add("m", t("help.binding.mark_batch"));
            }
            add("f", t("proc.status_filter"));
            if frame.focused()
                && model
                    .process_menu
                    .as_ref()
                    .and_then(|menu| menu.item(ProcessAction::End))
                    .is_some_and(|item| item.availability.allows_request())
            {
                add("Delete", t("proc.end_task"));
            }
        }
        if matches!(model.page, PageKind::Performance | PageKind::System) {
            add("↑↓", "");
            add("PgUp/PgDn", "");
            if model.page == PageKind::Performance {
                add("1–8", t("help.binding.perf_resource"));
            }
            if model.page == PageKind::Performance && model.performance_replay.can_open() {
                add("r", t("perf.replay.toggle"));
            }
            if model.page == PageKind::Performance && model.smart_entry.is_some() {
                add("i", t("dialog.smart_health"));
                add("t", t("health.short_test"));
            }
            if model.page == PageKind::Performance && !directory_usage_rows(model).is_empty() {
                add("Enter", t("disk.usage_scan"));
            }
            if model.page == PageKind::Performance && model.gpu_metric.is_some() {
                add("g", t("help.binding.gpu_chart_metric"));
            }
        }
        if model.page == PageKind::System
            && model.system_section == section_token(SystemPageSection::Dashboard)
            && model.dashboard.is_some()
        {
            add("1–4", t("dashboard.history"));
            add("w", t("history.application.loaded_window"));
        }
        if model.page == PageKind::System
            && model.system_section == "hardware"
            && !model.system_body.is_empty()
        {
            add("c", t("common.copy"));
        }
        add("F5", t("common.refresh"));
    }
    out
}
