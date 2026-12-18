//! The drawing surface a [`CustomWidget`](crate::CustomWidget) paint
//! callback receives, and the paint modes that control how the
//! background is handled around it.
//!
//! The canvas wraps the platform's paint context (a Win32 `HDC`, a
//! cairo context) behind an opaque id, so no toolkit type crosses
//! the sys seam — the primitives below dispatch through it like
//! every other backend call.

use crate::geometry::{Alignment2D, Point, Rectangle};
use crate::sys::{self, NativeId};
use crate::Color;

/// The paint callback of a [`CustomWidget`](crate::CustomWidget):
/// draws `update_bounds` (in native pixels) of the widget. Port of
/// walk's `PaintFunc`; xui has only walk's non-deprecated pixels
/// variant — the 1/96" one is deprecated even there.
pub type PaintFunc = Box<dyn Fn(&mut Canvas, Rectangle)>;

/// How the background is handled around the paint callback, port of
/// walk's `PaintMode`.
///
/// The distinction exists for Win32, where the system can erase or
/// double-buffer around the callback. GTK composites every frame
/// itself and AppKit is gated, so on Linux the mode is recorded but
/// has no effect: unpainted pixels show the theme background either
/// way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PaintMode {
    /// Erase the background before the callback (walk's default).
    #[default]
    Normal,
    /// The callback clears the background itself; single buffered.
    NoErase,
    /// The callback clears the background; double buffered.
    Buffered,
}

/// A drawing surface for one paint: wraps the native paint context
/// (Win32 `HDC`, GTK `cairo_t`) behind an opaque id. Created by the
/// backend for each repaint and passed to the paint callback.
pub struct Canvas {
    id: NativeId,
}

impl Canvas {
    // The Windows and Linux backends build canvases from their
    // paint contexts; macOS gates CustomWidget, so nothing there
    // constructs one yet.
    #[allow(dead_code)]
    pub(crate) fn from_context(id: NativeId) -> Self {
        Self { id }
    }

    /// Fills `rect` with `color`.
    pub fn fill_rect(&mut self, rect: Rectangle, color: Color) {
        sys::canvas_fill_rect(self.id, rect, color);
    }

    /// Draws the one-pixel outline of `rect`.
    pub fn stroke_rect(&mut self, rect: Rectangle, color: Color) {
        sys::canvas_stroke_rect(self.id, rect, color);
    }

    /// Draws a one-pixel line from `from` to `to`.
    pub fn draw_line(&mut self, from: Point, to: Point, color: Color) {
        sys::canvas_draw_line(self.id, from, to, color);
    }

    /// Draws single-line `text` inside `rect`, aligned as `alignment`
    /// says (horizontal and vertical parts), clipped to the rect.
    ///
    /// The font is the platform's default widget font; walk's
    /// `Canvas.DrawText` takes a font parameter, which xui does not
    /// expose yet.
    pub fn draw_text(
        &mut self,
        rect: Rectangle,
        text: &str,
        color: Color,
        alignment: Alignment2D,
    ) {
        sys::canvas_draw_text(self.id, rect, text, color, alignment);
    }

    /// Draws `image` (straight-alpha RGBA pixels) stretched into
    /// `bounds`, in native pixels — walk's
    /// `Canvas.DrawImageStretchedPixels`.
    ///
    /// Crate-visible for now: walk's public `Image` type (with its
    /// constructors and file formats) arrives later; the image
    /// view loads its display state through this path.
    pub(crate) fn draw_image(&mut self, image: &image::RgbaImage, bounds: Rectangle) {
        sys::canvas_draw_image(self.id, image, bounds);
    }
}
