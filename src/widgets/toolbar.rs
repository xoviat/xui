//! A row of buttons bound to actions, port of walk's `ToolBar`.
//!
//! walk docks toolbars from `MainWindow.ToolBarItems`; xui takes
//! the bar as an ordinary child (put it first in the window's
//! vertical box, as `examples/imageviewer` does) and actions are
//! added one by one — the same [`Action`] instances the menu uses,
//! so a click fires the same `triggered` event whichever surface
//! carries it. Buttons are text-only for now (walk's icons need
//! the icon API), and their enabled state is read at build time
//! rather than tracked live.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::layout::Orientation;
use crate::menu::{action_node, MenuNode};
use crate::sys;
use crate::widgets::create_child;

/// A toolbar, port of walk's `ToolBar`.
#[derive(Clone)]
pub struct ToolBar(pub(crate) Rc<Core>);

impl ToolBar {
    /// Creates an empty horizontal toolbar as a child of `parent`
    /// (walk's `NewToolBar`).
    pub fn new(parent: &dyn Container) -> Result<ToolBar> {
        Self::with_orientation(parent, Orientation::Horizontal)
    }

    /// Creates a toolbar with walk's `NewToolBarWithOrientation`:
    /// vertical bars stack their buttons (walk's `NewVerticalToolBar`,
    /// used for the page navigation of the multiplepages example).
    pub fn with_orientation(
        parent: &dyn Container,
        orientation: Orientation,
    ) -> Result<ToolBar> {
        let core = create_child(Kind::ToolBar, parent.core(), orientation)?;
        parent.add_child(&core)?;
        Ok(ToolBar(core))
    }

    /// Appends `action` as a button (walk's toolbar items share
    /// the action with the menu).
    pub fn add_action(&self, action: &crate::Action) -> Result<()> {
        self.push(action_node(action))
    }

    /// Appends a separator (walk's `Separator` toolbar item).
    pub fn add_separator(&self) -> Result<()> {
        self.push(MenuNode::Separator)
    }

    /// How many items (buttons and separators) the bar holds.
    pub fn item_count(&self) -> usize {
        self.0.tool_items.borrow().len()
    }

    fn push(&self, node: MenuNode) -> Result<()> {
        self.0.tool_items.borrow_mut().push(node);
        self.apply()
    }

    /// Rebuilds the native buttons from the portable list.
    fn apply(&self) -> Result<()> {
        let items = self.0.tool_items.borrow();
        sys::toolbar_set_items(self.0.id, items.as_slice())
    }
}

impl crate::core::sealed::Sealed for ToolBar {}

impl Widget for ToolBar {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
