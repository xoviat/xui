//! An offscreen bitmap a [`Canvas`](crate::Canvas) can draw into,
//! port of walk's `Bitmap`.

use crate::error::{Error, Result};
use crate::geometry::Size;
use crate::sys;

/// An offscreen pixel buffer (walk's `Bitmap`): allocate it with
/// [`new`](Bitmap::new), fill it through
/// [`BitmapCanvas`](crate::BitmapCanvas), then blit it with
/// [`draw_bitmap`](crate::Canvas::draw_bitmap) or use it as a
/// tile pattern with
/// [`fill_rect_pattern`](crate::Canvas::fill_rect_pattern).
///
/// walk disposes bitmaps explicitly; here `Drop` releases the
/// native resources (a [`BitmapCanvas`](crate::BitmapCanvas)
/// drawn from it must be gone first — the borrow enforces it).
pub struct Bitmap {
    pub(crate) id: sys::NativeId,
    size: Size,
}

impl Bitmap {
    /// A blank bitmap of `width`×`height` pixels (walk's
    /// `NewBitmap`).
    pub fn new(width: i32, height: i32) -> Result<Bitmap> {
        if width <= 0 || height <= 0 {
            return Err(Error::Invalid(format!(
                "bitmap size {width}x{height} must be positive"
            )));
        }
        let size = Size::new(width, height);
        let id = sys::bitmap_create(size, None)?;
        Ok(Bitmap { id, size })
    }

    /// A bitmap holding `pixels`. Decoding is the application's
    /// job — load files with the `image` crate (the Rust
    /// equivalent of the Go standard package walk decodes
    /// through) and hand the pixels over (walk's
    /// `NewBitmapFromFile` decodes internally; xui keeps file I/O
    /// out of the library).
    pub fn from_image(pixels: &image::RgbaImage) -> Result<Bitmap> {
        let size = Size::new(pixels.width() as i32, pixels.height() as i32);
        if size.width <= 0 || size.height <= 0 {
            return Err(Error::Invalid(format!(
                "bitmap size {}x{} must be positive",
                size.width, size.height
            )));
        }
        let id = sys::bitmap_create(size, Some(pixels))?;
        Ok(Bitmap { id, size })
    }

    /// The bitmap's size in pixels (walk's `Bitmap.Size`, which
    /// walk reports in 1/96 inch units — xui keeps pixels, as
    /// elsewhere).
    pub fn size(&self) -> Size {
        self.size
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        sys::bitmap_destroy(self.id);
    }
}
