//! A list box, port of walk's `ListBox` (the string-list subset:
//! walk's `Model`/`BindingMember` machinery needs data binding and
//! is not ported).

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// A single-selection list of string items, port of walk's
/// `ListBox`. Events fire for user selection changes; the
/// programmatic [`set_current_index`](ListBox::set_current_index)
/// publishes `current_index_changed` exactly once (the native
/// control does not notify for programmatic changes).
#[derive(Clone)]
pub struct ListBox(pub(crate) Rc<Core>);

impl ListBox {
    /// Creates an empty list box as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<ListBox> {
        let core = create_child(Kind::ListBox, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(ListBox(core))
    }

    /// Replaces the items. Walk drives this through a `Model`;
    /// xui's v1 takes the strings directly.
    pub fn set_items<I: IntoIterator<Item = impl Into<String>>>(&self, items: I) {
        let items: Vec<String> = items.into_iter().map(Into::into).collect();
        sys::list_set_items(self.0.id, &items);
        // Rebuilding clears the selection, so the index is back at
        // -1; announce it the way a user's change would.
        self.0.raise_current_index_changed();
    }

    /// The current items (read back from the native control).
    pub fn items(&self) -> Vec<String> {
        sys::list_items(self.0.id)
    }

    /// The selected index, or -1 when nothing is selected.
    pub fn current_index(&self) -> i32 {
        sys::list_current_index(self.0.id)
    }

    /// Selects an item by index (-1 clears the selection) and
    /// publishes [`current_index_changed`](ListBox::current_index_changed).
    pub fn set_current_index(&self, index: i32) {
        if sys::list_current_index(self.0.id) == index {
            return;
        }
        sys::list_set_current_index(self.0.id, index);
        self.0.raise_current_index_changed();
    }

    /// The event raised when the selection changes — by the user
    /// or by [`set_current_index`](ListBox::set_current_index).
    pub fn current_index_changed(&self) -> Event {
        self.0.current_index_changed.clone()
    }

    /// Convenience for [`ListBox::current_index_changed`].
    pub fn on_current_index_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.current_index_changed.attach(handler);
    }

    /// The event raised when the user activates an item (a double
    /// click, walk's `LBN_DBLCLK`).
    pub fn item_activated(&self) -> Event {
        self.0.item_activated.clone()
    }

    /// Convenience for [`ListBox::item_activated`].
    pub fn on_item_activated<F: Fn() + 'static>(&self, handler: F) {
        self.0.item_activated.attach(handler);
    }
}

impl Widget for ListBox {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
