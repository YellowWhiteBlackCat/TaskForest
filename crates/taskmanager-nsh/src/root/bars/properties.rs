//! The same four properties sections and refresh action on both hosts.
//! The shell owns the frozen target; the shared NSH session owns the tab.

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
            let close = session.clone();
            let refresh = session.clone();
            let mut tabs = view().flex_row().flex_wrap().min_w_0().gap_2();
            for section in ProcessDetailsSection::ALL {
                let input = session.clone();
                let selected = move || {
                    model.with(|vm| {
                        vm.properties
                            .as_ref()
                            .is_some_and(|p| p.section_selected == section)
                    })
                };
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
                        .on_press(move || {
                            borrow_session(&input).select_process_details_section(section);
                            publish(&input, model, rows, search);
                        })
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
                            .test_id("nsh-properties-refresh")
                            .on_press(move || {
                                borrow_session(&refresh).refresh_process_properties();
                                publish(&refresh, model, rows, search);
                            })
                            .child(
                                text(t("common.refresh")).text_color(move || theme().foreground),
                            ),
                    )
                    .child(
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
                                .map(|doc| doc.section(doc.section_selected).to_owned())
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
