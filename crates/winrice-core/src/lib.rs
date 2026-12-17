//! WinRice core: everything that is not UI (ADR 0009).
//!
//! Modules are filled milestone by milestone (`docs/milestones.md`); each one
//! starts from an approved spec in `docs/specs/`.

pub mod engine;
pub mod fetch;
pub mod pack;
pub mod sys;
pub mod winname;

/// The WinRice version, shared by the app and the CLI.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
