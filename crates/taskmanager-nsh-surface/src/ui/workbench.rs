//! Competitive-parity workbench inspector shared by the NSH hosts.
//!
//! The component renders only the shared registry and presentation rows:
//! capability selectors, the selected typed projection, the planned platform
//! posture matrix and the existing diagnostic-report entry. It never invents a
//! runtime source, detail or zero for an unavailable capability.

use std::rc::Rc;

use nsh_base::{ButtonElement, theme};
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::{parity_capability_label, t};
use taskmanager_application::parity_workbench::ParityCapability;
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, FONT_WEIGHT_MEDIUM, SPACE_4, SPACE_6};

use crate::bridge::workbench::{WorkbenchAction, WorkbenchView};
use crate::ui::primitives::{
    font_weight, pill_button, style_action_button, surface_card, surface_subcard,
};

type Model = Memo<Option<WorkbenchView>>;
type Dispatch = Rc<dyn Fn(WorkbenchAction)>;

/// Host geometry: desktop uses point spacing and cards; the terminal host
/// uses one cell row per control and lets its scroll viewport bound the panel.
#[derive(Clone, Copy)]
pub enum WorkbenchLayout {
    Points,
    Cells { columns: Memo<u16>, height: Points },
}

impl WorkbenchLayout {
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

fn selected_is(model: Model, capability: ParityCapability) -> impl Fn() -> bool + Copy + 'static {
    move || {
        model.with(|view| {
            view.as_ref()
                .and_then(WorkbenchView::selected_capability)
                .is_some_and(|row| row.capability == capability)
        })
    }
}

