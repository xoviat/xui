//! The richer message box — walk's `taskdialog.go`: the task
//! dialog of the common controls (version 6), which screen
//! readers know as a dialog and read when it opens.
//!
//! **Windows-only** in walk (the file uses Win32 throughout);
//! on Linux and macOS [`TaskDialog::available`] is false and
//! [`TaskDialog::show`] returns [`Error::Unsupported`].

use crate::core::Widget;
use crate::error::Result;
use crate::sys;

/// Which icon shows next to the main instruction (walk's
/// `TaskDialogIcon`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskDialogIcon {
    /// No icon.
    #[default]
    NoIcon,
    /// An information glyph.
    Information,
    /// A warning glyph.
    Warning,
    /// An error glyph.
    Error,
    /// A security shield.
    Shield,
}

/// The standard buttons Windows provides in the system's
/// language (walk's `TaskDialogCommonButtons`); the result's
/// [`button`](TaskDialogResult::button) is the matching
/// [`crate::IDOK`]-style id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskDialogCommonButtons(pub(crate) u32);

impl TaskDialogCommonButtons {
    /// No standard button.
    pub const NONE: Self = Self(0);
    /// OK (`TDCBF_OK_BUTTON`, result [`crate::IDOK`]).
    pub const OK: Self = Self(1);
    /// Yes (result [`crate::IDYES`]).
    pub const YES: Self = Self(2);
    /// No (result [`crate::IDNO`]).
    pub const NO: Self = Self(4);
    /// Cancel (result [`crate::IDCANCEL`]).
    pub const CANCEL: Self = Self(8);
    /// Retry (result [`crate::IDRETRY`]).
    pub const RETRY: Self = Self(16);
    /// Close (the `IDCANCEL`-style id 32 of a close button).
    pub const CLOSE: Self = Self(32);

    /// Whether all of `other`'s buttons are set.
    pub fn contains(self, other: TaskDialogCommonButtons) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for TaskDialogCommonButtons {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// A button or radio button with its own text (walk's
/// `TaskDialogButton`). `id` should differ from the common
/// button ids — walk suggests 100 and above. In `text` an `&`
/// marks the access key; a second line after `\n` shows
/// smaller under command links.
#[derive(Clone, Debug)]
pub struct TaskDialogButton {
    /// The id the result reports.
    pub id: i32,
    /// The button's label.
    pub text: String,
}

/// The choice the user made (walk's `TaskDialogResult`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskDialogResult {
    /// The chosen button: an [`crate::IDOK`]-style id for a
    /// common button, or the id of a custom button.
    pub button: i32,
    /// The selected radio button's id, 0 if none.
    pub radio_button: i32,
    /// The state of the verification check box.
    pub verification_checked: bool,
}

/// A richer message box (walk's `TaskDialog`): fill the fields
/// and call [`show`](Self::show). Only `main_instruction` or
/// `content` is required; without any button the dialog has an
/// OK button. A `default_button` or `default_radio_button`
/// that does not exist is no error — Windows then uses the
/// first button (walk's note).
#[derive(Default)]
pub struct TaskDialog {
    /// The window title; empty means the name of the
    /// executable.
    pub title: String,
    /// The main message, in a larger font.
    pub main_instruction: String,
    /// The text below the main instruction.
    pub content: String,
    /// The icon next to the main instruction.
    pub icon: TaskDialogIcon,
    /// The standard buttons, for example
    /// `TaskDialogCommonButtons::YES | TaskDialogCommonButtons::NO`.
    pub common_buttons: TaskDialogCommonButtons,
    /// Buttons with their own text, shown before the common
    /// buttons.
    pub buttons: Vec<TaskDialogButton>,
    /// Show `buttons` as command links — large buttons on
    /// their own line — instead of push buttons.
    pub command_links: bool,
    /// The button that has the focus first; 0 means the first
    /// one.
    pub default_button: i32,
    /// Choices shown below the content; `show` returns the
    /// selected one.
    pub radio_buttons: Vec<TaskDialogButton>,
    /// The radio button selected first; 0 means the first one.
    pub default_radio_button: i32,
    /// Start with no radio button selected.
    pub no_default_radio_button: bool,
    /// The text of a check box at the bottom, such as "Do not
    /// ask again"; empty means no check box.
    pub verification_text: String,
    /// Start the check box checked.
    pub verification_checked: bool,
    /// Extra text shown when the user expands the dialog with
    /// a button.
    pub expanded_information: String,
    /// The expand button's text while the extra text is shown
    /// (empty for Windows' default).
    pub expanded_control_text: String,
    /// The expand button's text while the extra text is hidden
    /// (empty for Windows' default).
    pub collapsed_control_text: String,
    /// Show `expanded_information` first.
    pub expanded_by_default: bool,
    /// A text at the bottom of the dialog.
    pub footer: String,
    /// Let Escape, Alt+F4 and the close button close the
    /// dialog, which returns [`crate::IDCANCEL`], also without
    /// a Cancel button.
    pub allow_cancel: bool,
    /// If set, links of the form `<a href="target">text</a>`
    /// in `content`, `expanded_information` and `footer` work:
    /// the function is called with the target when the user
    /// follows a link, and the dialog stays open.
    pub on_hyperlink_clicked: Option<Box<dyn Fn(String)>>,
}

impl TaskDialog {
    /// Whether task dialogs work in this program: they need
    /// version 6 of the common controls, which the program
    /// asks for in its manifest (walk's
    /// `TaskDialogAvailable`).
    pub fn available() -> bool {
        sys::task_dialog_available()
    }

    /// Shows the dialog with no owner and returns when the
    /// user has chosen a button (walk's `Show(nil)`).
    pub fn show(&self) -> Result<TaskDialogResult> {
        sys::task_dialog(None, self)
    }

    /// Shows the dialog modal to `owner` — walk's
    /// `Show(owner)`.
    pub fn show_in(&self, owner: &dyn Widget) -> Result<TaskDialogResult> {
        sys::task_dialog(Some(owner.core().id), self)
    }
}
