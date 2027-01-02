//! Platform-fold side effects into shell history, feedback and view hygiene.

use super::*;
use crate::presentation::process_batch_action_label;
use taskforest_contract::RequestId;
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::history::HistoryRecordSink;
use taskforest_core::core::process::ProcessBatchResult;
use taskmanager_application::i18n::{self, t};
use taskmanager_application::{
    PersistentApplicationHistoryRecorder, ProcessEvent, RefreshRequest, RequestAttemptId,
};
use taskmanager_telemetry_store::CorrelatedSystemTelemetryIngestor;
use taskmanager_telemetry_store::live_graph::LiveGraphHistory;

impl ShellApp {
    /// Publish a transient global notice alongside the scoped control receipt.
    /// The owner in `taskmanager-application::i18n` composes the sentence, so
    /// every control family (session/startup/service) and every frontend reads
    /// the same copy for the same typed result.
    pub(crate) fn report_control_outcome(
        &mut self,
        action: &str,
        target: &str,
        accepted: bool,
        result: Result<(), FailureKind>,
    ) {
        let succeeded = result.is_ok();
        self.report_notice(
            FeedbackSource::Control,
            if succeeded {
                FeedbackSeverity::Success
            } else {
                FeedbackSeverity::Error
            },
            if succeeded {
                FeedbackLifecycle::SHORT
            } else {
                FeedbackLifecycle::UntilReplaced
            },
            i18n::control_outcome_text(action, target, accepted, result),
        );
    }

    /// Attach or detach the process-owned durable-history sink. The shell
    /// keeps the live graph store intact when the preference changes; only
    /// the optional persistence mirror is swapped.
    pub fn set_history_persistence_sink(
        &mut self,
        sink: Option<std::sync::Arc<dyn HistoryRecordSink>>,
    ) {
        if self.persistent_application_history.is_some() == sink.is_some() {
            return;
        }
        self.persistent_application_history = sink
            .as_ref()
            .map(|sink| PersistentApplicationHistoryRecorder::new(std::sync::Arc::clone(sink)));
        if let Some(sink) = sink {
            let ingestor = self.ensure_history_ingestor().with_record_sink(sink);
            self.history_ingestor = Some(ingestor);
        } else if let Some(ingestor) = self.history_ingestor.take() {
            self.history_ingestor = Some(ingestor.without_record_sink());
        }
    }

    /// Apply one platform batch and reduce its side outputs through the shell's
    /// typed feedback, history and selection authorities.
    pub fn apply_platform_batch(&mut self, mut batch: PlatformEventBatch) {
        self.advance_feedback_platform_batch();
        self.request_sessions.filter_platform_terminals(&mut batch);
        let mut output = self.data.apply_platform_batch(batch);
        self.request_sessions.accept_fold_terminals(&mut output);
        self.ingest_live_history(&output);
        self.sync_from_platform_fold(output);
    }

    fn ingest_live_history(&mut self, output: &BatchFoldOutput) {
        let ingestor = self.ensure_history_ingestor();
        for correlated in &output.system_telemetry_outcomes {
            if let Err(error) =
                crate::history::ingest_correlated_system_outcome(&ingestor, correlated)
            {
                self.report_notice(
                    FeedbackSource::Platform,
                    FeedbackSeverity::Error,
                    FeedbackLifecycle::UntilReplaced,
                    format!("History ingestion failed: {error:?}"),
                );
            }
        }
        for correlated in &output.sensor_events {
            if let Err(error) =
                crate::history::ingest_correlated_sensor_event(&ingestor, correlated)
            {
                self.report_notice(
                    FeedbackSource::Platform,
                    FeedbackSeverity::Error,
                    FeedbackLifecycle::UntilReplaced,
                    format!("Sensor history ingestion failed: {error:?}"),
                );
            }
        }
        for correlated in &output.power_supply_events {
            if let Err(error) =
                crate::history::ingest_correlated_power_supply_event(&ingestor, correlated)
            {
                self.report_notice(
                    FeedbackSource::Platform,
                    FeedbackSeverity::Error,
                    FeedbackLifecycle::UntilReplaced,
                    format!("Power history ingestion failed: {error:?}"),
                );
            }
        }
        if let Some(recorder) = self.persistent_application_history.as_mut() {
            for correlated in &output.process_events {
                let processes = match &correlated.event {
                    ProcessEvent::Snapshot(processes) => processes,
                    _ => continue,
                };
                let _ = recorder.record_process_snapshot(
                    processes,
                    correlated.sequence.get(),
                    correlated.observed_at_ms,
                );
            }
        }
    }

