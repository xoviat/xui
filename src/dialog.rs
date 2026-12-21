//! Message boxes and file dialogs, port of walk's `MsgBox`
//! (messagebox.go) and `FileDialog` (commondialogs.go).
//!
//! Both are modal and synchronous: they run their own wait on the
//! calling thread (Win32's `MessageBoxW`/common dialogs do this
//! natively; the GTK backends spin the main context until the
//! dialog answers). xui has no owner-window parameter yet — walk
//! passes the owner form to both.

use std::ops::BitOr;

use crate::error::Result;
use crate::sys;
use crate::Widget;

/// Message box style bits: a button set OR an icon, port of
/// walk's `MsgBoxStyle` (the `MB_*` values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MsgBoxStyle(pub u32);

impl MsgBoxStyle {
    pub const OK: Self = Self(0x0);
    pub const OK_CANCEL: Self = Self(0x1);
    pub const YES_NO_CANCEL: Self = Self(0x3);
    pub const YES_NO: Self = Self(0x4);
    pub const RETRY_CANCEL: Self = Self(0x5);
    pub const CANCEL_TRY_CONTINUE: Self = Self(0x6);
    pub const ICON_ERROR: Self = Self(0x10);
    pub const ICON_QUESTION: Self = Self(0x20);
    pub const ICON_WARNING: Self = Self(0x30);
    pub const ICON_INFORMATION: Self = Self(0x40);
}

impl BitOr for MsgBoxStyle {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

// The button ids a message box returns (the ID* values).
pub const IDOK: i32 = 1;
pub const IDCANCEL: i32 = 2;
pub const IDRETRY: i32 = 4;
pub const IDYES: i32 = 6;
pub const IDNO: i32 = 7;
pub const IDTRY: i32 = 10;
pub const IDCONTINUE: i32 = 11;

/// Shows a modal message box and returns the id of the pressed
/// button ([`IDOK`], [`IDYES`], [`IDCANCEL`], ...), port of
/// walk's `MsgBox`.
pub fn msg_box(title: &str, message: &str, style: MsgBoxStyle) -> Result<i32> {
    sys::msg_box(None, title, message, style.0)
}

/// Shows a modal message box owned by `owner` — walk's `MsgBox`
/// with an owner (`hwndOwner`): the box is modal to that
/// window. Same button ids as [`msg_box`] ([`IDOK`], [`IDNO`],
/// ...).
pub fn msg_box_in(
    owner: &dyn Widget,
    title: &str,
    message: &str,
    style: MsgBoxStyle,
) -> Result<i32> {
    sys::msg_box(Some(owner.core().id), title, message, style.0)
}

/// Which dialog a [`FileDialog`] shows — walk's four `Show*`
/// methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileDialogKind {
    Open,
    OpenMultiple,
    Save,
    BrowseFolder,
}

/// The plain-data description of a file dialog that crosses the
/// sys seam (no toolkit types).
// Written on every platform; read where the dialogs exist
// (macOS gates `show_file_dialog`).
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) struct FileDialogSpec<'a> {
    pub title: &'a str,
    pub file_path: &'a std::path::Path,
    pub initial_dir_path: &'a std::path::Path,
    /// walk's pipe-separated filter form:
    /// `"Text files (*.txt)|*.txt|All files (*.*)|*.*"`.
    pub filter: &'a str,
    pub filter_index: i32,
    /// walk's `DefaultExtension`, without the leading dot.
    pub default_extension: &'a str,
}

/// A file dialog, port of walk's `FileDialog`. The filter uses
/// walk's pipe-separated form; results land in
/// [`file_paths`](FileDialog::file_paths) (a single selection is
/// one path) — the shows return the paths directly instead of
/// walk's accepted-flag plus mutated fields.
#[derive(Default)]
pub struct FileDialog {
    title: String,
    file_path: std::path::PathBuf,
    initial_dir_path: std::path::PathBuf,
    filter: String,
    filter_index: i32,
    default_extension: String,
    file_paths: Vec<std::path::PathBuf>,
}

impl FileDialog {
    /// Creates an empty file dialog.
    pub fn new() -> FileDialog {
        FileDialog::default()
    }

    pub fn set_title(&mut self, title: &str) {
        self.title = title.to_owned();
    }

    /// The initial file name (and, for saves, the proposed one).
    pub fn set_file_path(&mut self, file_path: impl AsRef<std::path::Path>) {
        self.file_path = file_path.as_ref().to_path_buf();
    }

    pub fn set_initial_dir_path(&mut self, path: impl AsRef<std::path::Path>) {
        self.initial_dir_path = path.as_ref().to_path_buf();
    }

