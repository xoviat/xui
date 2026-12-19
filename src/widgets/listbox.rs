//! A list box, port of walk's `ListBox` (the string-list subset:
//! walk's `Model`/`BindingMember` machinery needs data binding and
//! is not ported).

use std::rc::Rc;

use crate::canvas::Canvas;
use crate::color::Color;
use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::event::Event;
use crate::geometry::Rectangle;
use crate::layout::Orientation;
use crate::sys::{self, NativeId};
use crate::widgets::create_child;

/// Per-item drawing for a list box, port of walk's
/// `ListItemStyler` interface.
///
/// The backends call it while they own-draw an item: heights
/// first ([`default_item_height`](ItemStyler::default_item_height)
/// for the baseline, [`item_height`](ItemStyler::item_height)
/// per row), then [`style_item`](ItemStyler::style_item) with a
/// [`ListItemStyle`] carrying the item's text, bounds and a
/// canvas. The canvas is Windows-only in v1 (GTK keeps native
/// row rendering and applies the heights; the drawing calls
/// become no-ops there — walk's example measures and draws
/// through it, so on GTK it degrades to plain rows, documented
/// in the inventory).
///
/// The methods take a [`TextMeasurer`] for the text measurements
/// walk's styler makes through a canvas (`lb.MeasureText`) —
/// passing it in keeps the styler free to hold the list box
/// without an `Rc` cycle (the list owns the styler).
pub trait ItemStyler {
    /// The height for one item when nothing better is known
    /// (walk's `DefaultItemHeight`) — the owner-draw baseline.
    fn default_item_height(&self, dpi: u32, measure: &dyn TextMeasurer) -> i32;

    /// The height for the item with `text` at `width` (walk's
    /// `ItemHeight(index, width)` — xui passes the text instead
    /// of an index into the styler's own model).
    fn item_height(&self, text: &str, width: i32, dpi: u32, measure: &dyn TextMeasurer) -> i32;

    /// Whether [`item_height`](ItemStyler::item_height) depends
    /// on the width (walk's `ItemHeightDependsOnWidth`): when
    /// set, a resize re-measures every row.
    fn item_height_depends_on_width(&self) -> bool {
        false
    }

    /// Draws one item (walk's `StyleItem`): read the style's
    /// fields, optionally change the colors, draw through the
    /// canvas. `dpi` is the list's (walk's styler reads
    /// `lb.DPI()` itself).
    fn style_item(&self, style: &mut ListItemStyle, measure: &dyn TextMeasurer, dpi: u32);
}

/// Text measurement for the item styler (walk's
/// `lb.MeasureText` through a canvas) — the backends build one
/// over the list box while they call the styler.
pub trait TextMeasurer {
    /// Measures `text` with the list's font inside `max_width`
    /// pixels (walk's `Canvas.MeasureTextPixels`).
    fn measure_text(&self, text: &str, max_width: i32, word_break: bool) -> crate::geometry::Size;
}

/// The measurer the backends pass to the styler — just the
/// list's id (no widget handle, so no cycle back into the
/// styler's owner).
pub(crate) struct ListMeasure(pub(crate) NativeId);

impl TextMeasurer for ListMeasure {
    fn measure_text(&self, text: &str, max_width: i32, word_break: bool) -> crate::geometry::Size {
        match sys::lookup(self.0) {
            Some(core) => sys::measure_text(&core, text, max_width, word_break),
            None => crate::geometry::Size::default(),
        }
    }
}

/// What one item is drawn with, port of walk's `ListItemStyle`.
///
/// The backend fills the defaults (selection-aware colors, walk's
/// themeSelected/themeNormal choices) and provides the canvas
/// while it owns the item's device context; the styler may
/// change the colors and draw.
pub struct ListItemStyle {
    /// The item's index (walk's `Index`).
    pub index: usize,
    /// The item's text — xui passes it here (walk's styler
    /// reads its own model).
    pub text: String,
    /// The item's area in native pixels (walk's `BoundsPixels`).
    pub bounds: Rectangle,
    /// The row background (walk sets the selection-aware default;
    /// the styler may override it before `draw_background`).
    pub background_color: Color,
    /// The row text color (walk's `TextColor`).
    pub text_color: Color,
    /// A line color for separators (walk's `LineColor`).
    pub line_color: Color,
    /// The drawing surface for this item — `None` on platforms
    /// without the owner-draw canvas (GTK v1).
    pub canvas: Option<Canvas>,
}

impl ListItemStyle {
    /// Fills [`background_color`](Self::background_color) over
    /// the item's bounds (walk's `DrawBackground`); a no-op
    /// without a canvas.
    pub fn draw_background(&mut self) {
        if let Some(canvas) = self.canvas.as_mut() {
            canvas.fill_rect(self.bounds, self.background_color);
        }
    }

    /// Draws `text` inside `bounds` with the style's text color
    /// (walk's `DrawText`; `word_break` is walk's
    /// `TextWordbreak`, ellipsis is not ported yet).
    pub fn draw_text(&mut self, text: &str, bounds: Rectangle, word_break: bool) {
        if let Some(canvas) = self.canvas.as_mut() {
            canvas.draw_text_styled(
                bounds,
                text,
                None,
                self.text_color,
                crate::geometry::Alignment2D::HNearVNear,
                word_break,
            );
        }
    }

    /// The drawing surface, if the platform provided one
    /// (walk's `Canvas`).
    pub fn canvas(&mut self) -> Option<&mut Canvas> {
        self.canvas.as_mut()
    }
}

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

    /// The item at `index` (walk's model read — xui reads the
    /// native control).
    pub fn item_text(&self, index: usize) -> String {
        sys::list_item_text(self.0.id, index)
    }

    /// Appends one item (walk's model `PublishItemsInserted` +
    /// the view's insert) and re-applies the item heights when
    /// a styler is set.
    pub fn append_item(&self, text: impl Into<String>) {
        sys::list_append_item(self.0.id, &text.into());
        self.apply_item_heights();
    }

    /// Whether `index` is scrolled into view (walk's
    /// `ItemVisible`).
    pub fn item_visible(&self, index: usize) -> bool {
        sys::list_item_visible(self.0.id, index)
    }

    /// Scrolls `index` into view (walk's `EnsureItemVisible`).
    pub fn ensure_item_visible(&self, index: usize) {
        sys::list_ensure_visible(self.0.id, index);
    }

    /// Sets the item styler (walk's `SetItemStyler`): the list
    /// switches to owner-drawing and the heights/style flow
    /// through the trait from then on.
    pub fn set_item_styler(&self, styler: Box<dyn ItemStyler>) {
        *self.0.item_styler.borrow_mut() = Some(styler);
        let _ = sys::list_set_owner_draw(self.0.id, true);
        self.0.list_last_width.set(0); // force a re-measure
        self.apply_item_heights();
    }

    /// Re-applies every item's height through the styler (walk's
    /// `ensureVisibleItemsHeightUpToDate` on insert/resize).
    pub fn apply_item_heights(&self) {
        let styler = self.0.item_styler.borrow();
        let Some(styler) = styler.as_ref() else {
            return;
        };
        let dpi = sys::dpi(self.0.id);
        let width = sys::client_size(self.0.id).width;
        let measure = ListMeasure(self.0.id);
        for index in 0..sys::list_item_count(self.0.id) {
            let text = sys::list_item_text(self.0.id, index);
            let height = styler.item_height(&text, width, dpi, &measure);
            sys::list_set_item_height(self.0.id, index, height);
        }
        self.0.list_last_width.set(width);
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

impl crate::core::sealed::Sealed for ListBox {}

impl Widget for ListBox {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
