//! The root directories of the filesystem, port of walk's
//! `DriveNames` — the filebrowser example's tree roots.
//!
//! Windows reports the logical drives (`C:\`, ...); Unix has
//! the single root. The list is plain strings, as walk's.

use crate::sys;

/// The root directories (walk's `DriveNames`): drive strings on
/// Windows, `["/"]` elsewhere.
pub fn drive_names() -> Vec<String> {
    sys::drive_names()
}
