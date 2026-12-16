//! Project the same four owner sections as the original desktop host.
//! Only the selected tab belongs to this window. The identity, facts and
//! insight lifecycle belong to the shared session.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::ProcessDetailsSection;
use taskmanager_application::i18n::{process_details_section_label, t};
use taskmanager_nsh_surface::bridge::{ProcRow, SharedSession, ViewModel, borrow_session};

use super::publish;

pub(crate) fn properties_bar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    when(
        move || model.with(|vm| vm.properties.is_some()),
        move || {
            let active = signal(ProcessDetailsSection::default());
            let close = session.clone();
            let mut tabs = view().flex_row().flex_wrap().min_w_0().gap_2();
            for section in ProcessDetailsSection::ALL {
                let selected = move || active.get() == section;
                tabs = tabs.child(
                    nsh_base::button()
                        .test_id(section.i18n_key())
                        .selected(selected)
                        .rounded(move || theme().radius)
                        .px_2()
                        .py_1()
                        .bg(move || {
                            if selected() {
                                theme().secondary
                            } else {
                                theme().card
                            }
                        })
                        .hover(|s| s.bg(move || theme().muted))
                        .on_press(move || active.set(section))
                        .child(
                            text(process_details_section_label(section))
                                .text_color(move || theme().foreground),
                        ),
                );
            }
            view()
                .flex_col()
                .min_w_0()
                .gap_2()
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.properties
                                .as_ref()
                                .map(|doc| doc.title.clone())
                                .unwrap_or_default()
                        })
                    })
                    .test_id("nsh-properties-title")
                    .selectable(true)
                    .text_color(move || theme().foreground),
                )
                .child(
                    tabs.child(
                        crate::root::action_button()
                            .test_id("nsh-properties-close")
                            .on_press(move || {
                                borrow_session(&close).close_properties();
                                publish(&close, model, rows, search);
                            })
                            .child(text(t("common.close")).text_color(move || theme().foreground)),
                    ),
                )
                .child(
                    text(move || {
                        model.with(|vm| {
                            vm.properties
                                .as_ref()
                                .map(|doc| doc.section(active.get()).to_owned())
                                .unwrap_or_default()
                        })
                    })
                    .test_id("nsh-properties-body")
                    .selectable(true)
                    .text_color(move || theme().foreground),
                )
        },
    )
}
