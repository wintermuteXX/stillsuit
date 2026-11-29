use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("{path}: {message}")]
    Config { path: PathBuf, message: String },
    #[error("profile: {0}")]
    Profile(String),
    #[error("{url}: {message}")]
    Http { url: String, message: String },
    #[error("server: {0}")]
    Api(String),
    #[error("keychain: {0}")]
    Secret(String),
    #[error("{0}")]
    Command(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io { path: path.into(), source }
    }
}
