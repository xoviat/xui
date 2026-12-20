//! A check box, port of walk's `CheckBox`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::layout::Orientation;
use crate::event::Event;
use crate::sys;
use crate::widgets::create_child;

/// A check box with a text label.
#[derive(Clone)]
pub struct CheckBox(pub(crate) Rc<Core>);

impl CheckBox {
    /// Creates a check box as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<CheckBox> {
        let core = create_child(Kind::CheckBox, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(CheckBox(core))
    }

    /// Returns the label text.
    pub fn text(&self) -> String {
        sys::get_text(self.0.id)
    }

    /// Sets the label text, relayouting as a push button does: the
    /// size hint depends on the text.
    pub fn set_text(&self, text: &str) -> Result<()> {
        if self.text() == text {
            return Ok(());
        }
        sys::set_text(self.0.id, text)?;
        self.request_layout();
        // The relayout may resize the control after the native
        // text change invalidated its *old* bounds; invalidate
        // the final area so the first frame is complete (gh-16).
        sys::invalidate(self.0.id);
        self.0.raise_text_changed();
        Ok(())
    }

    /// Returns whether the check box is checked.
    pub fn checked(&self) -> bool {
        sys::checked(self.0.id)
    }

    /// Checks or unchecks it. `checked_changed` is published exactly
    /// once: the backends see to it (Win32 does not notify about
    /// programmatic checks, GTK's signal is suppressed here), which
    /// is what walk's `SetChecked` does explicitly.
    pub fn set_checked(&self, checked: bool) {
        sys::set_checked(self.0.id, checked);
    }

    /// The event raised when the state changes, by the user or by
    /// [`set_checked`](CheckBox::set_checked).
    pub fn checked_changed(&self) -> Event {
        self.0.checked_changed.clone()
    }

    /// Convenience for [`CheckBox::checked_changed`].
    pub fn on_checked_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.checked_changed.attach(handler);
    }

    /// The event raised when the user clicks the check box (walk
    /// raises it from `BN_CLICKED`; programmatic changes do not
    /// raise it).
    pub fn clicked(&self) -> Event {
        self.0.clicked.clone()
    }

    /// Convenience for [`CheckBox::clicked`].
    pub fn on_clicked<F: Fn() + 'static>(&self, handler: F) {
        self.0.clicked.attach(handler);
    }
}

impl crate::core::sealed::Sealed for CheckBox {}

impl Widget for CheckBox {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
