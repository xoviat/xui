//! The shell helpers, port of walk's `shell.go`: opening a
//! target the way a double click does, and moving paths to the
//! Recycle Bin.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::core::Widget;
use crate::error::Result;
use crate::sys;

/// Opens `target` — a document in its default program, a folder
/// in the file manager, a URL in the default browser — as a
/// double click in Explorer does (walk's `ShellOpen` with no
/// owner).
///
/// Errors Windows shows (for example to choose a program for a
/// file type without one) belong to no window here; use
/// [`shell_open_in`] to give them an owner.
pub fn shell_open(target: impl AsRef<OsStr>) -> Result<()> {
    sys::shell_open(None, target.as_ref())
}

/// [`shell_open`] with an owner — walk's `ShellOpen(owner,
/// target)`: dialogs the shell shows are owned by (and modal
/// to) `owner`.
pub fn shell_open_in(owner: &dyn Widget, target: impl AsRef<OsStr>) -> Result<()> {
    sys::shell_open(Some(owner.core().id), target.as_ref())
}

/// Moves files and folders to the Recycle Bin, where the user
/// can restore them (walk's `MoveToRecycleBin` with no owner).
///
/// Shows no confirmation, progress or error dialog, with one
/// exception: an item that cannot be recycled (for example on a
/// network drive) makes Windows ask whether to delete it
/// permanently — [`move_to_recycle_bin_in`] owns that dialog.
/// An empty `paths` moves nothing and is not an error.
pub fn move_to_recycle_bin<P: AsRef<Path>>(paths: &[P]) -> Result<()> {
    sys::move_to_recycle_bin(None, &collect(paths))
}

/// [`move_to_recycle_bin`] with an owner for the shell's
/// questions — walk's `MoveToRecycleBin(owner, paths...)`.
pub fn move_to_recycle_bin_in<P: AsRef<Path>>(owner: &dyn Widget, paths: &[P]) -> Result<()> {
    sys::move_to_recycle_bin(Some(owner.core().id), &collect(paths))
}

fn collect<P: AsRef<Path>>(paths: &[P]) -> Vec<PathBuf> {
    paths.iter().map(|path| path.as_ref().to_path_buf()).collect()
}
