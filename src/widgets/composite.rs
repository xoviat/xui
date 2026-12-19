//! A composite container, port of walk's `Composite`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::layout::Orientation;
use crate::widgets::create_child;

/// A container for child widgets, laid out by the [`BoxLayout`] set
/// on it. Without a layout its children keep the bounds the program
/// gave them, as in walk.
///
/// [`BoxLayout`]: crate::BoxLayout
#[derive(Clone)]
pub struct Composite(pub(crate) Rc<Core>);

impl Composite {
    /// Creates a composite as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<Composite> {
        let core = create_child(Kind::Composite, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(Composite(core))
    }
}

impl crate::core::sealed::Sealed for Composite {}

impl Widget for Composite {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

impl Container for Composite {}
