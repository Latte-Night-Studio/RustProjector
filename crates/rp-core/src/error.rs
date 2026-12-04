use std::path::PathBuf;

/// Errors produced by the core layer.
#[derive(Debug, thiserror::Error)]
pub enum RpError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid data: {0}")]
    InvalidData(String),

    #[error("unsupported database version {found}, expected {expected}")]
    DatabaseVersion { found: i64, expected: i64 },

    #[error("image error: {0}")]
    Image(#[from] image::ImageError),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("file not found: {0}")]
    NotFound(PathBuf),
}

pub type Result<T> = std::result::Result<T, RpError>;

impl From<std::string::FromUtf8Error> for RpError {
    fn from(value: std::string::FromUtf8Error) -> Self {
        RpError::InvalidData(value.to_string())
    }
}

impl From<std::str::Utf8Error> for RpError {
    fn from(value: std::str::Utf8Error) -> Self {
        RpError::InvalidData(value.to_string())
    }
}
