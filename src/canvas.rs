//! The drawing surface a [`CustomWidget`](crate::CustomWidget) paint
//! callback receives, and the paint modes that control how the
//! background is handled around it.
//!
//! The canvas wraps the platform's paint context (a Win32 `HDC`, a
//! cairo context) behind an opaque id, so no toolkit type crosses
//! the sys seam — the primitives below dispatch through it like
//! every other backend call.

use crate::bitmap::Bitmap;
use crate::geometry::{Alignment2D, Point, Rectangle};
use crate::sys::{self, NativeId};
use crate::Color;

/// The paint callback of a [`CustomWidget`](crate::CustomWidget):
/// draws `bounds` — the widget's full client area in native
/// pixels. The platform clip still limits actual updates to the
/// damaged region, so coordinates can be client-relative on every
/// backend (walk's examples read `ClientBounds` the same way).
/// Port of walk's `PaintFunc`; xui has only walk's non-deprecated
/// pixels variant — the 1/96" one is deprecated even there.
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

    /// Fills `rect` with an ellipse of `color` (walk's
    /// `FillEllipse` with a solid brush).
    pub fn fill_ellipse(&mut self, rect: Rectangle, color: Color) {
        sys::canvas_fill_ellipse(self.id, rect, color, false);
    }

    /// Fills `rect` with a cross-hatched ellipse of `color`
    /// (walk's `FillEllipse` with `HatchBrush`, `HatchCross` =
    /// GDI's `HS_CROSS` — straight vertical and horizontal lines
    /// over whatever is underneath).
    pub fn fill_ellipse_hatched(&mut self, rect: Rectangle, color: Color) {
        sys::canvas_fill_ellipse(self.id, rect, color, true);
    }

    /// Draws a line from `from` to `to` with `width` and `dash`
    /// (walk's `DrawLine` with a geometric pen — e.g. `PenDash`
    /// at width 8 in walk's drawing example).
    pub fn draw_line_styled(
        &mut self,
        from: Point,
        to: Point,
        color: Color,
        width: i32,
        dash: LineDash,
    ) {
        sys::canvas_draw_line_styled(self.id, from, to, color, width, dash);
    }

    /// Draws a polyline through `points` with `width` and `dash`
    /// (walk's `DrawPolyline`). Fewer than two points draws
    /// nothing.
    pub fn draw_polyline(&mut self, points: &[Point], color: Color, width: i32, dash: LineDash) {
        if points.len() < 2 {
            return;
        }
        sys::canvas_draw_polyline(self.id, points, color, width, dash);
    }

    /// Draws `text` inside `rect` with `font` (`None` = the
    /// platform's default font), aligned as `alignment` says,
    /// optionally wrapped at the rect's width — walk's
    /// `Canvas.DrawText(text, font, color, bounds, format)` with
    /// `TextWordbreak` for `word_break` (without it the text is a
    /// single line, as plain [`draw_text`](Self::draw_text)).
    /// Vertical alignment applies only to single-line text, as
    /// `DT_VCENTER` requires `DT_SINGLELINE` on Windows.
    pub fn draw_text_styled(
        &mut self,
        rect: Rectangle,
        text: &str,
        font: Option<&Font>,
        color: Color,
        alignment: Alignment2D,
        word_break: bool,
    ) {
        sys::canvas_draw_text_styled(self.id, rect, text, font, color, alignment, word_break);
    }

    /// Draws `bitmap` unstretched with its top-left at `at` (walk's
    /// `DrawImagePixels` for a bitmap).
    pub fn draw_bitmap(&mut self, bitmap: &Bitmap, at: Point) {
        sys::canvas_draw_bitmap(self.id, bitmap.id, at);
    }

    /// Tiles `bitmap` across `rect` (walk's `BitmapBrush` through
    /// `FillRectangle` — the pattern follows the bitmap's pixels,
    /// transparency included).
    pub fn fill_rect_pattern(&mut self, bitmap: &Bitmap, rect: Rectangle) {
        sys::canvas_fill_rect_pattern(self.id, bitmap.id, rect);
    }
}

/// A font for canvas text, port of walk's `Font`
/// (`NewFont(name, size, style)`): `point_size` in points, as
/// walk's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Font {
    /// The font family name (walk's first argument).
    pub family: String,
    /// The size in points (walk's `pointSize`).
    pub point_size: i32,
    /// walk's `FontBold`.
    pub bold: bool,
    /// walk's `FontItalic`.
    pub italic: bool,
}

impl Font {
    /// A regular (non-bold, non-italic) font, walk's
    /// `NewFont(family, pointSize, 0)`.
    pub fn new(family: impl Into<String>, point_size: i32) -> Font {
        Font {
            family: family.into(),
            point_size,
            bold: false,
            italic: false,
        }
    }

    /// Makes the font bold (walk's `FontBold` style bit).
    pub fn bold(mut self) -> Font {
        self.bold = true;
        self
    }

    /// Makes the font italic (walk's `FontItalic` style bit).
    pub fn italic(mut self) -> Font {
        self.italic = true;
        self
    }
}

/// The dash style of a styled line, part of walk's `Pen`
/// (`PenSolid`/`PenDash`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LineDash {
    /// A continuous line (walk's `PenSolid`).
    #[default]
    Solid,
    /// A dashed line (walk's `PenDash`).
    Dash,
}

/// A canvas drawing into a [`Bitmap`] (walk's
/// `NewCanvasFromImage`): fill it, blit bitmaps into it, or drop
/// it. The lifetime ties the canvas to the bitmap — the backend's
/// drawing context lives exactly as long as the bitmap that owns
/// it (walk enforces this with explicit `Dispose` calls; xui
/// encodes it in the borrow, so safe code cannot draw through a
/// dead context).
///
/// Deref/`DerefMut` to [`Canvas`]: every drawing primitive is
/// available directly.
pub struct BitmapCanvas<'a> {
    canvas: Canvas,
    _bitmap: core::marker::PhantomData<&'a Bitmap>,
}

impl<'a> BitmapCanvas<'a> {
    /// A canvas drawing into `bitmap`.
    pub fn new(bitmap: &'a Bitmap) -> Self {
        Self {
            canvas: Canvas::from_context(sys::canvas_from_bitmap(bitmap.id)),
            _bitmap: core::marker::PhantomData,
        }
    }
}

impl core::ops::Deref for BitmapCanvas<'_> {
    type Target = Canvas;

    fn deref(&self) -> &Canvas {
        &self.canvas
    }
}

impl core::ops::DerefMut for BitmapCanvas<'_> {
    fn deref_mut(&mut self) -> &mut Canvas {
        &mut self.canvas
    }
}
