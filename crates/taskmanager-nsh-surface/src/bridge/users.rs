//! Users-page projections replicating GPUI's `users_view`.
//!
//! One row per login session in shell sort order: the six GPUI columns
//! (Session / User / Seat / TTY / Family / Logon) fold into a text row
//! whose title is the user and whose detail carries the remaining five
//! facts with the shared dash for missing seat/TTY/logon. The status
//! line replicates GPUI's action-bar fold: the shell-owned typed
//! session outcome when present, else the selection hint. The source
//! notice replicates the generic merged banner copy (title + typed
//! failure + retry policy line); the GPUI retry button is deferred in
//! this text form (NSH-0701).

use taskforest_core::core::session::SessionItem;
use taskforest_core::core::source::SourceStatus;
use taskmanager_application::SessionControlOutcome;
use taskmanager_application::i18n::{
    control_error_detail, session_control_action_label, session_family_label, t,
};
use taskmanager_application::merge_source_lines;
use taskmanager_shell::presentation::missing_value;
use taskmanager_shell::{InventoryRowId, ShellApp};

use super::{ListRow, MAX_ROWS};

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
            title: session.user.clone(),
            detail: format!(
                "{} · {} · {} · {} · {}",
                session.id.as_str(),
                session.seat.clone().unwrap_or_else(missing_value),
                session.tty.clone().unwrap_or_else(missing_value),
                session_family_label(session.family),
                session.timestamp.clone().unwrap_or_else(missing_value),
            ),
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
pub(super) fn session_status_line(shell: &ShellApp, cursor: usize) -> String {
    if let Some(outcome) = shell.projection().session_control_feedback.as_ref() {
        return session_feedback_text(outcome);
    }
    match unique_session_at(shell, cursor) {
        Some(session) => format!("{} {}", t("hint.selected_session"), session.id.as_str()),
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
        outcome.identity.session_id.as_str()
    );
    let label = session_control_action_label(outcome.action);
    match outcome.result {
        Ok(()) => format_feedback(t("feedback.session_request_accepted"), label, &target, None),
        Err(kind) => {
            let detail = control_error_detail(kind);
            let first = detail
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or_default();
            if first.is_empty() {
                format_feedback(t("feedback.action_failed"), label, &target, None)
            } else {
                format_feedback(
                    t("feedback.action_failed_detail"),
                    label,
                    &target,
                    Some(first),
                )
            }
        }
    }
}

/// GPUI `format_action_feedback`: template placeholder substitution.
fn format_feedback(template: &str, action: &str, target: &str, detail: Option<&str>) -> String {
    template
        .replace("{action}", action)
        .replace("{target}", target)
        .replace("{detail}", detail.unwrap_or_default())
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
        t(control_error_detail(merged.notice.failure()))
    );
    if !merged.notice.is_retryable() {
        out.push_str(&format!("\n{}", t("source.retry_after_change")));
    }
    (Some(out), merged.notice.is_retryable())
}
