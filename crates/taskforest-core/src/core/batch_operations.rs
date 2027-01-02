//! Multi-selection batch actions, structured compound process queries and core
//! topology selection plans (OPS-0914). Pure model: no OS access, no clock and
//! no execution. Queries use three-valued missing semantics, selections use
//! exact `ProcessLiveKey` identities (group/root rows never act), and core
//! masks validate against an observed allowed topology.

mod batch;
mod query;
mod query_eval;
mod query_format;
mod query_parser;
mod selection;
mod topology;

pub use batch::*;
pub use query::*;
pub use query_eval::execute_process_query;
pub use selection::*;
pub use topology::*;

#[cfg(test)]
#[path = "../../tests/headless/core_core_batch_operations_tests.rs"]
mod tests;
