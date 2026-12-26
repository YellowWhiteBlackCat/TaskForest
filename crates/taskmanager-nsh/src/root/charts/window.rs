//! A native NSH panel bound to the detached target, not the sidebar.
//! The chart measures the panel content, including after a native resize.

use nsh_base::theme;
use nsh_core::desktop::WindowKind;
use nsh_core::element::desktop::{OpenChange, window};
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{ProcRow, SharedSession, ViewModel, borrow_session};

use super::export;
use super::plot::plot_view;
use super::publish;
use taskmanager_nsh_surface::bridge::chart_cards::ChartId;

pub(crate) fn chart_window(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    let title = move || {
        model.with(|vm| {
            vm.chart_dialog
                .as_ref()
                .map_or_else(String::new, |info| info.title.clone())
        })
    };
    let live = borrow_session(&session).live_enabled();
    let close = move || {
        borrow_session(&session).close_chart();
        publish(&session, model, rows, search);
    };
    let native_close = close.clone();
    window()
        .id("taskforest-chart")
        .kind(WindowKind::Panel)
        .title(title)
        .default_size(size(px(940.0), px(380.0)))
        .open(move || model.with(|vm| vm.chart_dialog.is_some()))
        .on_open_change(move |change: &OpenChange| {
            if !change.open && model.with_untracked(|vm| vm.chart_dialog.is_some()) {
                native_close();
            }
        })
        .content(move || {
            let preview = signal(None);
            view()
                .size_full()
                .flex_col()
                .p_2()
                .gap_2()
                .bg(move || theme().card)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(title)
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(move || theme().foreground),
                        )
                        .child(export::button(model, ChartId::Detached, preview))
                        .child(
                            nsh_base::button().on_press(close.clone()).child(
                                text(t("common.close")).text_color(move || theme().foreground),
                            ),
                        ),
                )
                .child(
                    when(
                        move || preview.with(Option::is_some),
                        move || export::panel(preview, live),
                    )
                    .otherwise(move || plot_view(model, ChartId::Detached, || true).into_element()),
                )
        })
}
