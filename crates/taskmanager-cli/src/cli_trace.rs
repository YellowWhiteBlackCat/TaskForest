//! Bounded sample collection and Chrome Trace / Perfetto JSON export for the
//! shared CLI (`--export-trace`). The pure event builder and serializer stay
//! in `taskforest-core::core::trace_export`; this module owns only the CLI
//! sampling loop and file/stdout publication.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use taskforest_core::core::DiagnosticSourceIdentity;
use taskforest_core::core::trace_export::{ChromeTraceDocument, build_chrome_trace};
use taskforest_core::{ProcessItem, SystemSnapshot, TraceSampleRef};
use taskmanager_application::PlatformClient;

use crate::cli::{DEFAULT_COLLECTION_TIMEOUT, collect_one_snapshot};

/// Number of consecutive snapshots folded into one trace document.
pub const TRACE_EXPORT_SAMPLE_COUNT: usize = 5;
/// Pause between collection cycles so rate facts observe distinct windows.
const TRACE_EXPORT_SAMPLE_INTERVAL: Duration = Duration::from_millis(150);

struct RecordedTraceSample {
    timestamp_ms: u64,
    snapshot: SystemSnapshot,
    processes: Vec<ProcessItem>,
}

/// Collect a short bounded sample window from an already-spawned platform
/// client and publish a Chrome Trace / Perfetto JSON document to `path`.
/// `path == "-"` writes the document to stdout.
pub fn run_export_trace_with(client: &mut PlatformClient, path: &Path) -> io::Result<PathBuf> {
    let mut samples = Vec::with_capacity(TRACE_EXPORT_SAMPLE_COUNT);
    for index in 0..TRACE_EXPORT_SAMPLE_COUNT {
        let collected = collect_one_snapshot(client, DEFAULT_COLLECTION_TIMEOUT)
            .map_err(|error| io::Error::other(format!("--export-trace: {error}")))?;
        samples.push(RecordedTraceSample {
            timestamp_ms: collected.snapshot.timestamp_ms,
            snapshot: collected.snapshot,
            processes: collected.processes,
        });
        if index + 1 < TRACE_EXPORT_SAMPLE_COUNT {
            std::thread::sleep(TRACE_EXPORT_SAMPLE_INTERVAL);
        }
    }
    let references: Vec<TraceSampleRef<'_>> = samples
        .iter()
        .map(|sample| TraceSampleRef::new(sample.timestamp_ms, &sample.snapshot, &sample.processes))
        .collect();
    let source = DiagnosticSourceIdentity::new(trace_host_label(), "taskforest-cli");
    let document = build_chrome_trace(&source, &references);
    write_trace_document(&document, path)
}

fn trace_host_label() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| "unknown-host".to_owned())
}

/// Serialize `document` and write it to `path` (`"-"` means stdout),
/// returning the published destination.
pub fn write_trace_document(document: &ChromeTraceDocument, path: &Path) -> io::Result<PathBuf> {
    let encoded = document
        .encode_json()
        .map_err(|error| io::Error::other(format!("--export-trace: {error}")))?;
    if path == Path::new("-") {
        let stdout = io::stdout();
        let mut handle = stdout.lock();
        handle.write_all(encoded.as_bytes())?;
        handle.write_all(b"\n")?;
        return Ok(PathBuf::from("-"));
    }
    std::fs::write(path, format!("{encoded}\n"))?;
    let stdout = io::stdout();
    let mut handle = stdout.lock();
    writeln!(handle, "Trace written to {}", path.display())?;
    Ok(path.to_path_buf())
}
