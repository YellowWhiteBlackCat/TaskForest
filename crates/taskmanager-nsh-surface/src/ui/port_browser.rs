//! Port/connection browser workflow inspector shared by the NSH hosts.
//!
//! The panel renders only shared presentation rows over the DIAG-0904
//! socket-inventory snapshot: port/process/address/state filters, query/listener
//! mode, explicit Scan/Close actions, typed status, bounded rows, failures and a
//! confirmed-no-match marker.

use std::rc::Rc;

use nsh_base::{ButtonElement, theme};
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, FONT_WEIGHT_MEDIUM, SPACE_4, SPACE_6};

use crate::bridge::port_browser::{PortBrowserAction, PortBrowserMode, PortBrowserView};
use crate::ui::primitives::{
    font_weight, pill_button, style_action_button, surface_card, surface_subcard,
};

type Model = Memo<Option<PortBrowserView>>;
type Dispatch = Rc<dyn Fn(PortBrowserAction)>;

/// Host geometry: desktop uses point spacing and cards; the terminal host
/// uses one cell row per control and lets its scroll viewport bound the panel.
#[derive(Clone, Copy)]
pub enum PortBrowserLayout {
    Points,
    Cells { columns: Memo<u16>, height: Points },
}

impl PortBrowserLayout {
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

fn button_label(label: impl Fn() -> String + 'static, layout: PortBrowserLayout) -> Text {
    let label = Rc::new(label);
    match layout {
        PortBrowserLayout::Points => text(move || label())
            .number_of_lines(1)
            .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
            .text_color(move || theme().foreground),
        PortBrowserLayout::Cells { .. } => text(move || format!("[{}]", label()))
            .number_of_lines(1)
            .text_color(move || theme().foreground),
    }
}

fn action_button(
    id: &'static str,
    label: impl Fn() -> String + 'static,
    run: &Dispatch,
    action: PortBrowserAction,
    layout: PortBrowserLayout,
) -> ButtonElement {
    let dispatch = run.clone();
    let button = nsh_base::button()
        .test_id(id)
        .on_press(move || dispatch(action.clone()));
    match layout {
        PortBrowserLayout::Points => style_action_button(button)
            .px(px(10.0))
            .child(button_label(label, layout)),
        PortBrowserLayout::Cells { height, .. } => button
            .h(height)
            .flex_shrink_0()
            .child(button_label(label, layout)),
    }
}

fn mode_button(
    model: Model,
    run: &Dispatch,
    mode: PortBrowserMode,
    label_key: &'static str,
    id: &'static str,
    layout: PortBrowserLayout,
) -> ButtonElement {
    let dispatch = run.clone();
    match layout {
        PortBrowserLayout::Points => pill_button(
            move || t(label_key).to_owned(),
            move || model.with(|view| view.as_ref().is_some_and(|view| view.mode == mode)),
        )
        .test_id(id)
        .on_press(move || dispatch(PortBrowserAction::SetMode(mode))),
        PortBrowserLayout::Cells { height, .. } => {
            let selected =
                move || model.with(|view| view.as_ref().is_some_and(|view| view.mode == mode));
            nsh_base::button()
                .test_id(id)
                .h(height)
                .flex_shrink_0()
                .selected(selected)
                .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                .on_press(move || dispatch(PortBrowserAction::SetMode(mode)))
                .child(
                    text(move || {
                        let label = t(label_key);
                        if selected() {
                            format!("▸ [{label}]")
                        } else {
                            format!("[{label}]")
                        }
                    })
                    .number_of_lines(1)
                    .text_color(move || theme().foreground),
                )
        }
    }
}

fn line_text(
    layout: PortBrowserLayout,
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
        PortBrowserLayout::Points => body.truncate(),
        PortBrowserLayout::Cells { height, .. } => body.h(height),
    }
}

