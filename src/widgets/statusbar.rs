//! A status bar with clickable items, port of walk's `StatusBar`.
//!
//! walk docks the bar to the bottom of the main window itself (it
//! re-parents the native control and shrinks the form's layout
//! area); xui takes it as an ordinary child — put it last in a
//! vertical box for the same result. The items, their widths and
//! the click events follow walk's `StatusBarItem`/
//! `StatusBarItemList`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::core::{Container, Core, Kind, Widget};
use crate::error::{Error, Result};
use crate::event::Event;
use crate::geometry::HAlign;
use crate::layout::Orientation;
use crate::sys::{self, StatusItemSpec};
use crate::widgets::create_child;

/// One section of a status bar, port of walk's `StatusBarItem`:
/// text, optional tool tip text, a width in 1/96 inch units, and
/// a `clicked` event. Cheap `Clone` handle; items are identified
/// by pointer, as walk's list operations are.
#[derive(Clone)]
pub struct StatusBarItem(pub(crate) Rc<ItemInner>);

/// The state behind a [`StatusBarItem`].
pub(crate) struct ItemInner {
    pub(crate) text: RefCell<String>,
    pub(crate) tool_tip: RefCell<String>,
    pub(crate) width96: Cell<i32>,
    pub(crate) clicked: Event,
    /// The bar containing this item, if any (walk's
    /// `StatusBarItem.sb`).
    pub(crate) bar: RefCell<Option<Weak<Core>>>,
}

impl StatusBarItem {
    /// Creates an item not yet in any bar; walk's default width is
    /// 100 (1/96 inch units).
    pub fn new() -> StatusBarItem {
        StatusBarItem(Rc::new(ItemInner {
            text: RefCell::new(String::new()),
            tool_tip: RefCell::new(String::new()),
            width96: Cell::new(100),
            clicked: Event::new(),
            bar: RefCell::new(None),
        }))
    }

    /// Returns the item's text (alignment tabs included, as
    /// stored).
    pub fn text(&self) -> String {
        self.0.text.borrow().clone()
    }

    /// Sets the text, re-applying the bar's parts. A leading tab
    /// aligns the text in its part: one tab centers, two
    /// right-align (walk's status bar convention, parsed portably
    /// so GTK aligns the same way).
    pub fn set_text(&self, text: &str) -> Result<()> {
        if *self.0.text.borrow() == text {
            return Ok(());
        }
        *self.0.text.borrow_mut() = text.to_string();
        self.apply_if_owned()
    }

    /// Returns the item's tool tip text.
    pub fn tool_tip(&self) -> String {
        self.0.tool_tip.borrow().clone()
    }

    /// Sets the item's tool tip text (walk's `ToolTipText`).
    pub fn set_tool_tip(&self, tool_tip: &str) -> Result<()> {
        if *self.0.tool_tip.borrow() == tool_tip {
            return Ok(());
        }
        *self.0.tool_tip.borrow_mut() = tool_tip.to_string();
        self.apply_if_owned()
    }

    /// Returns the item's width in 1/96 inch units.
    pub fn width(&self) -> i32 {
        self.0.width96.get()
    }

    /// Sets the item's width in 1/96 inch units, re-partitioning
    /// the bar (walk's `SetWidth`). A single item stretches over
    /// the whole bar instead, as walk's parts do.
    pub fn set_width(&self, width: i32) -> Result<()> {
        if self.0.width96.get() == width {
            return Ok(());
        }
        self.0.width96.set(width);
        self.apply_if_owned()
    }

    /// Published when the user clicks this item (walk's
    /// `Clicked`, from the status bar's `NM_CLICK`).
    pub fn clicked(&self) -> Event {
        self.0.clicked.clone()
    }

    /// Convenience for [`StatusBarItem::clicked`].
    pub fn on_clicked<F: Fn() + 'static>(&self, handler: F) {
        self.0.clicked.attach(handler);
    }

    fn apply_if_owned(&self) -> Result<()> {
        let Some(core) = self.0.bar.borrow().as_ref().and_then(Weak::upgrade) else {
            return Ok(());
        };
        apply(&core)
    }
}

impl Default for StatusBarItem {
    fn default() -> Self {
        Self::new()
    }
}

/// A status bar showing a row of items, port of walk's
/// `StatusBar`.
#[derive(Clone)]
pub struct StatusBar(pub(crate) Rc<Core>);

impl StatusBar {
    /// Creates a status bar as a child of `parent`. It starts
    /// hidden and appears with the first item, as walk's
    /// `update` behaves.
    pub fn new(parent: &dyn Container) -> Result<StatusBar> {
        let core = create_child(Kind::StatusBar, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        StatusBar(core.clone()).set_visible(false);
        Ok(StatusBar(core))
    }

    /// The bar's item list (walk's `Items()`).
    pub fn items(&self) -> StatusBarItems {
        StatusBarItems {
            core: self.0.clone(),
        }
    }
}

impl crate::core::sealed::Sealed for StatusBar {}

impl Widget for StatusBar {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

/// The item list of a [`StatusBar`], port of walk's
/// `StatusBarItemList`. Mutations re-apply the native bar; a
/// failed apply rolls the list back, as walk's do.
#[derive(Clone)]
pub struct StatusBarItems {
    core: Rc<Core>,
}

impl StatusBarItems {
    /// How many items the bar has.
    pub fn len(&self) -> usize {
        self.core.status_items.borrow().len()
    }

