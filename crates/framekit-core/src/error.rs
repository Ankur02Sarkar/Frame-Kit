//! Typed errors for the pure Framekit domain crate.

use std::fmt;
use std::path::PathBuf;

pub type CoreResult<T> = Result<T, CoreError>;

#[derive(Debug)]
pub enum CoreError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    NoDataDir,
    InvalidName(String),
    InvalidDuration(f64),
    InvalidFps(u32),
    NotFound(String),
    InvalidProjectsDir(String),
    InvalidExportDir(String),
    ProjectExists(String),
    Template(String),
    Voice(String),
    Audio(String),
    Timeline(String),
    Conflict(String),
}

impl CoreError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    pub fn json(path: impl Into<PathBuf>, source: serde_json::Error) -> Self {
        Self::Json {
            path: path.into(),
            source,
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "could not access {}: {source}", path.display()),
            Self::Json { path, source } => {
                write!(f, "invalid JSON in {}: {source}", path.display())
            }
            Self::NoDataDir => write!(
                f,
                "could not determine Framekit's data directory (set FRAMEKIT_HOME)"
            ),
            Self::InvalidName(message) => write!(f, "{message}"),
            Self::InvalidDuration(value) => {
                write!(
                    f,
                    "duration must be between 1 and 600 seconds (got {value})"
                )
            }
            Self::InvalidFps(value) => write!(f, "fps must be one of 24, 30 or 60 (got {value})"),
            Self::NotFound(id) => write!(f, "project not found: {id}"),
            Self::InvalidProjectsDir(message) => write!(f, "{message}"),
            Self::InvalidExportDir(message) => write!(f, "{message}"),
            Self::ProjectExists(path) => write!(f, "project folder already exists: {path}"),
            Self::Template(message) => write!(f, "{message}"),
            Self::Voice(message) => write!(f, "{message}"),
            Self::Audio(message) => write!(f, "{message}"),
            Self::Timeline(message) => write!(f, "{message}"),
            Self::Conflict(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for CoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Json { source, .. } => Some(source),
            _ => None,
        }
    }
}
