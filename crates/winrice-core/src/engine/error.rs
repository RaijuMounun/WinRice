use super::hash::Hash;
use crate::sys::SysError;

/// Why an engine operation failed.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Sys(#[from] SysError),
    #[error("state database: {0}")]
    Db(#[from] rusqlite::Error),
    /// The state was written by a newer WinRice; it is never modified then.
    #[error(
        "the state was written by a newer WinRice (schema {found}, this version knows {known})"
    )]
    SchemaTooNew { found: i64, known: i64 },
    #[error("the state database is damaged: {0}")]
    BadState(String),
    /// A stored blob no longer matches its name.
    #[error("stored content {0} is damaged")]
    Corrupt(Hash),
    #[error("file is too large ({size} bytes, limit {limit})")]
    TooLarge { size: u64, limit: u64 },
    /// A resource holds something WinRice doesn't manage under its key, such
    /// as a folder where a file belongs. Never equal to any expected state.
    #[error("{key} is {found}, which WinRice does not manage there")]
    Foreign { key: String, found: String },
    /// A step's resource holds neither its expected state nor its result:
    /// someone else changed it (compare-and-swap, spec 003 §4).
    #[error("{key} was changed by something else (expected {expected}, found {found})")]
    Conflict {
        key: String,
        expected: String,
        found: String,
    },
    /// A step acted, but reading the resource back didn't show its result.
    #[error("{key} did not take the change (expected {expected}, found {found})")]
    VerifyFailed {
        key: String,
        expected: String,
        found: String,
    },
    /// The plan to run is not the plan that was shown (ADR 0007).
    #[error("the plan changed since it was shown; review it again")]
    PlanChanged,
    /// The target can't be reached by a plan (spec 003 §4).
    #[error(transparent)]
    Plan(#[from] super::plan::PlanError),
    /// A transaction is still pending or needs repair; nothing new may start.
    #[error("transaction {txn} is not finished; it must be repaired first")]
    OpenTransaction { txn: i64 },
    #[error("there is no restore point {0}")]
    NoGeneration(i64),
    /// Another WinRice (the app or the CLI) holds the state lock.
    #[error("another WinRice is running; close it and try again")]
    Busy,
}

pub type EngineResult<T> = Result<T, EngineError>;
