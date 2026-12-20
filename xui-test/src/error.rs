//! The error type of [`crate`].

use std::fmt;

/// Everything that can go wrong while driving a GUI.
#[derive(Debug)]
pub enum Error {
    /// A timed wait (window appearance, process exit) expired.
    Timeout(String),
    /// A named control — button, tab, edit — has no match in the
    /// window.
    NotFound(String),
    /// The operation has no implementation on this platform.
    /// Only the Windows backend exists so far.
    Unsupported(&'static str),
    /// The platform call failed, or the process went away.
    Platform(String),
    /// An I/O failure, e.g. spawning the binary or saving a PNG.
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Timeout(what) => write!(f, "timed out waiting for {what}"),
            Error::NotFound(what) => write!(f, "{what} not found"),
            Error::Unsupported(what) => {
                write!(f, "{what} is not supported on this platform")
            }
            Error::Platform(message) => write!(f, "{message}"),
            Error::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(error)
    }
}

/// The result type of this crate.
pub type Result<T> = std::result::Result<T, Error>;
