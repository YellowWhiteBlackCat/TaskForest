//! The Applications viewport. Only the current page is formatted in the
//! shared bridge; within that page NSH mounts just the rows on screen.
//! The header and body share one horizontal origin and resolved width.

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::columns::{
    ColumnBand, NAME_TOKEN, table_band_inset, table_width,
};
use taskmanager_nsh_surface::bridge::{
    ColView, MAX_ROWS, ProcRow, ProcessView, Session, borrow_session,
};
use taskmanager_nsh_surface::ui::primitives::{
    chrome_metrics_context, read_metrics, style_pill_button,
};
use taskmanager_nsh_surface::ui::process_tree::process_tree_switch;

use super::ShellUi;
use super::rows::proc_row;
use super::sort_header::header_row;

#[derive(Clone)]
pub(super) struct Table {
    pub ui: ShellUi,
    /// The visible column set with its resolved widths. The identity
    /// column's width is the FLEXED one: it is computed against the
    /// measured band, so a band that fits never scrolls.
    pub columns: Memo<Vec<ColView>>,
    pub gray_zero: Memo<bool>,
}

impl Table {
    fn drag(&self, action: impl FnOnce(&mut Session)) {
        if borrow_session(&self.ui.session).column_drag_active() {
            self.ui.dispatch(action);
        }
    }

    /// The total painted width of the band: the marker cell, every column's
    /// own width, the gaps and the CPU column's trend span.
    fn band_width(&self) -> f32 {
        let columns = self.columns.get();
        table_width(&columns)
    }
}

pub(super) fn applications_table(ui: ShellUi) -> impl IntoElement {
    let model = ui.model;
    // The measured band: the table slot's own width. It is the ONE elastic
    // number the page reports, and the shared column layout turns it into
    // the identity column's width.
    let measured = signal(0.0_f32);
    let columns = computed(move || {
        let columns = model.with(|vm| vm.columns.clone());
        let available = measured.get() - table_band_inset();
        if available <= 0.0 {
            // Before the first measurement the content floors stand: a
            // column set is never wider than its floors.
            return columns;
        }
        let band = ColumnBand::of(&columns);
        let name = band.name_width(available);
        columns
            .into_iter()
            .map(|column| {
                if column.token == NAME_TOKEN {
                    ColView {
                        width: name,
                        ..column
                    }
                } else {
                    column
                }
            })
            .collect()
    });
    let table = Table {
        ui: ui.clone(),
        columns,
        gray_zero: computed(move || model.with(|vm| vm.gray_zero_values)),
    };
    let drag = table.clone();
    let release = table.clone();
    let cancel = table.clone();

    let header = table.clone();
    let list = table.clone();
    view()
        .test_id("nsh-process-table")
        .flex_1()
        .min_h_0()
        .min_w_0()
        // The table band is the elastic slot: report its real width once per
        // resize so the shared column layout can spend it on the identity
        // column instead of leaving the last column clipped.
        .on_layout(move |bounds: &Bounds<Points>| {
            measured.set(bounds.size.width.0);
        })
        .on_mouse_move(move |event: &MouseEvent| {
            if event.pressed_button.is_some() {
                drag.drag(|session| session.drag_col_to(event.page_position.x.0));
            } else {
                drag.drag(Session::cancel_col_drag);
            }
        })
        .on_mouse_up(move |_: &MouseEvent| release.drag(Session::end_col_drag))
        .on_mouse_leave(move |_: &MouseEvent| cancel.drag(Session::cancel_col_drag))
        .child(
            scroll()
                .test_id("nsh-process-list")
                .horizontal()
                .flex_1()
                .min_h_0()
                .rounded_lg()
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .shadow_sm()
                .overflow_hidden()
                .child(
                    view()
                        .flex_col()
                        .flex_none()
                        .h_full()
                        .w(move || px(table.band_width()))
                        .child(header_row(header))
                        .child(process_list(list)),
                ),
        )
}

fn process_list(table: Table) -> impl IntoElement {
    let rows = table.ui.rows;
    let frame = table.ui.frame;
    let model = table.ui.model;
    let list_ref = element_ref();
    let visible = stored(None::<(usize, usize)>);
    // Depend on selection, not on generation or CPU samples. A live
    // update must not yank the viewport away from a manual wheel scroll.
    let focus = computed(move || {
        rows.with(|items| {
            items
                .iter()
                .enumerate()
                .find(|(_, row)| row.focused)
                .map(|(local, row)| (local, row.index, row.mount_key()))
        })
    });
    let initial = focus.get_untracked().map_or(0, |(local, _, _)| local);
    effect(move || {
        let Some((local, _, _)) = focus.get() else {
            return;
        };
        let align = match visible.get() {
            Some((first, last)) if (first..=last).contains(&local) => return,
            Some((_, last)) if local > last => 1.0,
            _ => 0.0,
        };
        if let Ok(index) = u32::try_from(local) {
            list_ref.scroll_to_index(index, Percentage(align), px(0.0), false);
        }
    });

    list(
        move || rows.with(Vec::len),
        move |at| proc_row(table.clone(), at),
    )
    .test_id("nsh-process-rows")
    .role(move || {
        if model.with(|vm| vm.process_view == ProcessView::Tree) {
            AccessibilityRole::Tree
        } else {
            AccessibilityRole::Table
        }
    })
    .element_ref(&list_ref)
    .key_at(move |i| rows.with(|items| items.get(i).map(ProcRow::mount_key)))
    .initial_scroll_index(initial)
    .estimated_item_size(move || px(frame.get().table_row))
    .viewability(Viewability {
        item_visible_threshold: Some(Percentage(1.0)),
        ..Viewability::default()
    })
    .on_viewable_items_change(move |items: &ViewableItems| {
        visible.replace(items.viewable);
    })
    .flex_1()
    .min_h_0()
}