pub fn port_browser_panel(
    model: Model,
    layout: PortBrowserLayout,
    apply: impl Fn(PortBrowserAction) + 'static,
) -> impl IntoElement {
    let run: Dispatch = Rc::new(apply);
    when(
        move || model.with(Option::is_some),
        move || {
            let query_mode = mode_button(
                model,
                &run,
                PortBrowserMode::Query,
                "port_browser.mode_query",
                "nsh-port-browser-mode-query",
                layout,
            );
            let listeners_mode = mode_button(
                model,
                &run,
                PortBrowserMode::Listeners,
                "port_browser.mode_listeners",
                "nsh-port-browser-mode-listeners",
                layout,
            );
            let scan = action_button(
                "nsh-port-browser-scan",
                || t("port_browser.scan").to_owned(),
                &run,
                PortBrowserAction::Scan,
                layout,
            );
            let disconnect = {
                let dispatch = run.clone();
                when(
                    move || {
                        model.with(|view| view.as_ref().is_some_and(|view| view.can_disconnect))
                    },
                    move || {
                        action_button(
                            "nsh-port-browser-disconnect",
                            || t("port_browser.disconnect").to_owned(),
                            &dispatch,
                            PortBrowserAction::DisconnectSelected,
                            layout,
                        )
                    },
                )
            };
            let close = action_button(
                "nsh-port-browser-close",
                || t("common.close").to_owned(),
                &run,
                PortBrowserAction::Close,
                layout,
            );
            let port_input = nsh_base::input()
                .test_id("nsh-port-browser-port")
                .value(move || {
                    model.with(|view| {
                        view.as_ref()
                            .map(|view| view.port.clone())
                            .unwrap_or_default()
                    })
                })
                .placeholder(t("port_browser.port_placeholder"))
                .on_change({
                    let dispatch = run.clone();
                    move |text: &str| dispatch(PortBrowserAction::SetPort(text.to_owned()))
                });
            let port_input = match layout {
                PortBrowserLayout::Points => port_input,
                PortBrowserLayout::Cells { height, .. } => port_input.h(height),
            };
            let process_input = nsh_base::input()
                .test_id("nsh-port-browser-process")
                .value(move || {
                    model.with(|view| {
                        view.as_ref()
                            .map(|view| view.process.clone())
                            .unwrap_or_default()
                    })
                })
                .placeholder(t("port_browser.process_placeholder"))
                .on_change({
                    let dispatch = run.clone();
                    move |text: &str| dispatch(PortBrowserAction::SetProcess(text.to_owned()))
                });
            let process_input = match layout {
                PortBrowserLayout::Points => process_input,
                PortBrowserLayout::Cells { height, .. } => process_input.h(height),
            };
            let address_input = nsh_base::input()
                .test_id("nsh-port-browser-address")
                .value(move || {
                    model.with(|view| {
                        view.as_ref()
                            .map(|view| view.address.clone())
                            .unwrap_or_default()
                    })
                })
                .placeholder(t("port_browser.address_placeholder"))
                .on_change({
                    let dispatch = run.clone();
                    move |text: &str| dispatch(PortBrowserAction::SetAddress(text.to_owned()))
                });
            let address_input = match layout {
                PortBrowserLayout::Points => address_input,
                PortBrowserLayout::Cells { height, .. } => address_input.h(height),
            };
            let state_input = nsh_base::input()
                .test_id("nsh-port-browser-state")
                .value(move || {
                    model.with(|view| {
                        view.as_ref()
                            .map(|view| view.state.clone())
                            .unwrap_or_default()
                    })
                })
                .placeholder(t("port_browser.state_placeholder"))
                .on_change({
                    let dispatch = run.clone();
                    move |text: &str| dispatch(PortBrowserAction::SetState(text.to_owned()))
                });
            let state_input = match layout {
                PortBrowserLayout::Points => state_input,
                PortBrowserLayout::Cells { height, .. } => state_input.h(height),
            };
            let status = line_text(
                layout,
                "nsh-port-browser-status",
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
                "nsh-port-browser-summary",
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
                        "nsh-port-browser-no-match",
                        || t("port_browser.confirmed_no_match").to_owned(),
                        true,
                    )
                },
            );
            let rows = each(
                move || {
                    model.with(|view| {
                        view.as_ref()
                            .map(|view| view.rows.iter().cloned().enumerate().collect::<Vec<_>>())
                            .unwrap_or_default()
                    })
                },
                |(index, _): &(usize, String)| *index,
                {
                    let dispatch = run.clone();
                    move |item: ReadSignal<(usize, String)>, _: ReadSignal<usize>| {
                        let dispatch = dispatch.clone();
                        let selected = move || {
                            item.with(|(index, _)| {
                                model.with(|view| {
                                    view.as_ref()
                                        .is_some_and(|view| view.selected == Some(*index))
                                })
                            })
                        };
                        let label = move || {
                            item.with(|(index, line)| {
                                let is_selected = model.with(|view| {
                                    view.as_ref()
                                        .is_some_and(|view| view.selected == Some(*index))
                                });
                                if is_selected {
                                    format!("▸ {line}")
                                } else {
                                    format!("  {line}")
                                }
                            })
                        };
                        let button = nsh_base::button()
                            .test_id("nsh-port-browser-row")
                            .selected(selected)
                            .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                            .on_press(move || {
                                dispatch(PortBrowserAction::SelectRow(
                                    item.with(|(index, _)| *index),
                                ))
                            });
                        match layout {
                            PortBrowserLayout::Points => style_action_button(button)
                                .w_full()
                                .px(px(6.0))
                                .child(line_text(
                                    layout,
                                    "nsh-port-browser-row-text",
                                    label,
                                    false,
                                )),
                            PortBrowserLayout::Cells { height, .. } => {
                                button.h(height).flex_shrink_0().child(line_text(
                                    layout,
                                    "nsh-port-browser-row-text",
                                    label,
                                    false,
                                ))
                            }
                        }
                    }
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
                        "nsh-port-browser-failure",
                        move || line.with(|value| value.clone()),
                        false,
                    )
                },
            );
            let title = text(t("port_browser.title"))
                .test_id("nsh-port-browser-title")
                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                .text_color(move || theme().foreground);
            let title = match layout {
                PortBrowserLayout::Points => title,
                PortBrowserLayout::Cells { height, .. } => title.h(height),
            };
            let rows_view = view()
                .test_id("nsh-port-browser-rows")
                .flex_col()
                .min_w_0()
                .gap(layout.row_spacing())
                .child(rows);
            let failures_view = view()
                .test_id("nsh-port-browser-failures")
                .flex_col()
                .min_w_0()
                .gap(layout.row_spacing())
                .child(failures);
            let content = match layout {
                PortBrowserLayout::Points => surface_card()
                    .p(px(SPACE_6.0))
                    .gap(px(SPACE_4.0))
                    .child(summary)
                    .child(no_match)
                    .child(rows_view)
                    .child(failures_view),
                PortBrowserLayout::Cells { .. } => view()
                    .min_w_0()
                    .flex_col()
                    .child(summary)
                    .child(no_match)
                    .child(rows_view)
                    .child(failures_view),
            };
            let hint = match layout {
                PortBrowserLayout::Points => {
                    surface_subcard().p(px(SPACE_6.0)).gap(px(SPACE_4.0)).child(
                        text(t("port_browser.workflow"))
                            .test_id("nsh-port-browser-hint")
                            .text_color(move || theme().muted_foreground),
                    )
                }
                PortBrowserLayout::Cells { height, .. } => view().min_w_0().child(
                    text(t("port_browser.workflow"))
                        .test_id("nsh-port-browser-hint")
                        .h(height)
                        .number_of_lines(1)
                        .text_color(move || theme().muted_foreground),
                ),
            };
            view()
                .test_id("nsh-port-browser")
                .flex_col()
                .min_w_0()
                .gap(layout.column_gap())
                .child(title)
                .child(port_input)
                .child(process_input)
                .child(address_input)
                .child(state_input)
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .min_w_0()
                        .gap(layout.row_gap())
                        .child(query_mode)
                        .child(listeners_mode),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .min_w_0()
                        .gap(layout.row_gap())
                        .child(scan)
                        .child(disconnect)
                        .child(close),
                )
                .child(status)
                .child(content)
                .child(hint)
        },
    )
}
