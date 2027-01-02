//! Versioned machine-readable CLI JSON contract (OPS-0908).
//!
//! This module owns the stable envelope, exit-code mapping, typed error object,
//! partial-result member reasons, capability discovery payload, explicit
//! `--json` opt-in decision, schema-version negotiation and default-deny
//! redaction policy. Every command defaults to human output; machine output is
//! selected only by an explicit JSON flag through [`CliJsonOptIn`].
//!
//! Envelopes serialize deterministically in declaration field order and parse
//! forward-compatibly: unknown future fields are ignored. Schema negotiation
//! distinguishes a newer incompatible schema from an older compatible schema,
//! which parses with a typed warning. Redaction reuses core DIAG-0809 path/IP
//! sanitization and additionally removes MAC addresses, bearer tokens and
//! labelled sensitive values before any error message or detail is accepted.

mod contract;
mod discovery;
mod model;
mod redaction;

pub use contract::*;
pub use discovery::*;
pub use model::*;
pub use redaction::*;

#[cfg(test)]
#[path = "../tests/headless/application_cli_json_contract_tests.rs"]
mod tests;
