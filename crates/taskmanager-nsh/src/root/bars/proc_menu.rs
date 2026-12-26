//! Point-host placement of the shared ProcessActionMenu. Its ordered
//! actions, selected identities, permission state, labels and submission
//! still come from the same NSH surface as the cell-host menu.

use std::sync::Arc;

use nsh_base::theme;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskforest_core::core::failure::FailureKind;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{
    ProcRow, ProcessAction, ProcessActionAvailability, ProcessActionMenu, ProcessActionOutcome,
    ProcessCopyStatus, SharedSession, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::process_menu::process_action_button;

use super::publish;
use crate::root::{Frame, ShellUi};

#[derive(Clone)]
struct Actions {
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
}

impl Actions {
    fn run(&self, menu: &ProcessActionMenu, action: ProcessAction) {
        let result = borrow_session(&self.session).run_process_action(menu, action);
        publish(&self.session, self.model, self.rows, self.search);
        if let ProcessActionOutcome::Copy(copy) = result {
            let host = self.clone();
            spawn(async move {
                let answer = set_clipboard_text(copy.text().to_owned()).await;
                let status = match answer {
                    ClipboardWrite::Written => ProcessCopyStatus::Written,
                    ClipboardWrite::Requested => ProcessCopyStatus::Requested,
                    ClipboardWrite::Failed => ProcessCopyStatus::Failed,
                };
                borrow_session(&host.session).finish_process_copy(&copy, status);
                publish(&host.session, host.model, host.rows, host.search);
            });
        }
    }

    fn button(
        &self,
        action: ProcessAction,
        menu: impl Fn() -> Arc<ProcessActionMenu> + Clone + 'static,
        show_status: bool,
    ) -> View {
        let host = self.clone();
        let model = self.model;
        let source = menu.clone();
        let frame = use_context::<Memo<Frame>>();
        let height = move || px(frame.map_or(0.0, |frame| frame.get().control));
        let kind = if show_status { "menu" } else { "action" };
        process_action_button(
            &format!("nsh-process-{kind}-{}", action.i18n_key()),
            move || {
                let menu = source();
                let mut shown = menu.item(action)?.clone();
                if shown.availability.allows_request()
                    && !model.with(|value| {
                        value
                            .process_menu
                            .as_ref()
                            .is_some_and(|now| menu.can_invoke(now, action))
                    })
                {
                    shown.availability =
                        ProcessActionAvailability::Capability(FailureKind::IdentityChanged);
                }
                Some(shown)
            },
            move |item| {
                if show_status && let Some(status) = item.availability.label() {
                    format!("{} · {status}", item.label)
                } else {
                    item.label.clone()
                }
            },
            move |action| host.run(&menu(), action),
        )
        .min_h(height)
        .flex_shrink_0()
        .justify_center()
        .px_2()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .text_color(move || theme().foreground)
        .disabled_style(|s| s.text_color(move || theme().muted_foreground))
        .hover(|s| s.bg(move || theme().secondary))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
    }
}

/// The persistent, compact desktop landmarks. Its keyed node owns one
/// exact selection. A click held down through a change cannot hit the
/// next selection's button even when it has the same caption.
pub(super) fn primary_process_actions(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    let host = Actions {
        session,
        model,
        rows,
        search,
    };
    each(
        move || model.with(|vm| vm.process_menu.clone().into_iter().collect::<Vec<_>>()),
        |menu: &Arc<ProcessActionMenu>| menu.selection_key(),
        move |menu: ReadSignal<Arc<ProcessActionMenu>>, _| {
            let mut buttons = view().flex_row().gap_2().flex_shrink_0();
            for item in &menu.get_untracked().items {
                if item.action.primary() {
                    buttons = buttons.child(host.button(item.action, move || menu.get(), false));
                }
            }
            buttons
        },
    )
}

/// The opened action menu retains its painted lease. A live refresh may
/// disable an action but never silently swap the list's intended owner.
pub(in crate::root) fn proc_action_rows(ui: ShellUi) -> impl IntoElement {
    let host = Actions {
        session: ui.session,
        model: ui.model,
        rows: ui.rows,
        search: ui.search,
    };
    let lease = ui.process_menu_lease;
    each(
        move || lease.with(|menu| menu.clone().into_iter().collect::<Vec<_>>()),
        |menu: &Arc<ProcessActionMenu>| menu.selection_key(),
        move |menu: ReadSignal<Arc<ProcessActionMenu>>, _| action_groups(&host, menu),
    )
}

fn action_groups(host: &Actions, lease: ReadSignal<Arc<ProcessActionMenu>>) -> View {
    let mut menu_view = view().flex_col().min_w_0().gap_2();
    let menu = lease.get_untracked();
    menu_view = menu_view.child(
        text(format!("{} {} · {}", t("proc.pid"), menu.pid, menu.title))
            .text_color(move || theme().foreground)
            .selectable(true),
    );
    if menu.selected_count > 1 {
        menu_view = menu_view.child(
            text(t("proc.batch_selected").replace("{count}", &menu.selected_count.to_string()))
                .text_color(move || theme().primary),
        );
    }
    for (group, actions) in menu
        .items
        .chunk_by(|a, b| a.group == b.group)
        .filter_map(|group| Some((group.first()?.group, group)))
    {
        let mut band = view().flex_row().flex_wrap().min_w_0().gap_2();
        for item in actions {
            band = band.child(host.button(item.action, move || lease.get(), true));
        }
        menu_view = menu_view
            .child(text(t(group.i18n_key())).text_color(move || theme().muted_foreground))
            .child(band);
    }
    menu_view
}
