use std::fmt;

use archive;
use catalog::fslist;

#[derive(Debug)]
pub enum Error {
    Fs(fslist::FsError),
    Archive(archive::Error),
    ArchiveAt {
        path: String,
        source: archive::Error,
    },
    NotFound(String),
    NotADirectory(String),
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Fs(error) => write!(f, "{error}"),
            Error::Archive(error) => write!(f, "{error}"),
            Error::ArchiveAt { path, source } => write!(f, "{source} ({path})"),
            Error::NotFound(path) => write!(f, "path not found: {path}"),
            Error::NotADirectory(path) => write!(f, "not a directory: {path}"),
            Error::Io(message) => write!(f, "filesystem error: {message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<fslist::FsError> for Error {
    fn from(error: fslist::FsError) -> Self {
        Error::Fs(error)
    }
}

impl From<archive::Error> for Error {
    fn from(error: archive::Error) -> Self {
        Error::Archive(error)
    }
}
