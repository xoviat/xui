//! A single-line text edit, port of walk's `LineEdit`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::layout::Orientation;
use crate::event::Event;
use crate::sys;
use crate::widgets::create_child;

/// A single-line text input field.
#[derive(Clone)]
pub struct LineEdit(pub(crate) Rc<Core>);

impl LineEdit {
    /// Creates a line edit as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<LineEdit> {
        let core = create_child(Kind::LineEdit, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(LineEdit(core))
    }

    /// Returns the current text.
    pub fn text(&self) -> String {
        sys::get_text(self.0.id)
    }

    /// Sets the text. The change is announced through `text_changed`
    /// by the edit control's own notification — `EN_CHANGE` on
    /// Windows, the `changed` signal on GTK — exactly as in walk,
    /// where `LineEdit.SetText` publishes nothing itself.
    pub fn set_text(&self, text: &str) -> Result<()> {
        sys::set_text(self.0.id, text)
    }

    /// The event raised when the text changes, by the user or by
    /// [`set_text`](LineEdit::set_text).
    pub fn text_changed(&self) -> Event {
        self.0.text_changed.clone()
    }

    /// Convenience for [`LineEdit::text_changed`].
    pub fn on_text_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.text_changed.attach(handler);
    }

    /// Returns whether the line edit is read-only.
    pub fn read_only(&self) -> bool {
        sys::read_only(self.0.id)
    }

    /// Makes the line edit read-only or editable.
    pub fn set_read_only(&self, read_only: bool) -> Result<()> {
        sys::set_read_only(self.0.id, read_only)
    }

    /// Whether the edit masks its input (walk's `SetPasswordChar`).
    pub fn password(&self) -> bool {
        sys::password(self.0.id)
    }

    /// Masks (`true`) or reveals (`false`) the edit's content —
    /// for secrets. Not implemented on macOS yet.
    pub fn set_password(&self, password: bool) -> Result<()> {
        sys::set_password(self.0.id, password)
    }
}

impl crate::core::sealed::Sealed for LineEdit {}

impl Widget for LineEdit {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
