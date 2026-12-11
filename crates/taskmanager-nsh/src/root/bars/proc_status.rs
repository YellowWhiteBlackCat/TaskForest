//! Applications process-status filter bar: segmented pills over the
//! shell-owned `ProcessStatusFilter` vocabulary (GPUI parity).

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_shell::ProcessStatusFilter;

use super::publish;
use crate::bridge::{PageKind, ProcRow, SharedSession, ViewModel, borrow_session};

/// Status-filter pills over the Applications list (shell-owned filter
/// vocabulary; labels are the owner's localized strings).
pub(crate) fn proc_status_filter_rows(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let row_model = bar_model;
    when(move || row_model.get().page == PageKind::Applications, {
        let list_model = bar_model;
        let press_session_outer = bar_session.clone();
        let columns_session_outer = bar_session.clone();
        move || {
            let press_session = press_session_outer.clone();
            let columns_press_session = columns_session_outer.clone();
            view()
                .flex_row()
                .gap_2()
                .child(each(
                    move || ProcessStatusFilter::ALL.to_vec(),
                    |filter| filter.key().to_owned(),
                    move |item: ReadSignal<ProcessStatusFilter>, _index: ReadSignal<usize>| {
                        let press_session = press_session.clone();
                        nsh_base::button()
                            .on_press({
                                let press_session = press_session.clone();
                                move || {
                                    let filter = item.get();
                                    {
                                        let mut guard = borrow_session(&press_session);
                                        guard.set_process_status_filter(filter);
                                    }
                                    publish(&press_session, bar_model, bar_rows, bar_search);
                                }
                            })
                            .child(
                                text(move || {
                                    let filter = item.get();
                                    let marker =
                                        if list_model.get().proc_status_filter == filter.key() {
                                            "▸ "
                                        } else {
                                            ""
                                        };
                                    format!("{marker}{}", filter.label())
                                })
                                .text_color(move || theme().foreground),
                            )
                    },
                ))
                .child(
                    nsh_base::button()
                        .on_press({
                            let press_session = columns_press_session.clone();
                            move || {
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.open_columns();
                                }
                                publish(&press_session, bar_model, bar_rows, bar_search);
                            }
                        })
                        .child(
                            text(t("proc.choose_columns")).text_color(move || theme().foreground),
                        ),
                )
        }
    })
}
