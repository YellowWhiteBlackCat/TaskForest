//! One Saved Views control tree for both native NSH viewports. The terminal
//! spends complete cells and accepts pasted text through the native editor;
//! desktop clipboard transport stays in the desktop host.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::{ButtonElement, button, theme};
use nsh_core::element::{PasteBehavior, PasteEvent, input};
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_theme::tokens::FONT_WEIGHT_HEADER;
use zhuge_ui_core::row_page::RowPage;

use crate::bridge::{SavedViewRowView, SavedViewsAction, SavedViewsDocument, SavedViewsLease};
use crate::snapshot::cells::clip;
use crate::ui::primitives::surface_card_plain;

#[derive(Clone, Copy)]
pub enum SavedViewsLayout {
    Points,
    Cells {
        columns: Memo<u16>,
        rows: Memo<u16>,
        height: Points,
    },
}

type Model = Memo<Option<Arc<SavedViewsDocument>>>;

pub fn saved_views(
    model: Model,
    layout: SavedViewsLayout,
    on_action: impl Fn(SavedViewsAction) + 'static,
) -> impl IntoElement {
    let ui = SavedViews {
        model,
        layout,
        send: Rc::new(on_action),
    };
    when(move || model.with(Option::is_some), move || ui.panel())
}

/// Do not act on a selected card when the terminal is too short to display
/// a single complete card. Save/import/export shortcuts remain reachable.
#[must_use]
pub fn review_fits(doc: &SavedViewsDocument, columns: u16, rows: u16) -> bool {
    columns >= 12 && cell_capacity(doc, columns, rows) > 0
}

fn separate_control_lines(columns: u16) -> bool {
    columns < 68
}

fn cell_capacity(doc: &SavedViewsDocument, columns: u16, rows: u16) -> usize {
    let reserved = 2 // heading, first action row
        + u16::from(separate_control_lines(columns))
        + u16::from(doc.notice.is_some() || doc.transfer_feedback.is_some());
    usize::from(rows.saturating_sub(reserved) / 3)
}

#[derive(Clone)]
struct SavedViews {
    model: Model,
    layout: SavedViewsLayout,
    send: Rc<dyn Fn(SavedViewsAction)>,
}

impl SavedViews {
    fn panel(&self) -> impl IntoElement + use<> {
        let model = self.model;
        let ui = self.clone();
        let header = self.clone();
        let stage =
            computed(move || model.with(|doc| doc.as_ref().and_then(|doc| doc.import_lease())));
        let layout = self.layout;
        self.column()
            .test_id("nsh-saved-views")
            .child(when(
                move || !matches!(layout, SavedViewsLayout::Cells { rows, .. } if rows.get() < 2 && stage.get().is_some()),
                move || header.heading(),
            ))
            .child(dynamic(move || match stage.get() {
                Some(lease) => ui.import_stage(lease).into_element(),
                None => ui.review().into_element(),
            }))
    }

