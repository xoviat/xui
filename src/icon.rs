//! An icon for windows, port of walk's `Icon`.
//!
//! walk's icons are native `HICON`s with explicit `Dispose`
//! calls; xui's `Icon` carries the pixels (the `image` crate plays
//! the role of Go's builtin `image` package, as elsewhere) and the
//! backend builds whatever it needs per set — so icons are plain
//! `Clone` data with no lifecycle to manage.

use crate::error::{Error, Result};
use crate::geometry::Size;

/// A window icon (walk's `Icon`): created from an image or a
/// file, applied with
/// [`MainWindow::set_icon`](crate::MainWindow::set_icon).
#[derive(Clone, Debug)]
pub struct Icon {
    pub(crate) pixels: image::RgbaImage,
}

impl Icon {
    /// An icon from raw RGBA pixels (walk's `NewIconFromImage`,
    /// which walks builds from a decoded image too).
    pub fn from_image(pixels: image::RgbaImage) -> Icon {
        Icon { pixels }
    }

    /// An icon decoded from the image file at `path` (walk's
    /// `NewIconFromFile`; PNG and ICO both decode through the
    /// `image` crate).
    pub fn from_file(path: &str) -> Result<Icon> {
        let decoded = image::open(path)
            .map_err(|error| Error::Invalid(format!("cannot load icon '{path}': {error}")))?;
        Ok(Icon {
            pixels: decoded.to_rgba8(),
        })
    }

    /// The icon's size in pixels.
    pub fn size(&self) -> Size {
        Size::new(
            self.pixels.width() as i32,
            self.pixels.height() as i32,
        )
    }
}
