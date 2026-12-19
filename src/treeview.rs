//! TreeView — a hierarchical item view, port of walk's
//! `treeview.go` and the `TreeItem`/`TreeModel` interfaces from
//! `models.go`.
//!
//! The model is a pair of object-safe traits: items expose their
//! text and children (lazily — a model may populate on first
//! count, as the filebrowser example's `Directory` does), and
//! the model exposes its roots plus one change event. walk has
//! four fine-grained model events (`ItemsReset`, `ItemChanged`,
//! `ItemInserted`, `ItemRemoved`); v1 collapses them to
//! [`TreeModel::items_changed`], which reloads the view — the
//! filebrowser example publishes none of them for the tree.
//!
//! Item images (walk's optional `Image()`) are not ported yet;
//! neither are `ItemAt`/`ItemHeight`/`TVN_GETDISPINFO`-style lazy
//! text — the text is read when an item is inserted.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::core::{Core, Kind, Widget};
use crate::error::Result;
use crate::event::{Event, PayloadEvent};
use crate::sys;

/// The concrete type behind a tree item (walk's type assertion
/// `item.(*Directory)`): `downcast::<Directory>(&item)`.
pub fn downcast<T: TreeItem>(item: &Rc<dyn TreeItem>) -> Option<&T> {
    (item.as_ref() as &dyn std::any::Any).downcast_ref::<T>()
}

/// One node of a tree (walk's `TreeItem` interface).
///
/// The `Any` supertrait gives Rust walk's type assertion:
/// `item.downcast_ref::<Directory>()` where walk writes
/// `item.(*Directory)`.
pub trait TreeItem: std::any::Any + 'static {
    /// The item's text (walk's `Text`).
    fn text(&self) -> String;

    /// The parent item, `None` for roots (walk's `Parent` —
    /// walk returns a nil interface there).
    fn parent(&self) -> Option<Weak<dyn TreeItem>>;

    /// The number of children (walk's `ChildCount`). Lazy models
    /// may populate here on first call, as walk's filebrowser
    /// `Directory` does.
    fn child_count(&self) -> usize;

    /// The child at `index` (walk's `ChildAt`).
    fn child_at(&self, index: usize) -> Option<Rc<dyn TreeItem>>;

    /// Whether the item has children — the expander's
    /// visibility. The default asks [`child_count`](Self::child_count);
    /// a model that can answer cheaper without populating
    /// overrides it (walk's optional `HasChilder`).
    fn has_child(&self) -> bool {
        self.child_count() > 0
    }
}

/// The data a [`TreeView`] shows (walk's `TreeModel` interface).
pub trait TreeModel: 'static {
    /// Whether the model prefers on-demand population (walk's
    /// `LazyPopulation`) — informational for the view; children
    /// are read lazily either way.
    fn lazy_population(&self) -> bool {
        false
    }

    /// The number of root items (walk's `RootCount`).
    fn root_count(&self) -> usize;

    /// The root at `index` (walk's `RootAt`).
    fn root_at(&self, index: usize) -> Option<Rc<dyn TreeItem>>;

    /// Published when the structure changed — the view reloads
    /// (walk's `ItemsReset`/`ItemChanged`/`ItemInserted`/
    /// `ItemRemoved`, collapsed to one refresh event for v1).
    fn items_changed(&self) -> Event;
}

/// A weak handle to a [`TreeView`], for use in that view's own
/// handlers — the events live inside it, so a strong capture
/// would be the `Rc` cycle the widget docs describe (the
/// [`NotifyIconWeak`](crate::NotifyIconWeak) pattern).
#[derive(Clone)]
pub struct TreeViewWeak {
    core: Weak<Core>,
}

impl TreeViewWeak {
    /// Re-upgrades while the view lives.
    pub fn upgrade(&self) -> Option<TreeView> {
        let core = self.core.upgrade()?;
        Some(TreeView {
            core,
            model: RefCell::new(None),
        })
    }
}

/// A hierarchical item view (walk's `TreeView`).
pub struct TreeView {
    core: Rc<Core>,
    model: RefCell<Option<Rc<dyn TreeModel>>>,
}

impl TreeView {
    /// Creates a tree view under `parent` (walk's
    /// `NewTreeView`).
    pub fn new(parent: &dyn crate::core::Container) -> Result<TreeView> {
        let core = crate::widgets::create_child(
            Kind::TreeView,
            parent.core(),
            crate::layout::Orientation::Vertical,
        )?;
        parent.add_child(&core)?;
        Ok(TreeView {
            core,
            model: RefCell::new(None),
        })
    }

