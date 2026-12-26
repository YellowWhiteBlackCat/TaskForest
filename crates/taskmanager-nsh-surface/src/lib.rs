//! The shared NSH surface. Each host drives one session and consumes its
//! projections; neither the GUI event loop nor the terminal is linked here.

#![forbid(unsafe_code)]

pub mod bridge;
pub mod snapshot;
mod text;
pub mod theme_binding;
pub mod ui;
