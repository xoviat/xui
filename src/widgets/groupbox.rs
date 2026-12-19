//! A group box, port of walk's `GroupBox`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::geometry::Margins;
use crate::layout::{BoxLayout, Orientation};
use crate::sys;
use crate::widgets::create_child;

/// A labelled frame around a group of child widgets. Children are
/// laid out below the title, as walk's group box does with its
/// inner composite (`compositePos`).
#[derive(Clone)]
pub struct GroupBox(pub(crate) Rc<Core>);

impl GroupBox {
    /// Creates a group box as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<GroupBox> {
        let core = create_child(Kind::GroupBox, parent.core(), Orientation::Horizontal)?;
        // The title area below which children are laid out; the
        // backend measures it (walk's headerHeight).
        core.layout_inset.set(sys::layout_inset(core.id));
        // A default layout, as walk's inner composite gets from
        // CreateLayoutItemsForContainer: a horizontal box with zero
        // margins. An explicit set_layout replaces it.
        let layout = BoxLayout::horizontal();
        layout.set_margins(Margins::default());
        layout.set_container(&core);
        *core.layout.borrow_mut() = Some(Rc::new(layout));
        parent.add_child(&core)?;
        Ok(GroupBox(core))
    }

    /// Returns the title.
    pub fn title(&self) -> String {
        sys::get_text(self.0.id)
    }

    /// Sets the title. The title lives on the backend's frame
    /// window (Win32) or frame widget (GTK), which the backend
    /// tracks for this container.
    pub fn set_title(&self, title: &str) -> Result<()> {
        sys::set_title(self.0.id, title)
    }
}

impl crate::core::sealed::Sealed for GroupBox {}

impl Widget for GroupBox {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

impl Container for GroupBox {}
