//! Toolkit-neutral semantic icon registry (ADR-017).
//!
//! The toolkit-neutral semantic identity ([`taskmanager_ui_contract::IconId`])
//! stays in `taskmanager-ui-contract`; the embedded SVG assets stay in
//! `taskmanager-assets`. This crate owns the mapping between them:
//!
//! - [`path`] — resolve an [`IconId`](taskmanager_ui_contract::IconId) to the
//!   embedded SVG asset path.
//! - [`asset_bytes`] — retrieve the same embedded SVG bytes for any
//!   frontend's native vector widget.
//! - [`status_icon`] — the one semantic glyph a transient status severity
//!   wears, shared by every frontend.
//!
//! Toolkit rendering adapters live in the unified NSH UI layer
//! (`taskmanager-nsh-surface::ui`) over the GPUI desktop host (`taskmanager-nsh`),
//! while the terminal NSH host (`taskmanager-nsh-tui`) projects text labels for
//! the same controls. This crate compiles zero toolkit code on every target.

#![forbid(unsafe_code)]
#![deny(clippy::wildcard_imports)]

mod path;
mod status;

pub use path::{asset_bytes, path};
pub use status::status_icon;