    pub(crate) fn ensure_history_ingestor(&mut self) -> CorrelatedSystemTelemetryIngestor {
        if self.history_ingestor.is_none() {
            let (history, ingestor) = LiveGraphHistory::shared(self.history.capacity());
            self.history = history;
            self.history_ingestor = Some(ingestor);
        }
        if let Some(ingestor) = self.history_ingestor.as_ref() {
            return ingestor.clone();
        }
        let (history, ingestor) = LiveGraphHistory::shared(self.history.capacity());
        self.history = history;
        self.history_ingestor = Some(ingestor.clone());
        ingestor
    }

    pub(super) fn begin_process_control(
        &mut self,
        request_id: RequestId,
        target: FrozenProcessIdentity,
        kind: ProcessControlKind,
    ) {
        self.data.begin_process_control(request_id, target, kind);
    }

    #[must_use]
    pub(super) fn begin_process_affinity_read(
        &mut self,
        target: FrozenProcessIdentity,
    ) -> RequestAttemptId {
        self.request_sessions.begin_affinity(target)
    }

    #[must_use]
    pub fn take_process_refresh_request(&mut self) -> Option<PlatformEffect> {
        self.data.take_process_refresh_request()
    }

    /// At most one targeted refresh for accepted successful service controls
    /// since the last drain. Submissions, failures and stale outcomes never
    /// set this latch. Frontends decide whether to consume it.
    #[must_use]
    pub fn take_service_refresh_request(&mut self) -> Option<PlatformEffect> {
        self.data.take_service_refresh_request()
    }

    #[must_use]
    pub fn take_startup_refresh_request(&mut self) -> Option<PlatformEffect> {
        self.data.take_startup_refresh_request()
    }

    #[must_use]
    pub fn take_session_refresh_request(&mut self) -> Option<PlatformEffect> {
        self.data.take_session_refresh_request()
    }

    fn sync_from_platform_fold(&mut self, output: BatchFoldOutput) {
        if let Some(activity) = output.activity.as_ref() {
            self.set_feedback_activity(activity);
        }
        for failure in &output.failures {
            self.report_notice(
                FeedbackSource::Platform,
                FeedbackSeverity::Error,
                FeedbackLifecycle::UntilReplaced,
                format!("Capability {}: {:?}", failure.capability, failure.kind),
            );
        }
        if let Some(feedback) = output.process_feedback.as_ref() {
            let (text, succeeded) =
                process_control_notice_text(&feedback.kind, feedback.target.pid, feedback.result);
            self.report_process_control_feedback(text, succeeded);
        }
        for (_, result) in &output.batch_results {
            let (text, complete) = process_batch_notice_text(result);
            self.report_notice(
                FeedbackSource::Control,
                if complete {
                    FeedbackSeverity::Success
                } else {
                    FeedbackSeverity::Error
                },
                if complete {
                    FeedbackLifecycle::SHORT
                } else {
                    FeedbackLifecycle::UntilReplaced
                },
                text,
            );
        }
        for outcome in &output.session_control_outcomes {
            if outcome.result.is_ok() {
                self.data.session_refresh_request = Some(RefreshRequest::Sessions);
            }
            self.report_control_outcome(
                i18n::session_control_action_label(outcome.action),
                outcome.identity.session_id.as_str(),
                true,
                outcome.result,
            );
        }
        for outcome in output.startup_control_outcomes {
            if outcome.result.is_ok() {
                self.data.startup_refresh_request = Some(RefreshRequest::Startup);
            }
            self.report_control_outcome(
                i18n::startup_action_label(outcome.enabled),
                &outcome.target_name,
                false,
                outcome.result,
            );
            self.set_startup_control_feedback(Some(outcome));
        }
        for outcome in output.service_control_outcomes {
            if outcome.result.is_ok() {
                self.data.service_refresh_request = Some(RefreshRequest::Services);
            }
            self.report_control_outcome(
                i18n::service_action_label(outcome.action),
                outcome.service_id.as_str(),
                false,
                outcome.result,
            );
            self.set_service_control_feedback(Some(outcome));
        }
        for outcome in output.socket_control_outcomes {
            let target = format!(
                "{}:{} -> {}:{}",
                outcome.target.connection.local.ip(),
                outcome.target.connection.local.port(),
                outcome.target.connection.remote.ip(),
                outcome.target.connection.remote.port()
            );
            self.report_control_outcome(
                i18n::t("port_browser.disconnect"),
                &target,
                false,
                outcome.result,
            );
            self.set_socket_control_feedback(Some(outcome));
        }
        if output.changes.snapshot_recorded
            && let Some(snapshot) = self.data.snapshot.as_ref()
        {
            self.alert_suggestions.record_snapshot(snapshot);
        }
        if output.changes.processes {
            self.prune_stale_selection();
        }
        if !output.changes.is_empty() {
            self.clamp_selection();
        }
        for update in output.service_log_updates {
            match update {
                ServiceUpdate::Logs {
                    request_id,
                    snapshot,
                } => {
                    self.apply_service_log_snapshot(
                        request_id,
                        snapshot.service_id,
                        snapshot.state,
                    );
                }
                ServiceUpdate::LogStream {
                    request_id,
                    observed_at_ms,
                    snapshot,
                } => self.apply_service_log_update(request_id, snapshot, observed_at_ms),
                _ => {}
            }
        }
        for update in output.service_updates {
            match update {
                ServiceUpdate::Dependencies {
                    request_id,
                    service_id,
                    deps,
                } => {
                    self.service_dependencies
                        .resolve(request_id, service_id, deps);
                }
                ServiceUpdate::DependenciesUnavailable {
                    request_id,
                    service_id,
                    error,
                } => {
                    self.service_dependencies
                        .fail(request_id, service_id, error);
                }
                _ => {}
            }
        }
    }
}

