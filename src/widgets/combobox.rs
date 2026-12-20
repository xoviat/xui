//! A combo box, port of walk's `NewDropDownBox` — the list-only
//! variant (`CBS_DROPDOWNLIST`); walk's editable `NewComboBox`
//! (a subclassed edit child) and its `Model`/`BindingMember`
//! machinery are not ported.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::{Error, Result};
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

#[derive(Clone)]
pub struct ComboBox(pub(crate) Rc<Core>);

impl ComboBox {
    /// Creates an empty combo box as a child of `parent` —
    /// walk's non-editable `NewDropDownBox`. Not implemented on
    /// macOS yet.
    pub fn new(parent: &dyn Container) -> Result<ComboBox> {
        let core = create_child(Kind::ComboBox, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(ComboBox(core))
    }

    /// Replaces the items (walk drives this through a `Model`;
    /// xui's v1 takes the strings directly). Rebuilding clears
    /// the selection, which publishes like a user's change.
    pub fn set_items<I: IntoIterator<Item = impl Into<String>>>(&self, items: I) {
        let items: Vec<String> = items.into_iter().map(Into::into).collect();
        sys::combo_set_items(self.0.id, &items);
        // Rebuilding clears the selection, so the index is back
        // at -1; announce it the way a user's change would.
        self.0.raise_current_index_changed();
    }

    /// The current items (read back from the native control).
    pub fn items(&self) -> Vec<String> {
        sys::combo_items(self.0.id)
    }

    /// The item at `index` (walk's model read — xui reads the
    /// native control).
    pub fn item_text(&self, index: usize) -> String {
        sys::combo_item_text(self.0.id, index)
    }

    /// The selected index, or -1 when nothing is selected.
    pub fn current_index(&self) -> i32 {
        sys::combo_current_index(self.0.id)
    }

    /// Selects an item by index (-1 clears the selection, as in
    /// walk) and publishes
    /// [`current_index_changed`](ComboBox::current_index_changed).
    /// An index past the items is walk's "invalid index" error.
    pub fn set_current_index(&self, index: i32) -> Result<()> {
        if index != -1 && (index < 0 || index as usize >= sys::combo_item_count(self.0.id)) {
            return Err(Error::Invalid("combo index out of range".into()));
        }
        if sys::combo_current_index(self.0.id) == index {
            return Ok(());
        }
        sys::combo_set_current_index(self.0.id, index);
        self.0.raise_current_index_changed();
        Ok(())
    }

    /// The event raised when the selection changes — by the user
    /// or by [`set_current_index`](ComboBox::set_current_index).
    pub fn current_index_changed(&self) -> Event {
        self.0.current_index_changed.clone()
    }

    /// Convenience for [`ComboBox::current_index_changed`].
    pub fn on_current_index_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.current_index_changed.attach(handler);
    }
}

impl crate::core::sealed::Sealed for ComboBox {}

impl Widget for ComboBox {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
