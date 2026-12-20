//! A tab strip over full-area pages, port of walk's
//! `TabWidget`/`TabPage`.
//!
//! walk hosts an inner `SysTabControl32` in a wrapper window and
//! positions the page windows itself (`TCM_ADJUSTRECT`); xui keeps
//! the same two-window shape on Windows (the inner control is
//! sys-internal chrome, like the group box frame) while GTK uses
//! the native notebook. Pages are ordinary containers — they own
//! their own box layout and are never laid out by their parent
//! (the tab widget has no box layout of its own, which is also
//! what makes it a greedy leaf of *its* parent's box).
//!
//! v1 differences: the layout item is always greedy (walk unions
//! the current page's flags and min sizes through a bespoke item),
//! and a page's title is set when it is added.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::{Error, Result};
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// A page of a [`TabWidget`], a container in its own right (walk's
/// `TabPage` embeds a `Composite`): give it a layout and children.
#[derive(Clone)]
pub struct TabPage(pub(crate) Rc<Core>);

impl crate::core::sealed::Sealed for TabPage {}

impl Widget for TabPage {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

impl Container for TabPage {}

/// A widget showing one page at a time behind a tab strip, port of
/// walk's `TabWidget`.
#[derive(Clone)]
pub struct TabWidget(pub(crate) Rc<Core>);

impl TabWidget {
    /// Creates a tab widget with no pages as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<TabWidget> {
        let core = create_child(Kind::TabWidget, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(TabWidget(core))
    }

    /// Adds a page with `title` and returns it (walk's
    /// `TabWidget.Pages().Add`); the first page becomes the
    /// current one.
    pub fn add_page(&self, title: &str) -> Result<TabPage> {
        let core = create_child(Kind::Composite, self.core(), Orientation::Horizontal)?;
        // Pages start hidden; the first becomes current below.
        core.visible.set(false);
        self.add_child(&core)?;
        sys::tabwidget_add(self.0.id, core.id, title)?;
        if self.page_count() == 1 {
            self.set_current_index(0)?;
        } else {
            // A newly inserted page that is not selected must be
            // hidden natively too (Win32 pages are plain windows;
            // the call is a no-op for GTK's notebook, which
            // manages its own).
            let pages = self.0.children.borrow().clone();
            let ids: Vec<sys::NativeId> = pages.iter().map(|page| page.id).collect();
            sys::tabwidget_show_pages(&ids, self.current_index().max(0) as usize);
        }
        Ok(TabPage(core))
    }

    /// How many pages the widget has.
    pub fn page_count(&self) -> usize {
        self.0.children.borrow().len()
    }

    /// The page at `index`, if it exists.
    pub fn page(&self, index: usize) -> Option<TabPage> {
        self.0
            .children
            .borrow()
            .get(index)
            .map(|core| TabPage(core.clone()))
    }

    /// The current page's index, or -1 without pages (walk's
    /// `CurrentIndex`).
    pub fn current_index(&self) -> i32 {
        self.0
            .children
            .borrow()
            .iter()
            .position(|page| page.visible.get())
            .map(|index| index as i32)
            .unwrap_or(-1)
    }

    /// Shows the page at `index` (walk's `SetCurrentIndex`):
    /// selects the tab natively and publishes
    /// [`current_page_changed`]. An out-of-range index is an
    /// error, as in walk.
    ///
    /// [`current_page_changed`]: TabWidget::current_page_changed
    pub fn set_current_index(&self, index: i32) -> Result<()> {
        let pages = self.0.children.borrow().clone();
        let target = index as usize;
        if index < 0 || target >= pages.len() {
            return Err(Error::Invalid(format!(
                "tab page index {index} out of bounds"
            )));
        }
        if index == self.current_index() {
            return Ok(());
        }
        let ids: Vec<sys::NativeId> = pages.iter().map(|page| page.id).collect();
        sys::tabwidget_select(self.0.id, target, &ids)?;
        apply_current(&self.0, target);
        Ok(())
    }

    /// The event raised when the current page changes (walk's
    /// `CurrentIndexChanged`); raised for programmatic and user
    /// switches alike.
    pub fn current_page_changed(&self) -> Event {
        self.0.current_page_changed.clone()
    }

    /// Convenience for [`TabWidget::current_page_changed`].
    pub fn on_current_page_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.current_page_changed.attach(handler);
    }
}

impl crate::core::sealed::Sealed for TabWidget {}

impl Widget for TabWidget {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

impl Container for TabWidget {}

/// Records `index` as current — page visibility, event, relayout —
/// the portable half of walk's `onSelChange`. The native selection
/// and native visibility are the backends' side (they call this
/// after a user switch; `set_current_index` calls the native
/// select first).
pub(crate) fn apply_current(tab: &Rc<Core>, index: usize) {
    let pages = tab.children.borrow().clone();
    let ids: Vec<sys::NativeId> = pages.iter().map(|page| page.id).collect();
    // Native visibility: Win32 needs the ShowWindow (GTK's
    // notebook picks its own page; the call is a no-op there).
    sys::tabwidget_show_pages(&ids, index);
    for (position, page) in pages.iter().enumerate() {
        page.visible.set(position == index);
    }
    tab.raise_current_page_changed();
    crate::layout::request_layout(tab);
    // The page became visible before the layout resized it: its
    // show-time invalidation covered the old bounds only (the
    // gh-16 class).
    if let Some(page) = pages.get(index) {
        sys::invalidate(page.id);
    }
}