    /// Whether the bar has no items.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The item at `index`, if it exists.
    pub fn at(&self, index: usize) -> Option<StatusBarItem> {
        self.core
            .status_items
            .borrow()
            .get(index)
            .map(|inner| StatusBarItem(inner.clone()))
    }

    /// Whether `item` is in this bar (walk's `Contains`).
    pub fn contains(&self, item: &StatusBarItem) -> bool {
        self.core
            .status_items
            .borrow()
            .iter()
            .any(|inner| Rc::ptr_eq(inner, &item.0))
    }

    /// Appends an item (walk's `Add`).
    pub fn add(&self, item: StatusBarItem) -> Result<()> {
        self.insert(self.len(), item)
    }

    /// Inserts an item at `index` (walk's `Insert`); the item must
    /// not already be in a bar.
    pub fn insert(&self, index: usize, item: StatusBarItem) -> Result<()> {
        if item.0.bar.borrow().is_some() {
            return Err(Error::Invalid(
                "item already contained in a status bar".into(),
            ));
        }
        if index > self.len() {
            return Err(Error::Invalid(format!(
                "status bar insert index {index} out of bounds"
            )));
        }
        *item.0.bar.borrow_mut() = Some(Rc::downgrade(&self.core));
        self.core
            .status_items
            .borrow_mut()
            .insert(index, item.0.clone());
        if let Err(err) = apply(&self.core) {
            self.core.status_items.borrow_mut().remove(index);
            *item.0.bar.borrow_mut() = None;
            let _ = apply(&self.core);
            return Err(err);
        }
        Ok(())
    }

    /// Removes an item (walk's `Remove`); no-op if it is not in
    /// this bar.
    pub fn remove(&self, item: &StatusBarItem) -> Result<()> {
        let Some(index) = self.index_of(item) else {
            return Ok(());
        };
        self.remove_at(index)
    }

    /// Removes the item at `index` (walk's `RemoveAt`).
    pub fn remove_at(&self, index: usize) -> Result<()> {
        let removed = {
            let mut items = self.core.status_items.borrow_mut();
            if index >= items.len() {
                return Err(Error::Invalid(format!(
                    "status bar remove index {index} out of bounds"
                )));
            }
            items.remove(index)
        };
        let owner = removed.bar.replace(None);
        if let Err(err) = apply(&self.core) {
            // Roll back, as walk does.
            *removed.bar.borrow_mut() = owner;
            self.core
                .status_items
                .borrow_mut()
                .insert(index, removed.clone());
            let _ = apply(&self.core);
            return Err(err);
        }
        Ok(())
    }

    /// Removes every item (walk's `Clear`).
    pub fn clear(&self) -> Result<()> {
        let old = std::mem::take(&mut *self.core.status_items.borrow_mut());
        for item in &old {
            *item.bar.borrow_mut() = None;
        }
        if let Err(err) = apply(&self.core) {
            for item in &old {
                *item.bar.borrow_mut() = Some(Rc::downgrade(&self.core));
            }
            *self.core.status_items.borrow_mut() = old;
            let _ = apply(&self.core);
            return Err(err);
        }
        Ok(())
    }

    fn index_of(&self, item: &StatusBarItem) -> Option<usize> {
        self.core
            .status_items
            .borrow()
            .iter()
            .position(|inner| Rc::ptr_eq(inner, &item.0))
    }
}

/// Rebuilds the native bar from the current items — walk's
/// `StatusBar.update` (the bar is visible only while it has
/// items).
fn apply(core: &Rc<Core>) -> Result<()> {
    let count = core.status_items.borrow().len();
    StatusBar(core.clone()).set_visible(count > 0);
    if count == 0 {
        // Nothing to partition; the bar is hidden.
        return Ok(());
    }
    let specs = core
        .status_items
        .borrow()
        .iter()
        .map(|inner| spec_of(inner))
        .collect::<Vec<_>>();
    sys::statusbar_set_items(core.id, &specs)
}

/// One item as the backends apply it: text with the alignment
/// tabs removed, tool tip, width, alignment.
fn spec_of(item: &ItemInner) -> StatusItemSpec {
    let text = item.text.borrow();
    let (halign, text) = parse_alignment(&text);
    StatusItemSpec {
        text,
        tool_tip: item.tool_tip.borrow().clone(),
        width96: item.width96.get(),
        halign,
    }
}

/// The status bar text convention: leading tabs select the
/// alignment (`"\tcenter"`, `"\t\tright"`), the rest is the text.
/// walk leaves the tabs in for the Win32 control to interpret;
/// parsing them here aligns GTK the same way (and macOS strips
/// them with everything else once the bar is ported).
fn parse_alignment(text: &str) -> (HAlign, String) {
    let mut rest = text;
    let mut halign = HAlign::Near;
    while let Some(stripped) = rest.strip_prefix('\t') {
        halign = if halign == HAlign::Near {
            HAlign::Center
        } else {
            HAlign::Far
        };
        rest = stripped;
    }
    (halign, rest.to_string())
}
