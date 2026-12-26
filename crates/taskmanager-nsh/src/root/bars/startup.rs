//! Startup-page conditional bars: the status-filter pill row, the
//! degraded source notice, and the shared boot critical-chain waterfall.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::RefreshRequest;
use taskmanager_application::i18n::t;
use taskmanager_shell::StartupStatusFilter;

use super::publish;
use taskmanager_nsh_surface::bridge::{
    PageKind, ProcRow, SharedSession, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::primitives::{font_weight, style_pill_button};
use taskmanager_nsh_surface::ui::startup_boot::desktop_boot_rows;
use taskmanager_theme::tokens::FONT_WEIGHT_MEDIUM;

/// Status-filter pills over the Startup list (shell-owned filter
/// vocabulary; labels are the owner's localized strings).
pub(crate) fn startup_filter_rows(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let row_model = bar_model;
    when(move || row_model.get().page == PageKind::Startup, {
        let list_model = bar_model;
        let press_session_outer = bar_session.clone();
        move || {
            let press_session = press_session_outer.clone();
            let boot_session = press_session.clone();
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(each(
                    move || StartupStatusFilter::ALL.to_vec(),
                    |filter| filter.key().to_owned(),
                    move |item: ReadSignal<StartupStatusFilter>, _index: ReadSignal<usize>| {
                        let press_session = press_session.clone();
                        let active = move || {
                            list_model.with(|model| model.startup_filter == item.get().key())
                        };
                        style_pill_button(
                            nsh_base::button()
                                .test_id(&format!(
                                    "nsh-startup-filter-{}",
                                    item.get_untracked().key()
                                ))
                                .selected(active)
                                .on_press({
                                    let press_session = press_session.clone();
                                    move || {
                                        let filter = item.get();
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.set_startup_filter(filter);
                                        }
                                        publish(&press_session, bar_model, bar_rows, bar_search);
                                    }
                                }),
                            active,
                        )
                        .child(
                            text(move || item.get().label().to_owned())
                                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                                .text_color(move || {
                                    if active() {
                                        theme().primary_foreground
                                    } else {
                                        theme().foreground
                                    }
                                }),
                        )
                    },
                ))
                .child(when(
                    move || list_model.with(|model| model.startup_evidence.is_some()),
                    move || {
                        let session = boot_session.clone();
                        crate::root::action_button()
                            .test_id("nsh-startup-boot-open")
                            .on_press(move || {
                                borrow_session(&session).open_startup_boot();
                                publish(&session, bar_model, bar_rows, bar_search);
                            })
                            .child(
                                text(t("startup.boot_details"))
                                    .text_color(move || theme().foreground),
                            )
                    },
                ))
        }
    })
}

/// Degraded-source explanation line under the Startup list controls,
/// with the Refresh retry affordance when the owner policy allows it.
pub(crate) fn startup_source_notice_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let notice_model = bar_model;
    when(
        move || {
            let bound = notice_model.get();
            bound.page == PageKind::Startup && bound.startup_source_notice.is_some()
        },
        {
            let text_model = bar_model;
            let retry_session = bar_session.clone();
            let retry_model = bar_model;
            let retry_rows = bar_rows;
            let retry_search = bar_search;
            move || {
                view()
                    .flex_row()
                    .gap_2()
                    .child(
                        text(move || {
                            text_model
                                .get()
                                .startup_source_notice
                                .clone()
                                .unwrap_or_default()
                        })
                        .text_color(move || theme().foreground),
                    )
                    .child(when(move || retry_model.get().startup_source_retryable, {
                        let press_session = retry_session.clone();
                        move || {
                            crate::root::action_button()
                                .on_press({
                                    let press_session = press_session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.request_refresh(RefreshRequest::Startup);
                                        }
                                        publish(
                                            &press_session,
                                            retry_model,
                                            retry_rows,
                                            retry_search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("common.refresh"))
                                        .text_color(move || theme().foreground),
                                )
                        }
                    }))
            }
        },
    )
}

/// Inline evidence scrolls with the live table; the toolbar exposes the
/// same waterfall directly without making the user scroll past inventory.
pub(crate) fn startup_boot_timeline_bar(
    _session: SharedSession,
    model: Signal<ViewModel>,
    _rows: Signal<Vec<ProcRow>>,
    _search: Signal<String>,
) -> impl IntoElement {
    when(
        move || model.with(|vm| vm.page == PageKind::Startup && vm.startup_evidence.is_some()),
        move || desktop_boot_rows(model),
    )
}

/// The same report in the bounded inspection slot, not another source.
pub(in crate::root) fn startup_boot_report(
    _session: SharedSession,
    model: Signal<ViewModel>,
    _rows: Signal<Vec<ProcRow>>,
    _search: Signal<String>,
) -> impl IntoElement {
    when(
        move || model.with(|vm| vm.startup_boot_open()),
        move || desktop_boot_rows(model),
    )
}
