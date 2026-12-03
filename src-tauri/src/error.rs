use thiserror::Error;
use serde::Serialize;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Invalid identifier: {0}")]
    InvalidIdentifier(String),

    #[error("Template not found: {0}")]
    TemplateNotFound(String),

    #[error("Backup not found: {0}")]
    BackupNotFound(String),

    #[error("State lock poisoned")]
    LockPoisoned,
    
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Task error: {0}")]
    TaskError(#[from] tokio::task::JoinError),

    #[error("Template error: {0}")]
    Template(#[from] crate::template_engine::TemplateError),

    #[error("File manager error: {0}")]
    FileManager(#[from] crate::file_manager::FileManagerError),

    #[error("Unexpected error: {0}")]
    Unexpected(String),
}

// Implement Serialize so it can be sent to the frontend
impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.to_string().as_ref())
    }
}
