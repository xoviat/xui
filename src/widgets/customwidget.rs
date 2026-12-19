//! A widget the application draws itself, port of walk's
//! `CustomWidget`.

use std::rc::Rc;

use crate::canvas::{Canvas, PaintMode};
use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::geometry::Rectangle;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// A widget whose content the application draws with a
/// [`Canvas`], port of walk's `CustomWidget`.
///
/// The widget is greedy in the layout (it takes the excess space of
/// its box, like walk's `GreedyLayoutItem`), and every repaint calls
/// the paint callback with the region to update. The callback is
/// fixed at construction, as in walk's constructors.
#[derive(Clone)]
pub struct CustomWidget(pub(crate) Rc<Core>);

impl CustomWidget {
    /// Creates a custom-draw widget as a child of `parent`. `paint`
    /// runs on every repaint with the region to update; panics in it
    /// are contained at the native callback boundary, like event
    /// handler panics.
    pub fn new(
        parent: &dyn Container,
        paint: impl Fn(&mut Canvas, Rectangle) + 'static,
    ) -> Result<CustomWidget> {
        let core = create_child(Kind::CustomWidget, parent.core(), Orientation::Horizontal)?;
        *core.paint.borrow_mut() = Some(Box::new(paint));
        parent.add_child(&core)?;
        Ok(CustomWidget(core))
    }

    /// Returns how the background is handled around the paint
    /// callback (walk's `PaintMode`; see there for the platform
    /// differences).
    pub fn paint_mode(&self) -> PaintMode {
        self.0.paint_mode.get()
    }

    /// Sets how the background is handled around the paint callback.
    pub fn set_paint_mode(&self, mode: PaintMode) {
        self.0.paint_mode.set(mode);
    }

    /// Returns whether resizing the widget triggers a repaint
    /// (walk's `InvalidatesOnResize`). GTK repaints on every resize
    /// regardless, so this only has an effect on Windows.
    pub fn invalidates_on_resize(&self) -> bool {
        self.0.invalidates_on_resize.get()
    }

    /// Sets whether resizing the widget triggers a repaint.
    pub fn set_invalidates_on_resize(&self, value: bool) {
        self.0.invalidates_on_resize.set(value);
    }

    /// Requests a repaint of the whole widget (walk's `Invalidate`).
    /// The paint callback runs on the next frame, on the UI thread.
    pub fn invalidate(&self) {
        sys::invalidate(self.0.id);
    }
}

impl crate::core::sealed::Sealed for CustomWidget {}

impl Widget for CustomWidget {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
