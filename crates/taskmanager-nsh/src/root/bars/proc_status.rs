//! Applications process-status filter bar: segmented pills over the
//! shell-owned `ProcessStatusFilter` vocabulary (GPUI parity).

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_shell::ProcessStatusFilter;

use super::publish;
use taskmanager_nsh_surface::bridge::{
    PageKind, ProcRow, SharedSession, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::primitives::{font_weight, style_pill_button};
use taskmanager_theme::tokens::FONT_WEIGHT_MEDIUM;

/// Status-filter pills over the Applications list (shell-owned filter
/// vocabulary; labels are the owner's localized strings).
pub(crate) fn proc_status_filter_rows(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let row_model = bar_model;
    when(
        move || row_model.with(|vm| vm.page == PageKind::Applications),
        {
            let active = computed(move || bar_model.with(|vm| vm.proc_status_filter.clone()));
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
                            let filter = item.get_untracked();
                            let is_active = move || active.with(|key| key == filter.key());
                            style_pill_button(
                                nsh_base::button()
                                    .test_id(&format!("nsh-process-status-{}", filter.key()))
                                    .selected(is_active)
                                    .on_press({
                                        let press_session = press_session.clone();
                                        move || {
                                            {
                                                let mut guard = borrow_session(&press_session);
                                                guard.set_process_status_filter(filter);
                                            }
                                            publish(
                                                &press_session,
                                                bar_model,
                                                bar_rows,
                                                bar_search,
                                            );
                                        }
                                    }),
                                is_active,
                            )
                            .child(
                                text(filter.label())
                                    .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                                    .text_color(move || {
                                        if is_active() {
                                            theme().primary_foreground
                                        } else {
                                            theme().foreground
                                        }
                                    }),
                            )
                        },
                    ))
                    .child(
                        style_pill_button(
                            nsh_base::button().test_id("proc.choose_columns").on_press({
                                let press_session = columns_press_session.clone();
                                move || {
                                    {
                                        let mut guard = borrow_session(&press_session);
                                        guard.open_columns();
                                    }
                                    publish(&press_session, bar_model, bar_rows, bar_search);
                                }
                            }),
                            || false,
                        )
                        .child(
                            text(t("proc.choose_columns")).text_color(move || theme().foreground),
                        ),
                    )
            }
        },
    )
}
