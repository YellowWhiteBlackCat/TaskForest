//! Shared diagnostic source identity for exported diagnostic documents.
//!
//! Trace exports and snapshot differentials name the HOST that produced the
//! facts and the COLLECTOR that assembled them. Keeping one typed identity
//! here prevents each diagnostic schema from inventing a divergent pair.

use serde::Serialize;

/// Stable identity of the host and collector that produced a diagnostic
/// document.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct DiagnosticSourceIdentity {
    pub host: String,
    pub collector: String,
}

impl DiagnosticSourceIdentity {
    #[must_use]
    pub fn new(host: impl Into<String>, collector: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            collector: collector.into(),
        }
    }
}