/// Renderer-neutral message projection for one process-control outcome.
///
/// The correlated completion path (a request the platform accepted) and the
/// submission path (a request rejected before it was accepted) both consume
/// this one mapping: the action label comes from the neutral
/// [`ProcessControlKind`], the reason from
/// `taskmanager_application::i18n::control_error_detail`,
/// and the template from the shared catalog. A frontend never holds its own
/// action vocabulary or failure copy for this surface, so one submission can
/// never be described two ways.
#[must_use]
pub fn process_control_notice_text(
    kind: &ProcessControlKind,
    pid: u32,
    result: Result<(), FailureKind>,
) -> (String, bool) {
    let action = process_control_action_label(kind);
    match result {
        Ok(()) => (
            t("feedback.process_action_succeeded")
                .replace("{action}", &action)
                .replace("{pid}", &pid.to_string()),
            true,
        ),
        Err(failure) => (
            t("feedback.process_action_failed")
                .replace("{action}", &action)
                .replace("{pid}", &pid.to_string())
                .replace("{reason}", i18n::control_error_detail(failure)),
            false,
        ),
    }
}

fn process_batch_notice_text(result: &ProcessBatchResult) -> (String, bool) {
    use taskforest_core::core::process::ProcessBatchTargetResult;

    let action = process_batch_action_label(result.intent.action);
    let total = result.targets.len();
    let applied = result.applied_count();
    let mut text = t("proc_control.batch_result")
        .replace("{action}", &action)
        .replace("{applied}", &applied.to_string())
        .replace("{total}", &total.to_string());
    if let Some((identity, outcome)) = result
        .targets
        .iter()
        .find(|(_, outcome)| !matches!(outcome, ProcessBatchTargetResult::Applied))
    {
        let reason = match outcome {
            ProcessBatchTargetResult::Failed(kind) => i18n::control_error_detail(*kind),
            ProcessBatchTargetResult::IdentityUnavailable
            | ProcessBatchTargetResult::IdentityChanged => t("feedback.target_changed"),
            ProcessBatchTargetResult::Applied => t("feedback.unknown_error"),
        };
        let item = t("proc_control.batch_failure_item")
            .replace("{name}", &identity.name)
            .replace("{pid}", &identity.pid.to_string())
            .replace("{reason}", reason);
        text = format!("{text} · {item}");
    }
    (text, total > 0 && applied == total)
}

fn process_control_action_label(kind: &ProcessControlKind) -> String {
    match kind {
        ProcessControlKind::EndTask => t("proc.end_task").to_owned(),
        ProcessControlKind::Signal(signal) => format!("{} {signal:?}", t("common.signal")),
        ProcessControlKind::Suspend => t("proc.suspend").to_owned(),
        ProcessControlKind::Resume => t("proc.resume").to_owned(),
        ProcessControlKind::Affinity(_) => t("proc.affinity").to_owned(),
        ProcessControlKind::ResourceLimits(_) => t("proc_insights.resource_limits").to_owned(),
    }
}
