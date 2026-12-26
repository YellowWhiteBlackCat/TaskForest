//! Completed process-batch audit history: typed fold of shell batch
//! results (retained by the shared shell batch session) into the
//! bounded core history, localized receipt summaries, and
//! clipboard-ready multi-format export (GPUI `batch_process.rs`
//! parity).

use std::time::SystemTime;

use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::process::{
    ProcessBatchHistoryExportError, ProcessBatchHistoryFormat, ProcessBatchResult,
    ProcessBatchTargetResult, export_process_batch_history,
};
use taskforest_core::core::time::unix_millis;
use taskmanager_application::i18n::{control_error_detail, t};
use taskmanager_application::{PlatformEffect, ProcessBatchState, RefreshRequest};

use super::Session;

impl Session {
    /// Fold the shell-retained completed batch (if new since the last
    /// drain) into the bounded audit history and the localized
    /// receipt line, then refresh the process page (GPUI
    /// `sync_control_outcome_system` parity). The composed shell
    /// track retains each accepted terminal in its batch session
    /// state; the request id keeps the fold exactly-once.
    pub(super) fn record_completed_batch(&mut self) {
        let (request_id, result) = {
            let ProcessBatchState::Ready(ready) = self.shell.process_batch_state() else {
                return;
            };
            (ready.request_id, ready.result.clone())
        };
        if self.last_recorded_batch_request == Some(request_id) {
            return;
        }
        self.last_recorded_batch_request = Some(request_id);
        self.record_batch_result(result);
        self.queue(Some(PlatformEffect::Refresh(RefreshRequest::Processes)));
    }

    /// Record one completed batch result and surface its receipt.
    pub(super) fn record_batch_result(&mut self, result: ProcessBatchResult) {
        self.batch_history
            .record_result(unix_millis(SystemTime::now()), result.clone());
        self.proc_action_feedback = Some(result_summary(&result));
    }

    /// Serialize the bounded batch history for clipboard hand-off.
    pub fn export_batch_history_text(&self) -> Result<String, ProcessBatchHistoryExportError> {
        export_process_batch_history(&self.batch_history, ProcessBatchHistoryFormat::Json)
    }
}

fn result_summary(result: &ProcessBatchResult) -> String {
    let (applied, skipped, failed) = result_counts(result);
    let summary = t("proc.batch_result")
        .replace("{applied}", &applied.to_string())
        .replace("{skipped}", &skipped.to_string())
        .replace("{failed}", &failed.to_string());

    let mut uniform_failure = None;
    for failure in result
        .targets
        .iter()
        .filter_map(|(_, status)| match status {
            ProcessBatchTargetResult::Failed(failure) => Some(*failure),
            _ => None,
        })
    {
        match uniform_failure {
            None => uniform_failure = Some(failure),
            Some(existing) if existing == failure => {}
            Some(_) => return summary,
        }
    }

    uniform_failure.map_or(summary.clone(), |failure| {
        format!("{summary}: {}", control_error_detail(failure))
    })
}

fn result_counts(result: &ProcessBatchResult) -> (usize, usize, usize) {
    let applied = result.applied_count();
    let skipped = result
        .targets
        .iter()
        .filter(|(_, status)| {
            matches!(
                status,
                ProcessBatchTargetResult::IdentityChanged
                    | ProcessBatchTargetResult::IdentityUnavailable
                    | ProcessBatchTargetResult::Failed(FailureKind::IdentityChanged)
            )
        })
        .count();
    let failed = result.targets.len().saturating_sub(applied + skipped);
    (applied, skipped, failed)
}
