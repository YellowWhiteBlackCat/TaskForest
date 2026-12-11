//! Hardware copy bar (GPUI System page Copy pill, text form):
//! copies the rendered Hardware body text to the platform
//! clipboard. GPUI writes its section summary silently; the NSH
//! body text carries the same facts in the same row order.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::publish;
use crate::bridge::{PageKind, ProcRow, SharedSession, ViewModel};

/// Hardware copy affordance, visible on the System page's Hardware
/// section only.
pub(crate) fn hardware_copy_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let row_model = bar_model;
    when(
        move || {
            let bound = row_model.get();
            bound.page == PageKind::System && bound.system_section == "hardware"
        },
        {
            let press_session_outer = bar_session.clone();
            let press_model = bar_model;
            let press_rows = bar_rows;
            let press_search = bar_search;
            move || {
                nsh_base::button()
                    .on_press({
                        let press_session = press_session_outer.clone();
                        move || {
                            let body = press_model.get().system_body;
                            let done_session = press_session.clone();
                            spawn(async move {
                                let _ = set_clipboard_text(body).await;
                                publish(&done_session, press_model, press_rows, press_search);
                            });
                        }
                    })
                    .child(text(t("common.copy")).text_color(move || theme().foreground))
            }
        },
    )
}