    /// A weak handle for handlers attached to this view's events
    /// (see [`TreeViewWeak`]).
    pub fn downgrade(&self) -> TreeViewWeak {
        TreeViewWeak {
            core: Rc::downgrade(&self.core),
        }
    }

    /// The model currently shown (walk's `Model`).
    pub fn model(&self) -> Option<Rc<dyn TreeModel>> {
        self.model.borrow().clone()
    }

    /// Sets the model and (re)builds the roots (walk's
    /// `SetModel`). `None` clears the view.
    pub fn set_model(&self, model: Option<Rc<dyn TreeModel>>) -> Result<()> {
        *self.model.borrow_mut() = model.clone();
        sys::tree_set_model(self.core.id, model.as_ref())
    }

    /// The selected item (walk's `CurrentItem`); `None` when
    /// nothing is selected.
    pub fn current_item(&self) -> Option<Rc<dyn TreeItem>> {
        sys::tree_current_item(self.core.id)
    }

    /// Selects `item`, inserting and expanding its ancestors if
    /// the model has not populated them yet (walk's
    /// `SetCurrentItem`).
    pub fn set_current_item(&self, item: &Rc<dyn TreeItem>) -> Result<()> {
        sys::tree_select_item(self.core.id, item)
    }

    /// Scrolls the item into view (walk's `EnsureVisible`).
    pub fn ensure_visible(&self, item: &Rc<dyn TreeItem>) -> Result<()> {
        sys::tree_ensure_visible(self.core.id, item)
    }

    /// Whether `item` is expanded (walk's `Expanded`).
    pub fn expanded(&self, item: &Rc<dyn TreeItem>) -> bool {
        sys::tree_expanded(self.core.id, item)
    }

    /// Expands or collapses `item` (walk's `SetExpanded`).
    pub fn set_expanded(&self, item: &Rc<dyn TreeItem>, expanded: bool) -> Result<()> {
        sys::tree_set_expanded(self.core.id, item, expanded)
    }

    /// Published when the selection changes; read the new item
    /// with [`current_item`](Self::current_item) (walk passes it
    /// to `CurrentItemChanged` handlers directly).
    pub fn current_item_changed(&self) -> Event {
        self.core.tree_current_item_changed.clone()
    }

    /// Convenience for [`current_item_changed`](Self::current_item_changed).
    pub fn on_current_item_changed<F: Fn() + 'static>(&self, handler: F) {
        self.core.tree_current_item_changed.attach(handler);
    }

    /// Published when an item is activated (double click or
    /// Enter; walk's `ItemActivated`).
    pub fn item_activated(&self) -> Event {
        self.core.tree_item_activated.clone()
    }

    /// Convenience for [`item_activated`](Self::item_activated).
    pub fn on_item_activated<F: Fn() + 'static>(&self, handler: F) {
        self.core.tree_item_activated.attach(handler);
    }

    /// Published when an item was expanded or collapsed (walk's
    /// `ExpandedChanged`); the handler receives the
    /// [`TreeExpansion`] — the item and its new state — as its
    /// payload.
    pub fn expanded_changed(&self) -> PayloadEvent<TreeExpansion> {
        self.core.tree_expanded_changed.clone()
    }

    /// Convenience for [`expanded_changed`](Self::expanded_changed).
    pub fn on_expanded_changed<F: Fn(&TreeExpansion) + 'static>(&self, handler: F) {
        self.core.tree_expanded_changed.attach(handler);
    }
}

impl crate::core::sealed::Sealed for TreeView {}

impl Widget for TreeView {
    fn core(&self) -> &Rc<Core> {
        &self.core
    }
}

/// What an expansion change reports (walk's `TreeItemEvent`):
/// the item and whether it is now expanded.
#[derive(Clone)]
pub struct TreeExpansion {
    pub item: Rc<dyn TreeItem>,
    pub expanded: bool,
}

/// The backends publish the three view events through the core
/// (the registry lookup gives them the `TreeView`'s slot); the
/// expansion payload is built here, reading the new state back
/// from the platform.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn raise_expanded_changed(core: &Core, item: Rc<dyn TreeItem>) {
    let expanded = crate::sys::tree_expanded(core.id, &item);
    core.raise_tree_expanded_changed(TreeExpansion { item, expanded });
}
