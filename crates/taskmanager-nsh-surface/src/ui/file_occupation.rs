//! File-occupation reverse-lookup workflow inspector shared by the NSH hosts.
//!
//! The panel renders only shared presentation rows over the DIAG-0903
//! snapshot: path input, scope/include-ghosts controls, explicit Scan / Ghost
//! audit actions, typed status, bounded matches, failures and scan summary.

use std::rc::Rc;

use nsh_base::{ButtonElement, theme};
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskforest_core::core::file_occupation::OccupationPathScope;
use taskmanager_application::i18n::{file_occupation_scope_label, t};
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, FONT_WEIGHT_MEDIUM, SPACE_4, SPACE_6};

use crate::bridge::file_occupation::{FileOccupationAction, FileOccupationView};
use crate::ui::primitives::{
    font_weight, pill_button, style_action_button, surface_card, surface_subcard,
};

type Model = Memo<Option<FileOccupationView>>;
type Dispatch = Rc<dyn Fn(FileOccupationAction)>;

/// Host geometry: desktop uses point spacing and cards; the terminal host
/// uses one cell row per control and lets its scroll viewport bound the panel.
#[derive(Clone, Copy)]
pub enum FileOccupationLayout {
    Points,
    Cells { columns: Memo<u16>, height: Points },
}

impl FileOccupationLayout {
    fn column_gap(self) -> impl Fn() -> Points + Copy + 'static {
        move || match self {
            Self::Points => px(SPACE_6.0),
            Self::Cells { .. } => Points::ZERO,
        }
    }

    fn row_gap(self) -> impl Fn() -> Points + Copy + 'static {
        move || match self {
            Self::Points => px(SPACE_4.0),
            Self::Cells { columns, .. } => window().width / f32::from(columns.get().max(1)),
        }
    }

    fn row_spacing(self) -> impl Fn() -> Points + Copy + 'static {
        move || match self {
            Self::Points => px(SPACE_4.0),
            Self::Cells { .. } => Points::ZERO,
        }
    }
}

fn button_label(label: impl Fn() -> String + 'static, layout: FileOccupationLayout) -> Text {
    let label = Rc::new(label);
    match layout {
        FileOccupationLayout::Points => text(move || label())
            .number_of_lines(1)
            .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
            .text_color(move || theme().foreground),
        FileOccupationLayout::Cells { .. } => text(move || format!("[{}]", label()))
            .number_of_lines(1)
            .text_color(move || theme().foreground),
    }
}

fn action_button(
    id: &'static str,
    label: impl Fn() -> String + 'static,
    run: &Dispatch,
    action: FileOccupationAction,
    layout: FileOccupationLayout,
) -> ButtonElement {
    let dispatch = run.clone();
    let button = nsh_base::button()
        .test_id(id)
        .on_press(move || dispatch(action.clone()));
    match layout {
        FileOccupationLayout::Points => style_action_button(button)
            .px(px(10.0))
            .child(button_label(label, layout)),
        FileOccupationLayout::Cells { height, .. } => button
            .h(height)
            .flex_shrink_0()
            .child(button_label(label, layout)),
    }
}

fn toggle_button(
    run: &Dispatch,
    selected: impl Fn() -> bool + Copy + 'static,
    label: impl Fn() -> String + 'static,
    action: FileOccupationAction,
    id: &'static str,
    layout: FileOccupationLayout,
) -> ButtonElement {
    let dispatch = run.clone();
    match layout {
        FileOccupationLayout::Points => pill_button(label, selected)
            .test_id(id)
            .on_press(move || dispatch(action.clone())),
        FileOccupationLayout::Cells { height, .. } => nsh_base::button()
            .test_id(id)
            .h(height)
            .flex_shrink_0()
            .selected(selected)
            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
            .on_press(move || dispatch(action.clone()))
            .child(
                text(move || {
                    let label = label();
                    if selected() {
                        format!("▸ [{label}]")
                    } else {
                        format!("[{label}]")
                    }
                })
                .number_of_lines(1)
                .text_color(move || theme().foreground),
            ),
    }
}

fn line_text(
    layout: FileOccupationLayout,
    id: &'static str,
    value: impl Fn() -> String + 'static,
    quiet: bool,
) -> Text {
    let body = text(value)
        .test_id(id)
        .min_w_0()
        .number_of_lines(1)
        .text_color(move || {
            if quiet {
                theme().muted_foreground
            } else {
                theme().foreground
            }
        });
    match layout {
        FileOccupationLayout::Points => body.truncate(),
        FileOccupationLayout::Cells { height, .. } => body.h(height),
    }
}

