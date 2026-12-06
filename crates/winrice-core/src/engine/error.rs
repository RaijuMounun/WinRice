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
}

pub type EngineResult<T> = Result<T, EngineError>;