    fn heading(&self) -> View {
        let heading = view()
            .min_w_0()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .child(
                self.label(|| t("saved_views.title").to_owned())
                    .flex_1()
                    .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16)),
            );
        match self.layout {
            // The desktop inspector owns a fixed Close above its scroll, and
            // the action pills ride on the heading's line: one row carries the
            // page title and its controls instead of stacking two lines.
            SavedViewsLayout::Points => heading.child(self.controls()),
            SavedViewsLayout::Cells { .. } => heading.child(self.control(
                "nsh-saved-views-close",
                "common.close",
                "",
                SavedViewsAction::Close,
            )),
        }
    }

    fn review(&self) -> View {
        let ui = self.clone();
        let model = self.model;
        let layout = self.layout;
        let status = self.clone();
        let notice = move || {
            status.label(move || {
                model.with(|doc| {
                    doc.as_ref()
                        .and_then(|doc| {
                            doc.notice.clone().or_else(|| doc.transfer_feedback.clone())
                        })
                        .unwrap_or_default()
                })
            })
        };
        let body = match layout {
            SavedViewsLayout::Points => {
                // One info line carries the status notice and the help copy.
                let line = self.control_line().child(when(
                    move || {
                        model.with(|doc| {
                            doc.as_ref().is_some_and(|doc| {
                                doc.notice.is_some() || doc.transfer_feedback.is_some()
                            })
                        })
                    },
                    notice,
                ));
                self.column()
                    .child(line.child(self.label(|| t("saved_views.help").to_owned())))
            }
            SavedViewsLayout::Cells { .. } => self.column().child(self.controls()).child(when(
                move || {
                    model.with(|doc| {
                        doc.as_ref().is_some_and(|doc| {
                            doc.notice.is_some() || doc.transfer_feedback.is_some()
                        })
                    })
                },
                notice,
            )),
        };
        body.child(self.column().role(AccessibilityRole::List).child(each(
            move || {
                model.with(|doc| {
                    let Some(doc) = doc else {
                        return Vec::new();
                    };
                    match layout {
                        SavedViewsLayout::Points => doc.rows.clone(),
                        SavedViewsLayout::Cells { columns, rows, .. } => {
                            let columns = columns.get();
                            let rows = rows.get();
                            if !review_fits(doc, columns, rows) {
                                return Vec::new();
                            }
                            let capacity = cell_capacity(doc, columns, rows);
                            let focused = doc
                                .rows
                                .iter()
                                .position(|row| Some(row.id) == doc.selected)
                                .unwrap_or(0);
                            let page = RowPage::pin(
                                doc.rows.len(),
                                capacity,
                                focused.saturating_sub(capacity.saturating_sub(1)),
                            );
                            doc.rows
                                .iter()
                                .skip(page.first())
                                .take(page.len())
                                .cloned()
                                .collect()
                        }
                    }
                })
            },
            |row: &SavedViewRowView| row.id,
            move |row, _| ui.row(row),
        )))
    }

    fn controls(&self) -> impl IntoElement + use<> {
        let ui = self.clone();
        dynamic(move || {
            let save = ui.control(
                "nsh-saved-views-save",
                "saved_views.save_current",
                "F2",
                SavedViewsAction::SaveCurrent,
            );
            let import = ui.control(
                "nsh-saved-views-import",
                "common.import",
                "F6",
                SavedViewsAction::Import,
            );
            let export = ui.control(
                "nsh-saved-views-export",
                "common.export",
                "F5",
                SavedViewsAction::Export,
            );
            match ui.layout {
                SavedViewsLayout::Cells { columns, .. }
                    if separate_control_lines(columns.get()) =>
                {
                    ui.column().child(ui.control_line().child(save)).child(
                        ui.control_line()
                            .child(import.flex_1())
                            .child(export.flex_1()),
                    )
                }
                SavedViewsLayout::Cells { .. } => ui
                    .control_line()
                    .child(save.flex_1())
                    .child(import.flex_1())
                    .child(export.flex_1()),
                SavedViewsLayout::Points => {
                    ui.control_line().child(save).child(import).child(export)
                }
            }
        })
    }

    fn row(&self, row: ReadSignal<SavedViewRowView>) -> View {
        let id = row.with_untracked(|row| row.id);
        let model = self.model;
        let layout = self.layout;
        let selected =
            move || model.with(|doc| doc.as_ref().is_some_and(|doc| doc.selected == Some(id)));
        let send = self.send.clone();
        let title = match layout {
            SavedViewsLayout::Points => button()
                .test_id(&format!("nsh-saved-view-{id}"))
                .selected(selected)
                .on_press(move || send(SavedViewsAction::Select(id)))
                .flex_row()
                .items_center()
                .self_start()
                .min_w_0()
                .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                .child(
                    self.label(move || row.with(|row| row.title.clone()))
                        .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16)),
                ),
            SavedViewsLayout::Cells { .. } => self
                .style_control(
                    button()
                        .test_id(&format!("nsh-saved-view-{id}"))
                        .selected(selected)
                        .on_press(move || send(SavedViewsAction::Select(id))),
                )
                .child(self.label(move || {
                    row.with(|row| {
                        if selected() {
                            format!("› {}", row.title)
                        } else {
                            row.title.clone()
                        }
                    })
                })),
        };
        match layout {
            SavedViewsLayout::Points => surface_card_plain()
                .test_id(&format!("nsh-saved-view-card-{id}"))
                .role(AccessibilityRole::Option)
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .p_3()
                // A selectable row keeps its own hairline: the accent edge is
                // how the selection reads, and it is not the card's
                // elevation (which the shadow carries).
                .border_1()
                .border_color(move || {
                    if selected() {
                        theme().primary
                    } else {
                        theme().border
                    }
                })
                .bg(move || {
                    if selected() {
                        theme().secondary
                    } else {
                        theme().card
                    }
                })
                .child(
                    view()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(title)
                        .child(
                            self.label(move || row.with(|row| row.detail.clone()))
                                .text_color(move || theme().muted_foreground),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0()
                        .child(
                            self.label(move || row.with(|row| row.hidden_text.clone()))
                                .text_color(move || theme().muted_foreground),
                        )
                        .child(self.control(
                            &format!("nsh-saved-view-apply-{id}"),
                            "common.apply",
                            "",
                            SavedViewsAction::Apply(id),
                        ))
                        .child(when(move || !row.with(|row| row.built_in), {
                            let ui = self.clone();
                            move || {
                                ui.control(
                                    &format!("nsh-saved-view-remove-{id}"),
                                    "common.remove",
                                    "",
                                    SavedViewsAction::Remove(id),
                                )
                            }
                        })),
                ),
            SavedViewsLayout::Cells { .. } => {
                let actions = self
                    .control_line()
                    .child(
                        self.label(move || row.with(|row| row.hidden_text.clone()))
                            .flex_1(),
                    )
                    .child(self.control(
                        &format!("nsh-saved-view-apply-{id}"),
                        "common.apply",
                        "",
                        SavedViewsAction::Apply(id),
                    ));
                let actions = if row.with_untracked(|row| row.built_in) {
                    actions
                } else {
                    actions.child(self.control(
                        &format!("nsh-saved-view-remove-{id}"),
                        "common.remove",
                        "",
                        SavedViewsAction::Remove(id),
                    ))
                };
                self.column()
                    .test_id(&format!("nsh-saved-view-card-{id}"))
                    .role(AccessibilityRole::Option)
                    .child(title)
                    .child(self.label(move || row.with(|row| row.detail.clone())))
                    .child(actions)
            }
        }
    }

    fn import_stage(&self, lease: SavedViewsLease) -> View {
        let SavedViewsLayout::Cells {
            height,
            rows,
            columns,
        } = self.layout
        else {
            // Desktop reads the clipboard via the explicitly requested host
            // intent; the document persists only until that reply arrives.
            return self
                .column()
                .child(self.label(|| t("saved_views.paste_json").to_owned()));
        };
        let ui = self.clone();
        let submit = self.send.clone();
        // When resized down to one cell, the autofocus field retains that
        // cell and uses its localized placeholder. Nothing is armed behind
        // an empty terminal viewport.
        self.column()
            .child(when(
                move || rows.get() >= 3,
                move || ui.label(|| t("saved_views.paste_json").to_owned()),
            ))
            .child(when(
                move || rows.get() > 0 && columns.get() > 0,
                move || {
                    let submit = submit.clone();
                    input()
                        .test_id("nsh-saved-views-paste")
                        .label(SharedString::from(t("saved_views.paste_json")))
                        .placeholder(t("saved_views.paste_json").to_owned())
                        .auto_focus(true)
                        .paste_behavior(PasteBehavior::Report)
                        .h(height)
                        .min_w_0()
                        .on_paste(move |paste: &PasteEvent| {
                            submit(SavedViewsAction::ImportText(lease, paste.text.clone()));
                        })
                },
            ))
    }

    fn label(&self, value: impl Fn() -> String + 'static) -> Text {
        let label = match self.layout {
            SavedViewsLayout::Points => text(value),
            SavedViewsLayout::Cells {
                columns, height, ..
            } => text(move || clip(&value(), usize::from(columns.get())).into_owned())
                .h(height)
                .number_of_lines(1),
        };
        label.min_w_0().text_color(move || theme().foreground)
    }

    fn control(
        &self,
        id: &str,
        label: &'static str,
        shortcut: &'static str,
        action: SavedViewsAction,
    ) -> ButtonElement {
        let send = self.send.clone();
        let cells = matches!(self.layout, SavedViewsLayout::Cells { .. });
        self.style_control(button().test_id(id).on_press(move || send(action.clone())))
            .child(self.label(move || {
                if cells && !shortcut.is_empty() {
                    format!("{shortcut} {}", t(label))
                } else {
                    t(label).to_owned()
                }
            }))
    }

    fn style_control(&self, control: ButtonElement) -> ButtonElement {
        let control = control
            .min_w_0()
            .focus_visible(|s| s.border_1().border_color(move || theme().ring));
        match self.layout {
            SavedViewsLayout::Points => control
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().secondary),
            SavedViewsLayout::Cells { height, .. } => control.h(height).flex_shrink_0(),
        }
    }

    fn column(&self) -> View {
        let column = view().flex_col().min_w_0().flex_shrink_0();
        match self.layout {
            SavedViewsLayout::Points => column.gap_2(),
            SavedViewsLayout::Cells { .. } => column,
        }
    }

    fn control_line(&self) -> View {
        let line = view().flex_row().min_w_0().items_center().flex_shrink_0();
        match self.layout {
            SavedViewsLayout::Points => line.flex_wrap().gap_2(),
            SavedViewsLayout::Cells { columns, .. } => {
                line.gap(move || window().width / f32::from(columns.get().max(1)))
            }
        }
    }
}
