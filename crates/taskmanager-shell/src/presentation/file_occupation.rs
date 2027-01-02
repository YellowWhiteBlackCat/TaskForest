//! Renderer-neutral presentation of the shared file-occupation reverse
//! lookup (DIAG-0903).
//!
//! NSH and the terminal host bind these rows and labels instead of formatting
//! raw provider fields. Unavailable or partial results keep their typed state,
//! failures, and scan bounds visible; a confirmed no-match is only reported
//! when the shared core result says the scan was complete and observed.

use taskforest_core::ProviderId;
use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::core::file_occupation::{
    FileOccupationFailureSource, FileOccupationQueryResult, FileOccupationSnapshot,
    OccupationHandle,
};
use taskmanager_application::i18n::{
    diagnostic_evidence_state_label, file_occupation_availability_label, t,
};
use taskmanager_application::parity_workbench::{ParityCapability, ParityCapabilityProjection};

/// Bounded presentation rows for one file-occupation query result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileOccupationPresentation {
    pub summary: String,
    pub matches: Vec<String>,
    pub failures: Vec<String>,
    pub scan: Vec<String>,
    pub no_match: bool,
}

fn handle_label(handle: OccupationHandle) -> String {
    match handle {
        OccupationHandle::FileDescriptor(fd) => {
            t("file_occupation.fd_handle").replace("{fd}", &fd.to_string())
        }
        OccupationHandle::WindowsHandle(value) => {
            t("file_occupation.windows_handle").replace("{handle}", &value.to_string())
        }
        OccupationHandle::Other(value) => {
            t("file_occupation.other_handle").replace("{handle}", &value.to_string())
        }
    }
}

fn failure_source_label(source: &FileOccupationFailureSource) -> String {
    match source {
        FileOccupationFailureSource::Process { identity } => {
            t("file_occupation.failure_process").replace("{pid}", &identity.pid.to_string())
        }
        FileOccupationFailureSource::Handle { identity, handle } => {
            t("file_occupation.failure_handle")
                .replace("{pid}", &identity.pid.to_string())
                .replace("{handle}", &handle_label(*handle))
        }
        FileOccupationFailureSource::Locks => t("file_occupation.failure_locks").to_owned(),
        FileOccupationFailureSource::Scan => t("file_occupation.failure_scan").to_owned(),
        FileOccupationFailureSource::Query => t("file_occupation.failure_query").to_owned(),
    }
}

/// Fold one shared query result and its snapshot into renderer-neutral rows.
#[must_use]
pub fn file_occupation_presentation(
    snapshot: &FileOccupationSnapshot,
    result: &FileOccupationQueryResult,
) -> FileOccupationPresentation {
    let summary = t("file_occupation.summary")
        .replace(
            "{availability}",
            file_occupation_availability_label(result.availability),
        )
        .replace(
            "{evidence}",
            diagnostic_evidence_state_label(result.evidence),
        )
        .replace("{matched}", &result.matches.len().to_string())
        .replace("{total}", &result.total_matched.to_string());
    let matches = result
        .matches
        .iter()
        .map(|entry| {
            let process = entry
                .process
                .process_name
                .as_deref()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| t("proc.unknown_process"));
            let target = if entry.normalized_path.is_empty() {
                entry.raw_target.as_str()
            } else {
                entry.normalized_path.as_str()
            };
            let ghost = if entry.ghost {
                t("file_occupation.ghost_suffix")
            } else {
                ""
            };
            let locks =
                t("file_occupation.lock_count").replace("{count}", &entry.locks.len().to_string());
            t("file_occupation.match")
                .replace("{process}", process)
                .replace("{pid}", &entry.process.pid.to_string())
                .replace("{handle}", &handle_label(entry.handle))
                .replace("{target}", target)
                .replace("{ghost}", ghost)
                .replace("{locks}", &locks)
        })
        .collect();
    let failures = result
        .failures
        .iter()
        .map(|failure| {
            t("file_occupation.failure")
                .replace("{source}", &failure_source_label(&failure.source))
                .replace("{state}", diagnostic_evidence_state_label(failure.state))
        })
        .collect();
    let scan = vec![
        t("file_occupation.scan_summary")
            .replace("{processes}", &result.scan.processes_scanned.to_string())
            .replace("{handles}", &result.scan.handles_scanned.to_string())
            .replace("{locks}", &snapshot.locks.entries.len().to_string())
            .replace(
                "{omitted_processes}",
                &result.scan.omitted_processes.to_string(),
            )
            .replace(
                "{omitted_handles}",
                &result.scan.omitted_handles.to_string(),
            ),
    ];
    FileOccupationPresentation {
        summary,
        matches,
        failures,
        scan,
        no_match: result.is_confirmed_no_match(),
    }
}

/// Project one observed file-occupation snapshot into the shared parity
/// workbench vocabulary. The source is dropped by the constructor whenever the
/// evidence is unavailable, so a partial or refused scan never claims a
/// collector result.
#[must_use]
pub fn file_occupation_parity_projection(
    snapshot: &FileOccupationSnapshot,
    provider: Option<&ProviderId>,
) -> ParityCapabilityProjection {
    let verdict = snapshot.ghost_audit(1);
    if !verdict.evidence.is_observed() {
        return ParityCapabilityProjection::unavailable(
            ParityCapability::FileOccupationAudit,
            verdict.evidence,
        );
    }
    let source =
        DiagnosticSourceIdentity::new("local", provider.map_or("unknown", ProviderId::as_str));
    let detail = t("file_occupation.projection_detail")
        .replace("{processes}", &snapshot.scan.processes_scanned.to_string())
        .replace("{handles}", &snapshot.scan.handles_scanned.to_string())
        .replace("{locks}", &snapshot.locks.entries.len().to_string());
    ParityCapabilityProjection::observed(ParityCapability::FileOccupationAudit, source)
        .with_detail(detail)
}

#[cfg(test)]
#[path = "../../tests/headless/presentation_file_occupation.rs"]
mod tests;
