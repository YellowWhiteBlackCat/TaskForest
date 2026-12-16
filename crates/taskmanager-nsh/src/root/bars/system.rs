//! System-page section pills (GPUI dashboard header tabs, text form):
//! Dashboard / Hardware / Health over the frontend-local section state.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::publish;
use taskmanager_nsh_surface::bridge::{
    PageKind, ProcRow, SYSTEM_SECTIONS, SharedSession, ViewModel, borrow_session,
    section_label_key, section_token,
};

/// Section pill row shown only on the System page.
pub(crate) fn system_section_rows(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let row_model = bar_model;
    when(move || row_model.get().page == PageKind::System, {
        let list_model = bar_model;
        let press_session_outer = bar_session.clone();
        move || {
            let press_session = press_session_outer.clone();
            view().flex_row().flex_wrap().gap_2().child(each(
                move || SYSTEM_SECTIONS.to_vec(),
                |section| section_token(*section).to_owned(),
                move |item, _index: ReadSignal<usize>| {
                    let press_session = press_session.clone();
                    crate::root::action_button()
                        .on_press({
                            let press_session = press_session.clone();
                            move || {
                                let section = item.get();
                                {
                                    let mut guard = borrow_session(&press_session);
                                    guard.set_system_section(section);
                                }
                                publish(&press_session, bar_model, bar_rows, bar_search);
                            }
                        })
                        .child(
                            text(move || {
                                let section = item.get();
                                let marker =
                                    if list_model.get().system_section == section_token(section) {
                                        "▸ "
                                    } else {
                                        ""
                                    };
                                format!("{marker}{}", t(section_label_key(section)))
                            })
                            .text_color(move || theme().foreground),
                        )
                },
            ))
        }
    })
}