fn capability_button(
    model: Model,
    run: &Dispatch,
    capability: ParityCapability,
    layout: WorkbenchLayout,
) -> ButtonElement {
    let dispatch = run.clone();
    let selected = selected_is(model, capability);
    match layout {
        WorkbenchLayout::Points => pill_button(
            move || parity_capability_label(capability).to_owned(),
            selected,
        )
        .test_id(&format!(
            "nsh-workbench-capability-{}",
            capability.stable_code()
        ))
        .on_press(move || dispatch(WorkbenchAction::Select(capability))),
        WorkbenchLayout::Cells { height, .. } => nsh_base::button()
            .test_id(&format!(
                "nsh-workbench-capability-{}",
                capability.stable_code()
            ))
            .h(height)
            .flex_shrink_0()
            .selected(selected)
            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
            .on_press(move || dispatch(WorkbenchAction::Select(capability)))
            .child(
                text(move || {
                    let label = parity_capability_label(capability);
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

fn action_button(
    id: &'static str,
    label: impl Fn() -> String + 'static,
    run: &Dispatch,
    action: WorkbenchAction,
    layout: WorkbenchLayout,
) -> ButtonElement {
    let dispatch = run.clone();
    let label = Rc::new(label);
    let button = nsh_base::button()
        .test_id(id)
        .on_press(move || dispatch(action));
    match layout {
        WorkbenchLayout::Points => style_action_button(button).px(px(10.0)).child(
            text(move || label())
                .number_of_lines(1)
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().foreground),
        ),
        WorkbenchLayout::Cells { height, .. } => button.h(height).flex_shrink_0().child(
            text(move || format!("[{}]", label()))
                .number_of_lines(1)
                .text_color(move || theme().foreground),
        ),
    }
}

fn row_line(layout: WorkbenchLayout, value: impl Fn() -> String + 'static) -> Text {
    let body = text(value)
        .test_id("nsh-workbench-row")
        .min_w_0()
        .number_of_lines(1)
        .text_color(move || theme().foreground);
    match layout {
        WorkbenchLayout::Points => body.truncate(),
        WorkbenchLayout::Cells { height, .. } => body.h(height),
    }
}

/// The workbench inspector body. Mounted only while the workbench bar is the
/// active frontend-local surface; otherwise it projects no child.
pub fn workbench_panel(
    model: Model,
    layout: WorkbenchLayout,
    apply: impl Fn(WorkbenchAction) + 'static,
) -> impl IntoElement {
    let run: Dispatch = Rc::new(apply);
    when(
        move || model.with(Option::is_some),
        move || {
            let mut selectors = view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .min_w_0()
                .gap(layout.row_gap());
            for capability in ParityCapability::ALL {
                selectors = selectors.child(capability_button(model, &run, capability, layout));
            }
            let previous = action_button(
                "nsh-workbench-previous",
                || t("leaderboard.previous").to_owned(),
                &run,
                WorkbenchAction::Previous,
                layout,
            );
            let next = action_button(
                "nsh-workbench-next",
                || t("leaderboard.next").to_owned(),
                &run,
                WorkbenchAction::Next,
                layout,
            );
            // The terminal host declares the interactive diagnostic-bundle
            // modal Unsupported (CLI export covers terminal diagnostics), so
            // the cell workbench keeps the reachable shared actions only.
            let diagnostic = when(move || matches!(layout, WorkbenchLayout::Points), {
                let dispatch = run.clone();
                move || {
                    action_button(
                        "nsh-workbench-diagnostic",
                        || t("diagnostics.action").to_owned(),
                        &dispatch,
                        WorkbenchAction::OpenDiagnostic,
                        layout,
                    )
                }
            });
            let open_file_occupation = when(
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .and_then(WorkbenchView::selected_capability)
                            .is_some_and(|row| {
                                row.capability == ParityCapability::FileOccupationAudit
                            })
                    })
                },
                {
                    let dispatch = run.clone();
                    move || {
                        action_button(
                            "nsh-workbench-open-file-occupation",
                            || t("file_occupation.workflow").to_owned(),
                            &dispatch,
                            WorkbenchAction::OpenFileOccupation,
                            layout,
                        )
                    }
                },
            );
            let open_port_browser = when(
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .and_then(WorkbenchView::selected_capability)
                            .is_some_and(|row| {
                                row.capability == ParityCapability::PortConnectionBrowser
                            })
                    })
                },
                {
                    let dispatch = run.clone();
                    move || {
                        action_button(
                            "nsh-workbench-open-port-browser",
                            || t("port_browser.workflow").to_owned(),
                            &dispatch,
                            WorkbenchAction::OpenPortBrowser,
                            layout,
                        )
                    }
                },
            );
            let projection_rows = each(
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .and_then(WorkbenchView::selected_capability)
                            .map(|row| row.rows.clone())
                            .unwrap_or_default()
                    })
                },
                |line: &String| line.clone(),
                move |line: ReadSignal<String>, _| {
                    row_line(layout, move || line.with(|value| value.clone()))
                },
            );
            let platform_rows = each(
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .and_then(WorkbenchView::selected_capability)
                            .map(|row| row.platform_rows.clone())
                            .unwrap_or_default()
                    })
                },
                |line: &String| line.clone(),
                move |line: ReadSignal<String>, _| {
                    row_line(layout, move || line.with(|value| value.clone()))
                },
            );
            let title = text(t("workbench.title"))
                .test_id("nsh-workbench-title")
                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                .text_color(move || theme().foreground);
            let title = match layout {
                WorkbenchLayout::Points => title,
                WorkbenchLayout::Cells { height, .. } => title.h(height),
            };
            let detail = view()
                .test_id("nsh-workbench-detail")
                .flex_col()
                .min_w_0()
                .gap(layout.row_spacing())
                .child(projection_rows);
            let platform_title = text(t("workbench.platform_scope"))
                .test_id("nsh-workbench-platform-title")
                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                .text_color(move || theme().muted_foreground);
            let platform_title = match layout {
                WorkbenchLayout::Points => platform_title,
                WorkbenchLayout::Cells { height, .. } => platform_title.h(height),
            };
            let platform = view()
                .test_id("nsh-workbench-platform")
                .flex_col()
                .min_w_0()
                .gap(layout.row_spacing())
                .child(platform_rows);
            let card = match layout {
                WorkbenchLayout::Points => surface_card()
                    .p(px(SPACE_6.0))
                    .gap(px(SPACE_4.0))
                    .child(detail)
                    .child(
                        surface_subcard()
                            .p(px(SPACE_6.0))
                            .gap(px(SPACE_4.0))
                            .child(platform_title)
                            .child(platform),
                    ),
                WorkbenchLayout::Cells { .. } => view()
                    .min_w_0()
                    .flex_col()
                    .child(detail)
                    .child(platform_title)
                    .child(platform),
            };
            view()
                .test_id("nsh-workbench")
                .flex_col()
                .min_w_0()
                .gap(layout.column_gap())
                .child(title)
                .child(selectors)
                .child(card)
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .min_w_0()
                        .gap(layout.row_gap())
                        .child(previous)
                        .child(next)
                        .child(diagnostic)
                        .child(open_file_occupation)
                        .child(open_port_browser),
                )
        },
    )
}