pub fn file_occupation_panel(
    model: Model,
    layout: FileOccupationLayout,
    apply: impl Fn(FileOccupationAction) + 'static,
) -> impl IntoElement {
    let run: Dispatch = Rc::new(apply);
    when(
        move || model.with(Option::is_some),
        move || {
            let scope_exact = toggle_button(
                &run,
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .is_some_and(|view| view.scope == OccupationPathScope::Exact)
                    })
                },
                || file_occupation_scope_label(OccupationPathScope::Exact).to_owned(),
                FileOccupationAction::SetScope(OccupationPathScope::Exact),
                "nsh-file-occupation-scope-exact",
                layout,
            );
            let scope_directory = toggle_button(
                &run,
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .is_some_and(|view| view.scope == OccupationPathScope::DirectorySubtree)
                    })
                },
                || file_occupation_scope_label(OccupationPathScope::DirectorySubtree).to_owned(),
                FileOccupationAction::SetScope(OccupationPathScope::DirectorySubtree),
                "nsh-file-occupation-scope-directory",
                layout,
            );
            let ghosts_toggle = toggle_button(
                &run,
                move || model.with(|view| view.as_ref().is_some_and(|view| view.include_ghosts)),
                || t("file_occupation.include_ghosts").to_owned(),
                FileOccupationAction::ToggleGhosts,
                "nsh-file-occupation-include-ghosts",
                layout,
            );
            let scan = action_button(
                "nsh-file-occupation-scan",
                || t("file_occupation.scan").to_owned(),
                &run,
                FileOccupationAction::Scan,
                layout,
            );
            let ghost_audit = action_button(
                "nsh-file-occupation-ghost-audit",
                || t("file_occupation.ghost_audit").to_owned(),
                &run,
                FileOccupationAction::GhostAudit,
                layout,
            );
            let close = action_button(
                "nsh-file-occupation-close",
                || t("common.close").to_owned(),
                &run,
                FileOccupationAction::Close,
                layout,
            );
            let path_input = nsh_base::input()
                .test_id("nsh-file-occupation-path")
                .value(move || {
                    model.with(|view| {
                        view.as_ref()
                            .map(|view| view.path.clone())
                            .unwrap_or_default()
                    })
                })
                .placeholder(t("file_occupation.path_placeholder"))
                .on_change({
                    let dispatch = run.clone();
                    move |text: &str| dispatch(FileOccupationAction::SetPath(text.to_owned()))
                });
            let path_input = match layout {
                FileOccupationLayout::Points => path_input,
                FileOccupationLayout::Cells { height, .. } => path_input.h(height),
            };
            let status = line_text(
                layout,
                "nsh-file-occupation-status",
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .map(|view| view.status.clone())
                            .unwrap_or_default()
                    })
                },
                true,
            );
            let summary = line_text(
                layout,
                "nsh-file-occupation-summary",
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .and_then(|view| view.summary.clone())
                            .unwrap_or_default()
                    })
                },
                false,
            );
            let no_match = when(
                move || model.with(|view| view.as_ref().is_some_and(|view| view.no_match)),
                move || {
                    line_text(
                        layout,
                        "nsh-file-occupation-no-match",
                        || t("file_occupation.confirmed_no_match").to_owned(),
                        true,
                    )
                },
            );
            let matches = each(
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .map(|view| view.matches.clone())
                            .unwrap_or_default()
                    })
                },
                |line: &String| line.clone(),
                move |line: ReadSignal<String>, _| {
                    line_text(
                        layout,
                        "nsh-file-occupation-match",
                        move || line.with(|value| value.clone()),
                        false,
                    )
                },
            );
            let failures = each(
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .map(|view| view.failures.clone())
                            .unwrap_or_default()
                    })
                },
                |line: &String| line.clone(),
                move |line: ReadSignal<String>, _| {
                    line_text(
                        layout,
                        "nsh-file-occupation-failure",
                        move || line.with(|value| value.clone()),
                        false,
                    )
                },
            );
            let scan_rows = each(
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .map(|view| view.scan.clone())
                            .unwrap_or_default()
                    })
                },
                |line: &String| line.clone(),
                move |line: ReadSignal<String>, _| {
                    line_text(
                        layout,
                        "nsh-file-occupation-scan",
                        move || line.with(|value| value.clone()),
                        false,
                    )
                },
            );
            let title = text(t("file_occupation.title"))
                .test_id("nsh-file-occupation-title")
                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                .text_color(move || theme().foreground);
            let title = match layout {
                FileOccupationLayout::Points => title,
                FileOccupationLayout::Cells { height, .. } => title.h(height),
            };
            let matches_view = view()
                .test_id("nsh-file-occupation-matches")
                .flex_col()
                .min_w_0()
                .gap(layout.row_spacing())
                .child(matches);
            let failures_view = view()
                .test_id("nsh-file-occupation-failures")
                .flex_col()
                .min_w_0()
                .gap(layout.row_spacing())
                .child(failures);
            let scan_view = view()
                .test_id("nsh-file-occupation-scan-summary")
                .flex_col()
                .min_w_0()
                .gap(layout.row_spacing())
                .child(scan_rows);
            let content = match layout {
                FileOccupationLayout::Points => surface_card()
                    .p(px(SPACE_6.0))
                    .gap(px(SPACE_4.0))
                    .child(summary)
                    .child(no_match)
                    .child(matches_view)
                    .child(failures_view),
                FileOccupationLayout::Cells { .. } => view()
                    .min_w_0()
                    .flex_col()
                    .child(summary)
                    .child(no_match)
                    .child(matches_view)
                    .child(failures_view),
            };
            let scan_card = match layout {
                FileOccupationLayout::Points => surface_subcard()
                    .p(px(SPACE_6.0))
                    .gap(px(SPACE_4.0))
                    .child(scan_view),
                FileOccupationLayout::Cells { .. } => scan_view,
            };
            view()
                .test_id("nsh-file-occupation")
                .flex_col()
                .min_w_0()
                .gap(layout.column_gap())
                .child(title)
                .child(path_input)
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .min_w_0()
                        .gap(layout.row_gap())
                        .child(scope_exact)
                        .child(scope_directory)
                        .child(ghosts_toggle),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .min_w_0()
                        .gap(layout.row_gap())
                        .child(scan)
                        .child(ghost_audit)
                        .child(close),
                )
                .child(status)
                .child(content)
                .child(scan_card)
        },
    )
}
