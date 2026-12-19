//! A static text label, port of walk's `Label`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::layout::Orientation;
use crate::event::Event;
use crate::sys;
use crate::widgets::create_child;

/// A single-line or multi-line text label.
#[derive(Clone)]
pub struct Label(pub(crate) Rc<Core>);

impl Label {
    /// Creates a label as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<Label> {
        let core = create_child(Kind::Label, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(Label(core))
    }

    /// Returns the label's text.
    pub fn text(&self) -> String {
        sys::get_text(self.0.id)
    }

    /// Sets the label's text. Relayouts, as walk does: a label's size
    /// hint is its text size.
    pub fn set_text(&self, text: &str) -> Result<()> {
        if self.text() == text {
            return Ok(());
        }
        sys::set_text(self.0.id, text)?;
        self.request_layout();
        self.0.raise_text_changed();
        Ok(())
    }

    /// The event raised when the text changes.
    pub fn text_changed(&self) -> Event {
        self.0.text_changed.clone()
    }

    /// Convenience for [`Label::text_changed`].
    pub fn on_text_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.text_changed.attach(handler);
    }
}

impl crate::core::sealed::Sealed for Label {}

impl Widget for Label {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
