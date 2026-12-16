//! Users-page projections replicating GPUI's `users_view`.
//!
//! Independent cells and provider-owned outcome copy for each login.
use taskforest_core::core::session::SessionItem;
use taskforest_core::core::source::SourceStatus;
use taskmanager_application::SessionControlOutcome;
use taskmanager_application::i18n::{
    control_error_detail, control_outcome_text, session_control_action_label, t,
};
use taskmanager_application::merge_source_lines;
use taskmanager_shell::{InventoryRowId, ShellApp};

use super::{InventoryControls, InventoryFacts, ListRow, MAX_ROWS};
use crate::text::one_line;

/// Bound session rows in shared sort order (GPUI row census).
pub(super) fn session_rows(shell: &ShellApp, start: usize) -> Vec<ListRow> {
    shell
        .sorted_sessions()
        .iter()
        .skip(start)
        .take(MAX_ROWS)
        .map(|session| ListRow {
            service_status: None,
            anchor: InventoryRowId::from_session(session)
                .and_then(|id| shell.anchor_inventory_row(&id)),
            key: format!(
                "{}:{}:{}",
                session.id.as_str(),
                session.user,
                session.timestamp.as_deref().unwrap_or_default(),
            ),
            title: one_line(&session.user).into_owned(),
            detail: String::new(),
            inventory_facts: Some(InventoryFacts::Session {
                id: one_line(session.id.as_str()).into_owned(),
                seat: session.seat.as_deref().map(|s| one_line(s).into_owned()),
                tty: session.tty.as_deref().map(|s| one_line(s).into_owned()),
                family: session.family,
                logon: session
                    .timestamp
                    .as_deref()
                    .map(|s| one_line(s).into_owned()),
            }),
            enabled: false,
        })
        .collect()
}

/// The cursor session only when its complete identity is unique in the
/// current rows — the same gate GPUI's action bar and context menu use
/// before offering Disconnect/Lock.
pub(super) fn unique_session_at(shell: &ShellApp, cursor: usize) -> Option<SessionItem> {
    let rows = shell.sorted_sessions();
    let session = rows.get(cursor)?;
    let identity = session.identity()?;
    (rows
        .iter()
        .filter(|row| row.identity().as_ref() == Some(&identity))
        .count()
        == 1)
        .then(|| (*session).clone())
}

/// Users action-bar status line: typed outcome feedback takes the line
/// over; otherwise the selection hint (GPUI `feedback_status_line`).
pub(super) fn session_status_line(
    shell: &ShellApp,
    cursor: usize,
    controls: &InventoryControls,
) -> String {
    if let Some(feedback) = &controls.feedback {
        return feedback.clone();
    }
    match unique_session_at(shell, cursor) {
        Some(session) => format!(
            "{} {}",
            t("hint.selected_session"),
            one_line(session.id.as_str())
        ),
        None => t("hint.select_session").to_owned(),
    }
}

/// GPUI `session_outcome_feedback` text composition: the session action
/// label over "{session} {id}", the accepted template on success, and
/// the shared failure formatting (first detail line) on error.
pub(super) fn session_feedback_text(outcome: &SessionControlOutcome) -> String {
    let target = format!(
        "{} {}",
        t("users.session_word"),
        one_line(outcome.identity.session_id.as_str())
    );
    control_outcome_text(
        session_control_action_label(outcome.action),
        &target,
        true,
        outcome.result,
    )
}

/// Generic merged source notice as text plus its retry policy: banner
/// title, typed failure detail, and the retry-after-change policy
/// line when an immediate refresh would loop. The notice is `None`
/// when every source answered; the flag is set only when a retry
/// button is honest (GPUI offers Refresh only for retryable notices).
pub(super) fn sessions_source_notice(sources: &[SourceStatus]) -> (Option<String>, bool) {
    let Some(merged) = merge_source_lines(sources) else {
        return (None, false);
    };
    let mut out = format!(
        "{}\n{}",
        t(merged.kind.banner_title_key()),
        control_error_detail(merged.notice.failure())
    );
    if !merged.notice.is_retryable() {
        out.push_str(&format!("\n{}", t("source.retry_after_change")));
    }
    (Some(out), merged.notice.is_retryable())
}
