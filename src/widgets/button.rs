//! Push button, port of walk's `PushButton` (whose base is walk's
//! `Button`).

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::layout::Orientation;
use crate::event::Event;
use crate::sys;
use crate::widgets::create_child;

/// A push button.
#[derive(Clone)]
pub struct PushButton(pub(crate) Rc<Core>);

impl PushButton {
    /// Creates a push button as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<PushButton> {
        let core = create_child(Kind::PushButton, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(PushButton(core))
    }

    /// Returns the button's text.
    pub fn text(&self) -> String {
        sys::get_text(self.0.id)
    }

    /// Sets the button's text. Relayouts, as walk does: a button's
    /// size hint depends on its text.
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

    /// The event raised when the button is clicked: by mouse, by
    /// Space, or by Enter while it has the focus.
    pub fn clicked(&self) -> Event {
        self.0.clicked.clone()
    }

    /// Convenience for [`PushButton::clicked`].
    pub fn on_clicked<F: Fn() + 'static>(&self, handler: F) {
        self.0.clicked.attach(handler);
    }
}

impl crate::core::sealed::Sealed for PushButton {}

impl Widget for PushButton {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
