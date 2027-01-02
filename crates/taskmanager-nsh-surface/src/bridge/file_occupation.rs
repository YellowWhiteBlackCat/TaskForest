//! NSH file-occupation reverse-lookup workflow over the shared DIAG-0903
//! snapshot.
//!
//! The panel owns only interaction state (query text, scope, mode, loading and
//! typed submission/provider failure). Every row comes from the shared
//! `taskmanager-shell` presentation over the provider-neutral snapshot; the
//! frontend never reads OS sources or invents a value.

use taskforest_contract::{CapabilityId, SubmissionErrorKind};
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::file_occupation::{
    DEFAULT_FILE_OCCUPATION_QUERY_LIMIT, FileOccupationQuery, FileOccupationQueryResult,
    FileOccupationScanBounds, FileOccupationSnapshot, OccupationPathScope,
};
use taskmanager_application::i18n::{diagnostic_evidence_state_label, t};
use taskmanager_application::{
    FileOccupationRequest, ParityCapability, ParityCapabilityProjection, PlatformEffect,
    PlatformEventBatch,
};
use taskmanager_shell::presentation::{
    file_occupation_parity_projection, file_occupation_presentation,
};
use taskmanager_shell::queue_effect_result;

use super::{LocalBar, Session};

/// Which bounded view of the latest snapshot the panel currently shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileOccupationMode {
    #[default]
    Path,
    Ghosts,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileOccupationAction {
    SetPath(String),
    SetScope(OccupationPathScope),
    ToggleGhosts,
    Scan,
    GhostAudit,
    Close,
}

/// Renderable projection of the file-occupation workflow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileOccupationView {
    pub path: String,
    pub scope: OccupationPathScope,
    pub include_ghosts: bool,
    pub mode: FileOccupationMode,
    /// Typed status line (no scan yet, scanning, no path, or typed failure).
    /// Empty when a real query summary is shown.
    pub status: String,
    pub summary: Option<String>,
    pub matches: Vec<String>,
    pub failures: Vec<String>,
    pub scan: Vec<String>,
    pub no_match: bool,
    pub loading: bool,
    pub available: bool,
    pub path_ready: bool,
}

#[derive(Clone, Debug)]
pub(super) struct FileOccupationState {
    path: String,
    scope: OccupationPathScope,
    include_ghosts: bool,
    mode: FileOccupationMode,
    loading: bool,
    submission_error: Option<SubmissionErrorKind>,
    provider_failure: Option<DiagnosticEvidenceState>,
}

impl Default for FileOccupationState {
    fn default() -> Self {
        Self {
            path: String::new(),
            scope: OccupationPathScope::Exact,
            include_ghosts: true,
            mode: FileOccupationMode::Path,
            loading: false,
            submission_error: None,
            provider_failure: None,
        }
    }
}

/// Observe one drained batch before the shell fold runs so the workflow
/// loading/error state follows the same correlated lifecycle as the data.
pub(super) fn observe_batch(state: &mut FileOccupationState, batch: &PlatformEventBatch) {
    if !batch.file_occupation_events.is_empty() {
        state.loading = false;
        state.submission_error = None;
        state.provider_failure = None;
    }
    if let Some(failure) = batch
        .failures
        .iter()
        .find(|failure| failure.capability == CapabilityId::FILESYSTEM_FILE_OCCUPATION)
    {
        state.loading = false;
        state.submission_error = None;
        state.provider_failure = Some(DiagnosticEvidenceState::from_failure_kind(failure.kind));
    }
}

impl Session {
    pub fn open_file_occupation(&mut self) {
        let _ = self.show_bar(LocalBar::FileOccupation);
    }

    pub fn close_file_occupation(&mut self) {
        if self.local_bar == LocalBar::FileOccupation {
            self.close_bar(LocalBar::FileOccupation);
        }
    }

    pub fn set_file_occupation_path(&mut self, path: String) {
        if self.local_bar == LocalBar::FileOccupation && !self.confirmation_active() {
            self.file_occupation.path = path;
            self.file_occupation.mode = FileOccupationMode::Path;
        }
    }

    pub fn file_occupation_action(&mut self, action: FileOccupationAction) {
        if self.local_bar != LocalBar::FileOccupation || self.confirmation_active() {
            return;
        }
        match action {
            FileOccupationAction::SetPath(path) => {
                self.file_occupation.path = path;
                self.file_occupation.mode = FileOccupationMode::Path;
            }
            FileOccupationAction::SetScope(scope) => {
                self.file_occupation.scope = scope;
                self.file_occupation.mode = FileOccupationMode::Path;
            }
            FileOccupationAction::ToggleGhosts => {
                self.file_occupation.include_ghosts = !self.file_occupation.include_ghosts;
            }
            FileOccupationAction::Scan => {
                if self.file_occupation.path.trim().is_empty() {
                    self.file_occupation.mode = FileOccupationMode::Path;
                    return;
                }
                self.file_occupation.mode = FileOccupationMode::Path;
                self.submit_file_occupation_scan();
            }
            FileOccupationAction::GhostAudit => {
                self.file_occupation.mode = FileOccupationMode::Ghosts;
                self.submit_file_occupation_scan();
            }
            FileOccupationAction::Close => self.close_file_occupation(),
        }
    }