    /// Sets the filter in walk's pipe-separated form.
    pub fn set_filter(&mut self, filter: &str) {
        self.filter = filter.to_owned();
    }

    /// Sets the initially selected filter (1-based, as in walk).
    pub fn set_filter_index(&mut self, index: i32) {
        self.filter_index = index;
    }

    /// The extension the save dialog appends when the typed name
    /// has none (walk's `DefaultExtension`), without the leading
    /// dot; empty when unset.
    pub fn default_extension(&self) -> &str {
        &self.default_extension
    }

    /// Sets the extension the save dialog appends when the user
    /// types no name ending in one (walk's `DefaultExtension`);
    /// the leading dot is optional. Windows hands it to the
    /// native dialog (`lpstrDefExt`). GTK has no native
    /// counterpart, so xui appends it after the dialog returns
    /// when the typed name carries no dot and the filter spec
    /// has no catch-all pattern (`*.*` or `*`) — with a
    /// catch-all present the user may have chosen it, and
    /// appending would be wrong. Open dialogs are unaffected on
    /// both backends.
    pub fn set_default_extension(&mut self, extension: impl Into<String>) {
        self.default_extension = extension.into();
    }

    /// The paths of the last accepted dialog (empty when
    /// cancelled).
    pub fn file_paths(&self) -> &[std::path::PathBuf] {
        &self.file_paths
    }

    /// Shows the open dialog for a single file.
    pub fn show_open(&mut self) -> Result<Vec<std::path::PathBuf>> {
        self.show(FileDialogKind::Open)
    }

    /// Shows the open dialog owned by `owner` — walk's
    /// `ShowOpen(owner)`: modal to that window.
    pub fn show_open_in(&mut self, owner: &dyn Widget) -> Result<Vec<std::path::PathBuf>> {
        self.show_in(Some(owner), FileDialogKind::Open)
    }

    /// Shows the open dialog for multiple files.
    pub fn show_open_multiple(&mut self) -> Result<Vec<std::path::PathBuf>> {
        self.show(FileDialogKind::OpenMultiple)
    }

    /// Shows the multiple-selection open dialog owned by
    /// `owner` — walk's `ShowOpenMultiple(owner)`: modal to
    /// that window.
    pub fn show_open_multiple_in(
        &mut self,
        owner: &dyn Widget,
    ) -> Result<Vec<std::path::PathBuf>> {
        self.show_in(Some(owner), FileDialogKind::OpenMultiple)
    }

    /// Shows the save dialog.
    pub fn show_save(&mut self) -> Result<Vec<std::path::PathBuf>> {
        self.show(FileDialogKind::Save)
    }

    /// Shows the save dialog owned by `owner` — walk's
    /// `ShowSave(owner)`: modal to that window.
    pub fn show_save_in(&mut self, owner: &dyn Widget) -> Result<Vec<std::path::PathBuf>> {
        self.show_in(Some(owner), FileDialogKind::Save)
    }

    /// Shows the folder picker; the chosen folder is the single
    /// returned path.
    pub fn show_browse_folder(&mut self) -> Result<Vec<std::path::PathBuf>> {
        self.show(FileDialogKind::BrowseFolder)
    }

    /// Shows the folder picker owned by `owner` — walk's
    /// `ShowBrowseFolder(owner)`: modal to that window.
    pub fn show_browse_folder_in(
        &mut self,
        owner: &dyn Widget,
    ) -> Result<Vec<std::path::PathBuf>> {
        self.show_in(Some(owner), FileDialogKind::BrowseFolder)
    }

    fn show(&mut self, kind: FileDialogKind) -> Result<Vec<std::path::PathBuf>> {
        self.show_in(None, kind)
    }

    /// The owner-taking half of the show methods — walk's
    /// `Show*(owner Form)`: the dialog is modal to `owner`.
    fn show_in(
        &mut self,
        owner: Option<&dyn Widget>,
        kind: FileDialogKind,
    ) -> Result<Vec<std::path::PathBuf>> {
        let spec = FileDialogSpec {
            title: &self.title,
            file_path: &self.file_path,
            initial_dir_path: &self.initial_dir_path,
            filter: &self.filter,
            filter_index: self.filter_index,
            default_extension: &self.default_extension,
        };
        let (paths, filter_index) =
            sys::show_file_dialog(owner.map(|owner| owner.core().id), kind, &spec)?;
        self.filter_index = filter_index;
        self.file_paths = paths.clone();
        Ok(paths)
    }
}
