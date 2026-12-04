use thiserror::Error;

pub type Result<T> = std::result::Result<T, LynixError>;

#[derive(Debug, Error)]
pub enum LynixError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("archive error: {0}")]
    Archive(String),
    #[error("proton not installed")]
    ProtonNotInstalled,
    #[error("invalid path: {0}")]
    InvalidPath(String),
    #[error("command failed: {0}")]
    Command(String),
    #[error("{0}")]
    Other(String),
}
