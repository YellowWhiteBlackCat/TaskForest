//! GPUI clipboard adapter for the shared Saved Views control tree.

use nsh_core::prelude::*;
use taskmanager_nsh_surface::bridge::{
    ProcRow, SavedViewsCopyOutcome, SavedViewsHostIntent, SharedSession, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::saved_views::{SavedViewsLayout, saved_views};

use super::publish;

pub(crate) fn saved_views_bar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    saved_views(
        computed(move || model.with(|vm| vm.saved_views.clone())),
        SavedViewsLayout::Points,
        move |action| {
            let effect = borrow_session(&session).saved_views_action(action);
            publish(&session, model, rows, search);
            let session = session.clone();
            match effect {
                Some(SavedViewsHostIntent::Import(lease)) => {
                    spawn(async move {
                        let text = clipboard_text().await;
                        borrow_session(&session).finish_saved_views_import(lease, Some(&text));
                        publish(&session, model, rows, search);
                    });
                }
                Some(SavedViewsHostIntent::Export(lease, text)) => {
                    spawn(async move {
                        let outcome = match set_clipboard_text(text).await {
                            ClipboardWrite::Written => SavedViewsCopyOutcome::Written,
                            ClipboardWrite::Requested => SavedViewsCopyOutcome::Requested,
                            ClipboardWrite::Failed => SavedViewsCopyOutcome::Failed,
                        };
                        borrow_session(&session).finish_saved_views_export(lease, outcome);
                        publish(&session, model, rows, search);
                    });
                }
                None => {}
            }
        },
    )
}
