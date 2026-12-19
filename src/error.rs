//! Error type for xui.

use std::fmt;

/// A result type returned by xui operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors reported by xui.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A native platform API call failed. Carries the name of the call.
    Platform(String),
    /// The requested operation is not supported on this platform.
    Unsupported(&'static str),
    /// Invalid argument or invalid state.
    Invalid(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Platform(name) => write!(f, "platform call failed: {name}"),
            Error::Unsupported(what) => write!(f, "not supported on this platform: {what}"),
            Error::Invalid(msg) => write!(f, "invalid operation: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

/// A file could not be decoded. xui's pixel APIs take decoded
/// images, so applications load files with the `image` crate
/// themselves — this conversion lets `image::open(path)?` work in
/// any function returning xui's [`Result`].
impl From<image::ImageError> for Error {
    fn from(error: image::ImageError) -> Self {
        Error::Invalid(error.to_string())
    }
}
