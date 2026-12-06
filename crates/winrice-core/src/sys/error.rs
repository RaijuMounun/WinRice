/// Why a system operation failed, in terms the engine acts on.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SysError {
    #[error("not found")]
    NotFound,
    #[error("already exists")]
    AlreadyExists,
    /// Another program has the file open (antivirus, indexer, an editor).
    /// The only error that is retried (spec 003 §4).
    #[error("in use by another program")]
    SharingViolation,
    #[error("access denied")]
    AccessDenied,
    #[error("the disk is full")]
    DiskFull,
    #[error("the directory or key is not empty")]
    NotEmpty,
    #[error("symbolic links and junctions are not followed")]
    LinkRefused,
    /// A OneDrive placeholder that could not be downloaded (offline, provider
    /// not running). ADR 0003 §6.
    #[error("this file is only in the cloud and could not be downloaded")]
    CloudUnavailable,
    #[error("invalid path: {0}")]
    InvalidPath(String),
    #[error("not supported: {0}")]
    Unsupported(String),
    /// A replace stopped halfway: the target is gone and its old content is at
    /// the backup name (see [`super::Fs::replace`]). Recovery puts it back.
    #[error("the file replace stopped halfway; the old file is at its backup name")]
    ReplaceIncomplete,
    /// Only produced by the fake system: the process "died" at this call.
    #[error("simulated crash")]
    Crashed,
    #[error("system error {code}: {message}")]
    Os { code: i32, message: String },
}

impl SysError {
    /// Worth waiting and trying again.
    pub fn is_transient(&self) -> bool {
        matches!(self, Self::SharingViolation)
    }
}

pub type SysResult<T> = Result<T, SysError>;
