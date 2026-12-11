use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("invalid URL: {0}")]
    InvalidUrl(String),

    #[error("download not found")]
    NotFound,

    #[error("a download for this URL is already active")]
    Duplicate,

    #[error("not enough disk space: need {need} bytes, only {available} available")]
    InsufficientSpace { need: u64, available: u64 },

    #[error("server does not support resuming this download")]
    NotResumable,

    #[error("checksum mismatch: expected {expected}, got {actual}")]
    Checksum { expected: String, actual: String },

    #[error("unsupported media: {0}")]
    UnsupportedMedia(String),

    #[error("operation cancelled")]
    Cancelled,

    #[error("paused")]
    Paused,

    #[error("stream ended early ({got} of {expected} bytes)")]
    Truncated { got: u64, expected: u64 },

    #[error("HTTP {status} for {url}")]
    Status { status: u16, url: String },

    #[error("all {attempts} retry attempts failed: {last}")]
    Retries { attempts: u32, last: String },

    #[error("path is not allowed: {0}")]
    UnsafePath(PathBuf),

    #[error("native host error: {0}")]
    Native(String),

    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn is_cancel(&self) -> bool {
        matches!(self, Error::Cancelled | Error::Paused)
    }
    pub fn is_transient(&self) -> bool {
        match self {
            Error::Http(e) => e.is_timeout() || e.is_connect() || e.is_request(),
            Error::Status { status, .. } => *status >= 500 || *status == 429,
            Error::Io(_) => false,
            _ => false,
        }
    }
}

impl From<tokio::task::JoinError> for Error {
    fn from(e: tokio::task::JoinError) -> Self {
        Error::Message(format!("task failed: {e}"))
    }
}
