//! Terminal chrome uses the shell's route order, labels and bindings.
//! Keep hit regions, shortcut labels and the input on whole cell rows.

use nsh_core::element::{input, on_key_with};
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{PageKind, Session, ViewModel};
use taskmanager_shell::{PageHelp, page_help};
use unicode_width::UnicodeWidthStr;

use super::Controls;
use super::controls::{page_for, shortcut};
use super::menu::Menu;

pub(super) fn tabs(controls: Controls, height: Points) -> impl IntoElement {
    let grid = controls.grid;
    let model = controls.model;
    let pages = page_help();
    let full = 4 + pages
        .iter()
        .map(|page| page.label.width() + 4)
        .sum::<usize>();
    when(
        move || grid.get().tabs,
        move || {
            view()
                .h(height)
                .flex_row()
                .role(AccessibilityRole::Tablist)
                .child(text("Alt+"))
                .children(pages.into_iter().map(|page| {
                    let controls = controls.clone();
                    let selected = move || model.with(|m| page_for(m.page) == Some(page.page));
                    view()
                        .h(height)
                        .role(AccessibilityRole::Tab)
                        .label(page.label)
                        .accessibility_state(move || AccessibilityState {
                            selected: selected(),
                            ..AccessibilityState::default()
                        })
                        .focusable(false)
                        .on_press(move |_: &PressEvent| controls.goto(page.page))
                        .child(
                            text(move || {
                                tab_label(page, selected(), grid.get().width.into(), full)
                            })
                            .number_of_lines(1),
                        )
                }))
        },
    )
}

fn tab_label(page: PageHelp, selected: bool, width: usize, full: usize) -> String {
    let number = page.shortcut.strip_prefix("Alt+").unwrap_or(page.shortcut);
    // Reserve one field for every route even at 20 columns. Once the active
    // label fits, expand that tab before admitting the rest of the labels.
    let all = width >= full;
    let label = all || (selected && width >= 20 + page.label.width());
    let content = if label {
        format!("{number} {}", page.label)
    } else {
        number.to_owned()
    };
    if selected {
        format!("[{content}]")
    } else if all {
        format!(" {content} ")
    } else {
        format!(" {content}")
    }
}

pub(super) fn search(controls: Controls, height: Points) -> impl IntoElement {
    let grid = controls.grid;
    let model = controls.model;
    let editing = controls.editing;
    when(
        move || grid.get().search,
        move || {
            let change = controls.clone();
            let submit = controls.clone();
            let open = controls.clone();
            when(
                move || editing.get(),
                move || {
                    let change = change.clone();
                    let submit = submit.clone();
                    input()
                        .h(height)
                        .auto_focus(true)
                        .placeholder(move || {
                            model
                                .with(|m| match m.page {
                                    PageKind::Services => t("search.services"),
                                    PageKind::Startup => t("search.startup"),
                                    _ => t("search.processes"),
                                })
                                .to_owned()
                        })
                        .value(move || model.with(|m| m.search_query.clone()))
                        .on_change(move |value: &str| change.edit(value))
                        .on_submit(move |_: &str| submit.finish_search(false))
                },
            )
            .otherwise(move || {
                let open = open.clone();
                view()
                    .h(height)
                    .focusable(false)
                    .on_press(move |_: &PressEvent| open.begin_search())
                    .child(
                        text(move || model.with(|m| format!("/ {}", m.search_query)))
                            .number_of_lines(1),
                    )
            })
        },
    )
}

pub(super) fn footer(controls: Controls, height: Points) -> impl IntoElement {
    let grid = controls.grid;
    let frame = controls.frame;
    let menu = controls.menu;
    let editing = controls.editing;
    let model = controls.model;
    when(
        move || grid.get().footer,
        move || {
            let controls = controls.clone();
            // Bind y to the mounted, fully visible prompt only. A stale binding
            // must also fail closed if the terminal just became too small.
            when(
                move || frame.with(|f| f.can_confirm),
                move || {
                    let controls = controls.clone();
                    on_key_with("y", shortcut(), move |_| {
                        if frame.with_untracked(|f| f.can_confirm)
                            && model.with_untracked(|m| m.overlay.is_some())
                        {
                            controls.apply(Session::confirm_overlay);
                        }
                    });
                    text(format!(
                        "y {} · Esc {}",
                        t("common.confirm"),
                        t("common.cancel")
                    ))
                    .h(height)
                    .number_of_lines(1)
                },
            )
            .otherwise(move || {
                text(move || {
                    let model = model.get();
                    let grid = grid.get();
                    frame.with(|frame| {
                        if let Some(menu) = menu.get() {
                            return menu
                                .hint(&model, frame, grid)
                                .unwrap_or_else(|| "Esc".to_owned());
                        }
                        let actions = Menu::open(&model, frame, grid).is_some();
                        hints(
                            &model,
                            editing.get(),
                            actions,
                            frame.focused(),
                            grid.width.into(),
                        )
                    })
                })
                .h(height)
                .number_of_lines(1)
            })
        },
    )
}

/// Never truncate an action mid-label. On small terminals the core
/// commands take priority over secondary shortcuts.
fn hints(model: &ViewModel, editing: bool, actions: bool, focused: bool, width: usize) -> String {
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
        add("Esc", t("common.cancel"));
    } else if editing {
        add("Esc", t("common.clear"));
        add("Enter", t("common.close"));
    } else if model.has_panel() {
        if model.service_details.is_some() && t("svc.logs_controls").width() <= width {
            add(t("svc.logs_controls"), "");
        } else {
            add("Esc", t("common.close"));
        }
        add("PgUp/PgDn", "");
        add("q", t("tray.quit"));
    } else {
        add("q", t("tray.quit"));
        if actions {
            add("F9", t("common.actions"));
        }
        if matches!(
            model.page,
            PageKind::Applications | PageKind::Startup | PageKind::Services
        ) {
            add("/", t("settings.keys_search"));
            if !model.search_query.is_empty() {
                add("Esc", t("common.clear"));
            }
            if model.page != PageKind::Startup {
                add("Enter", t("common.details"));
            }
            if model.page == PageKind::Applications {
                add("s", t("proc.focus_sort"));
            }
            add("f", t("proc.status_filter"));
            if model.page == PageKind::Applications && focused {
                add("F9", t("proc.end_task"));
            } else if model.page == PageKind::Startup
                && focused
                && let Some(row) = model
                    .startup
                    .get(model.list_cursor)
                    .filter(|row| row.anchor.is_some())
            {
                add(
                    "F9",
                    if row.enabled {
                        t("common.disable")
                    } else {
                        t("common.enable")
                    },
                );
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
