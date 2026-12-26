//! Sleep/suspend inhibitor locks from the system logind D-Bus service.
//!
//! The probe asks `org.freedesktop.login1.Manager.ListInhibitors` for the
//! public inhibitor table `a(ssssuu)` and feeds the raw records into the core
//! owner fold. No shell command, no private state file, and no fabricated
//! success when the system bus or logind is unavailable.

use std::time::Duration;

use taskforest_core::FailureKind;
use taskforest_core::core::power::{
    SleepInhibitAudit, SleepInhibitor, SleepInhibitorMode, sleep_inhibit_audit,
};

/// One raw inhibitor tuple from logind: `(what, who, why, mode, uid, pid)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawSleepInhibitor {
    pub what: String,
    pub who: String,
    pub why: String,
    pub mode: String,
    pub uid: u32,
    pub pid: u32,
}

/// Injectable native inhibitor source used by the host telemetry collector.
pub(crate) trait SleepInhibitorProbe: Send {
    fn probe(&mut self) -> Result<Vec<RawSleepInhibitor>, FailureKind>;
}

/// Bounded blocking logind client. The connection is created lazily with a
/// short method timeout and dropped after an error so the next observation
/// reconnects to a restarted bus.
pub(crate) struct LogindSleepInhibitorProbe {
    connection: Option<zbus::blocking::Connection>,
}

impl LogindSleepInhibitorProbe {
    pub(crate) fn new() -> Self {
        Self { connection: None }
    }

    fn connection(&mut self) -> Result<&zbus::blocking::Connection, FailureKind> {
        if self.connection.is_none() {
            let connection = zbus::blocking::connection::Builder::system()
                .map_err(connect_failure)?
                .method_timeout(Duration::from_millis(500))
                .build()
                .map_err(connect_failure)?;
            self.connection = Some(connection);
        }
        self.connection.as_ref().ok_or(FailureKind::ProviderFault)
    }

    fn probe_connected(&mut self) -> Result<Vec<RawSleepInhibitor>, FailureKind> {
        let connection = self.connection()?;
        let reply = connection
            .call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1",
                Some("org.freedesktop.login1.Manager"),
                "ListInhibitors",
                &(),
            )
            .map_err(call_failure)?;
        let records: Vec<(String, String, String, String, u32, u32)> =
            reply
                .body()
                .deserialize()
                .map_err(|_| FailureKind::ProviderFault)?;
        Ok(records
            .into_iter()
            .map(|(what, who, why, mode, uid, pid)| RawSleepInhibitor {
                what,
                who,
                why,
                mode,
                uid,
                pid,
            })
            .collect())
    }
}

impl SleepInhibitorProbe for LogindSleepInhibitorProbe {
    fn probe(&mut self) -> Result<Vec<RawSleepInhibitor>, FailureKind> {
        let result = self.probe_connected();
        if result.is_err() {
            self.connection = None;
        }
        result
    }
}

fn connect_failure(error: zbus::Error) -> FailureKind {
    match error {
        zbus::Error::Unsupported => FailureKind::Unsupported,
        zbus::Error::InputOutput(io) if io.kind() == std::io::ErrorKind::PermissionDenied => {
            FailureKind::PermissionDenied
        }
        _ => FailureKind::MissingDependency,
    }
}

fn call_failure(error: zbus::Error) -> FailureKind {
    match error {
        zbus::Error::Unsupported => FailureKind::Unsupported,
        zbus::Error::InputOutput(io) => match io.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => FailureKind::TimedOut,
            std::io::ErrorKind::PermissionDenied => FailureKind::PermissionDenied,
            _ => FailureKind::TemporarilyUnavailable,
        },
        zbus::Error::MethodError(name, _, _) => {
            let name = name.to_string();
            if name.contains("ServiceUnknown")
                || name.contains("NameHasNoOwner")
                || name.contains("UnknownMethod")
            {
                FailureKind::MissingDependency
            } else if name.contains("AccessDenied") || name.contains("AuthFailed") {
                FailureKind::PermissionDenied
            } else {
                FailureKind::TemporarilyUnavailable
            }
        }
        _ => FailureKind::TemporarilyUnavailable,
    }
}

/// Convert raw provider records through the core owner fold. Any mode token
/// outside the public `block`/`delay` vocabulary fails the source as a typed
/// provider fault rather than inventing a mode.
pub(crate) fn sleep_inhibit_audit_from_raw(
    records: Vec<RawSleepInhibitor>,
) -> Result<SleepInhibitAudit, FailureKind> {
    let mut inhibitors = Vec::with_capacity(records.len());
    for record in records {
        let mode = SleepInhibitorMode::parse(&record.mode).ok_or(FailureKind::ProviderFault)?;
        inhibitors.push(SleepInhibitor {
            what: record.what,
            who: record.who,
            why: record.why,
            mode,
            uid: record.uid,
            pid: record.pid,
        });
    }
    Ok(sleep_inhibit_audit(inhibitors))
}

#[cfg(test)]
#[path = "../../tests/headless/linux_engine_sleep_inhibit_tests.rs"]
mod tests;