    fn submit_file_occupation_scan(&mut self) {
        self.file_occupation.submission_error = None;
        self.file_occupation.provider_failure = None;
        let request = FileOccupationRequest::Scan {
            bounds: FileOccupationScanBounds::default(),
        };
        let Some(platform) = self.platform.as_mut() else {
            self.file_occupation.submission_error = Some(SubmissionErrorKind::RuntimeStopped);
            return;
        };
        let effect = PlatformEffect::FileOccupation(request);
        match queue_effect_result(&mut self.shell, platform, effect) {
            Ok(_) => self.file_occupation.loading = true,
            Err(kind) => {
                self.file_occupation.loading = false;
                self.file_occupation.submission_error = Some(kind);
            }
        }
    }

    fn file_occupation_query(
        &self,
        snapshot: &FileOccupationSnapshot,
    ) -> Option<FileOccupationQueryResult> {
        match self.file_occupation.mode {
            FileOccupationMode::Ghosts => {
                Some(snapshot.ghost_audit(DEFAULT_FILE_OCCUPATION_QUERY_LIMIT))
            }
            FileOccupationMode::Path => {
                let path = self.file_occupation.path.trim();
                (!path.is_empty()).then(|| {
                    snapshot.reverse_lookup(&FileOccupationQuery {
                        path: path.to_owned(),
                        scope: self.file_occupation.scope,
                        mount_namespace_inode: None,
                        include_ghosts: self.file_occupation.include_ghosts,
                        limit: DEFAULT_FILE_OCCUPATION_QUERY_LIMIT,
                    })
                })
            }
        }
    }

    pub(super) fn file_occupation_view(&self) -> FileOccupationView {
        let state = &self.file_occupation;
        let snapshot = self.shell.projection().file_occupation.as_ref();
        let result = snapshot.and_then(|snapshot| self.file_occupation_query(snapshot));
        let status = if state.loading {
            t("file_occupation.scanning").to_owned()
        } else if let Some(kind) = state.submission_error {
            t(match kind {
                SubmissionErrorKind::UnsupportedCapability => "proc_insights.unsupported",
                SubmissionErrorKind::RuntimeStopped => "proc_insights.worker_disconnected",
                SubmissionErrorKind::Busy | SubmissionErrorKind::InvalidRequest => {
                    "proc_insights.provider_unavailable"
                }
            })
            .to_owned()
        } else if let Some(failure) = state.provider_failure {
            diagnostic_evidence_state_label(failure).to_owned()
        } else if snapshot.is_none() {
            t("file_occupation.no_scan").to_owned()
        } else if state.mode == FileOccupationMode::Path && state.path.trim().is_empty() {
            t("file_occupation.no_path").to_owned()
        } else {
            String::new()
        };
        let presentation = snapshot
            .zip(result.as_ref())
            .map(|(snapshot, result)| file_occupation_presentation(snapshot, result));
        FileOccupationView {
            path: state.path.clone(),
            scope: state.scope,
            include_ghosts: state.include_ghosts,
            mode: state.mode,
            status,
            summary: presentation.as_ref().map(|view| view.summary.clone()),
            matches: presentation
                .as_ref()
                .map(|view| view.matches.clone())
                .unwrap_or_default(),
            failures: presentation
                .as_ref()
                .map(|view| view.failures.clone())
                .unwrap_or_default(),
            scan: presentation
                .as_ref()
                .map(|view| view.scan.clone())
                .unwrap_or_default(),
            no_match: presentation.as_ref().is_some_and(|view| view.no_match),
            loading: state.loading,
            available: self.platform.is_some(),
            path_ready: !state.path.trim().is_empty(),
        }
    }

    pub(super) fn file_occupation_parity_projection(&self) -> Option<ParityCapabilityProjection> {
        let snapshot = self.shell.projection().file_occupation.as_ref()?;
        Some(file_occupation_parity_projection(
            snapshot,
            self.shell.projection().file_occupation_provider.as_ref(),
        ))
    }

    pub(super) fn workbench_capability_projection(
        &self,
        capability: ParityCapability,
    ) -> Option<ParityCapabilityProjection> {
        self.workbench
            .projection(capability)
            .or_else(|| match capability {
                ParityCapability::FileOccupationAudit => self.file_occupation_parity_projection(),
                ParityCapability::PortConnectionBrowser => self.port_browser_parity_projection(),
                _ => None,
            })
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_file_occupation_tests.rs"]
mod tests;