/// A frame starts at a global filtered offset in either projection.
/// Keep the button state, range and callbacks bound to the same owner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Pager {
    Processes,
    Inventory,
}

impl Pager {
    fn advance(self, session: &mut Session, forward: bool) {
        match self {
            Self::Processes => session.page_processes(forward),
            Self::Inventory => {
                session.navigate_inventory(if forward { "PageDown" } else { "PageUp" }, MAX_ROWS);
            }
        }
    }
}

pub(super) fn page_controls(ui: ShellUi, pager: Pager) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    let model = ui.model;
    let frame = ui.frame;
    let page = computed(move || {
        model.with(|vm| match pager {
            Pager::Processes => vm.process_page,
            Pager::Inventory => vm.list_page,
        })
    });
    let previous = ui.clone();
    let next = ui.clone();
    let mode = ui.clone();
    scroll().horizontal().flex_shrink_0().min_w_0().child(
        view()
            .flex_row()
            .items_center()
            .gap_2()
            .min_h(move || px(frame.get().control))
            .child(when(
                move || pager == Pager::Processes,
                move || {
                    let mode = mode.clone();
                    style_pill_button(
                        process_tree_switch(
                            move || model.with(|vm| vm.process_view),
                            move || mode.dispatch(Session::toggle_process_view),
                        ),
                        || false,
                    )
                    .px_2()
                    .py(px(2.0))
                    .flex_shrink_0()
                    .text_size(move || read_metrics(metrics).caption_font)
                    .text_color(move || theme().foreground)
                },
            ))
            .child(
                text(move || {
                    let page = page.get();
                    let first = if page.total == 0 { 0 } else { page.start + 1 };
                    format!(
                        "{} {first}–{} / {}",
                        t("proc.focus_visible"),
                        page.end(),
                        page.total
                    )
                })
                .tabular_nums()
                .text_color(move || theme().foreground),
            )
            .child(when(
                move || page.get().has_previous() || page.get().has_next(),
                move || {
                    let back = previous.clone();
                    let forward = next.clone();
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            nsh_base::button()
                                .test_id(match pager {
                                    Pager::Processes => "nsh-process-previous",
                                    Pager::Inventory => "nsh-list-previous",
                                })
                                .disabled(move || !page.get().has_previous())
                                .on_press(move || {
                                    back.dispatch(|session| pager.advance(session, false))
                                })
                                .child(text(t("prop.previous_page")).px_2().py_1().text_color(
                                    move || {
                                        if page.get().has_previous() {
                                            theme().foreground
                                        } else {
                                            theme().muted_foreground
                                        }
                                    },
                                )),
                        )
                        .child(
                            nsh_base::button()
                                .test_id(match pager {
                                    Pager::Processes => "nsh-process-next",
                                    Pager::Inventory => "nsh-list-next",
                                })
                                .disabled(move || !page.get().has_next())
                                .on_press(move || {
                                    forward.dispatch(|session| pager.advance(session, true))
                                })
                                .child(text(t("prop.next_page")).px_2().py_1().text_color(
                                    move || {
                                        if page.get().has_next() {
                                            theme().foreground
                                        } else {
                                            theme().muted_foreground
                                        }
                                    },
                                )),
                        )
                },
            ))
            .child(when(
                move || pager == Pager::Processes && page.get().selected_count > 1,
                move || {
                    let clear = ui.clone();
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(move || {
                                t("proc.batch_selected")
                                    .replace("{count}", &page.get().selected_count.to_string())
                            })
                            .text_color(move || theme().primary),
                        )
                        .child(
                            nsh_base::button()
                                .test_id("nsh-process-clear")
                                .on_press(move || clear.dispatch(Session::clear_process_selection))
                                .child(
                                    text(t("proc.clear_selection"))
                                        .px_2()
                                        .py_1()
                                        .text_color(move || theme().foreground),
                                ),
                        )
                },
            ))
            .child(
                text(move || model.with(|vm| vm.sort_text.clone()))
                    .text_color(move || theme().muted_foreground),
            ),
    )
}
