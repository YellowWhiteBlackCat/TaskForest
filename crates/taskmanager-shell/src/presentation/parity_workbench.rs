//! Renderer-neutral presentation of 0.9.0 parity capability projections.
//!
//! Frontends bind these rows and labels instead of carrying their own parity
//! vocabulary. An unavailable projection renders only its typed state phrase:
//! missing, denied, unsupported and externally blocked never fabricate a
//! source, detail or zero.

use taskforest_contract::PlatformAxis;
use taskmanager_application::i18n::{
    diagnostic_evidence_state_label, diagnostic_severity_label, parity_capability_label,
    parity_domain_label, parity_evidence_kind_label, parity_platform_posture_label,
};
use taskmanager_application::parity_workbench::{ParityCapability, ParityCapabilityProjection};
use taskmanager_ui_contract::parity_capability_spec;

use super::missing_value;

/// The one-line identity of a parity projection: capability, domain, typed
/// state, registry severity and evidence kind.
#[must_use]
pub fn parity_projection_summary(projection: &ParityCapabilityProjection) -> String {
    let capability = projection.capability;
    let spec = parity_capability_spec(capability);
    format!(
        "{} · {} · {} · {} · {}",
        parity_capability_label(capability),
        parity_domain_label(capability.domain()),
        diagnostic_evidence_state_label(projection.state),
        diagnostic_severity_label(spec.severity),
        parity_evidence_kind_label(spec.evidence_kind)
    )
}

/// Complete bounded rows for one parity projection. Unavailable projections
/// produce only their summary row and never an empty data table or fake value.
#[must_use]
pub fn parity_projection_rows(projection: &ParityCapabilityProjection) -> Vec<String> {
    let mut rows = vec![parity_projection_summary(projection)];
    if !projection.is_observed() {
        return rows;
    }
    let source = projection
        .source
        .as_ref()
        .map_or_else(missing_value, |source| {
            format!("{} · {}", source.host, source.collector)
        });
    rows.push(source);
    if let Some(detail) = &projection.detail {
        rows.push(detail.clone());
    }
    rows
}

/// One row per platform axis for the static planned posture matrix. The
/// posture is the contract scope, not runtime delivery evidence.
#[must_use]
pub fn parity_platform_matrix_rows(capability: ParityCapability) -> Vec<String> {
    PlatformAxis::ALL
        .into_iter()
        .map(|axis| {
            let posture = capability.platform_posture(axis);
            let label = parity_platform_posture_label(posture);
            match posture.note() {
                Some(note) => format!("{} · {} · {}", axis.id(), label, note),
                None => format!("{} · {}", axis.id(), label),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "../../tests/headless/presentation_parity_workbench.rs"]
mod tests;
