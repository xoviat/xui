//! An image display control, port of walk's `ImageView`.
//!
//! walk implements `ImageView` as a `CustomWidget` subclass whose
//! paint callback draws the image according to a mode; xui does the
//! same — the paint closure lives on the shared core (as walk's
//! closure captures the view), and the size hints follow walk's
//! `CreateLayoutItem`: in `Ideal` mode the view takes the image's
//! size plus its margin; every other mode is greedy like walk's
//! `GreedyLayoutItem`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::canvas::Canvas;
use crate::core::{Container, Core, Kind, Widget};
use crate::error::{Error, Result};
use crate::event::Event;
use crate::geometry::Size;
use crate::layout::Orientation;
use crate::sys::{self, Measure};
use crate::Color;
use crate::widgets::create_child;

/// How the image is placed in the view, port of walk's
/// `ImageViewMode`.
///
/// The values matter only by name (walk registers no `Mode`
/// property event); the default is `Ideal`, walk's zero value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ImageViewMode {
    /// The view sizes itself to the image plus its margin, and the
    /// image sits in the top-left corner.
    #[default]
    Ideal,
    /// The image sits at its natural size in the top-left corner;
    /// the view is greedy.
    Corner,
    /// The image sits at its natural size in the center; the view
    /// is greedy.
    Center,
    /// The image is scaled down (never up) to fit, centered.
    Shrink,
    /// The image is scaled to fit, up or down, centered.
    Zoom,
    /// The image fills the view exactly, ignoring the aspect ratio.
    Stretch,
}

/// One decoded image: the RGBA pixels, its size in 1/96 inch units
/// (a PNG's pixel size at 96 dpi), and the path it came from.
pub(crate) struct LoadedImage {
    pub(crate) pixels: image::RgbaImage,
    pub(crate) size96: Size,
    pub(crate) path: String,
}

/// The state an ImageView carries on its core, behind its
/// `Image`/`Margin`/`Mode` (and background) API.
#[derive(Default)]
pub(crate) struct ImageViewState {
    pub(crate) mode: ImageViewMode,
    pub(crate) margin96: i32,
    pub(crate) image: Option<LoadedImage>,
    pub(crate) background: Option<Color>,
}

/// A view that displays an image, port of walk's `ImageView`.
///
/// The image comes from a file path (walk's `ImageFrom` accepts a
/// path too); it is decoded with the `image` crate, the Rust
/// equivalent of the Go standard package walk decodes through.
#[derive(Clone)]
pub struct ImageView(pub(crate) Rc<Core>);

impl ImageView {
    /// Creates an image view as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<ImageView> {
        let core = create_child(Kind::ImageView, parent.core(), Orientation::Horizontal)?;
        // The paint closure reads the core through a slot set after
        // construction (walk's closure captures the view itself);
        // a weak slot keeps the core from owning itself.
        let slot: Rc<RefCell<Option<Weak<Core>>>> = Rc::new(RefCell::new(None));
        let painter = slot.clone();
        *core.paint.borrow_mut() = Some(Box::new(move |canvas, _bounds| {
            let Some(core) = painter.borrow().as_ref().and_then(Weak::upgrade) else {
                return;
            };
            draw(canvas, &core);
        }));
        parent.add_child(&core)?;
        *slot.borrow_mut() = Some(Rc::downgrade(&core));
        core.invalidates_on_resize.set(true);
        Ok(ImageView(core))
    }

    /// Returns how the image is placed in the view.
    pub fn mode(&self) -> ImageViewMode {
        self.0.imageview.borrow().mode
    }

    /// Sets how the image is placed, invalidating the view and
    /// relayouting, as walk's `SetMode` does.
    pub fn set_mode(&self, mode: ImageViewMode) {
        if self.0.imageview.borrow().mode == mode {
            return;
        }
        self.0.imageview.borrow_mut().mode = mode;
        self.invalidate();
        self.request_layout();
    }

    /// Returns the margin around the image, in 1/96 inch units.
    pub fn margin(&self) -> i32 {
        self.0.imageview.borrow().margin96
    }

    /// Sets the margin around the image, in 1/96 inch units,
    /// invalidating and — in `Ideal` mode — relayouting, as walk's
    /// `SetMargin` does. Publishes [`margin_changed`].
    ///
    /// [`margin_changed`]: ImageView::margin_changed
    pub fn set_margin(&self, margin: i32) {
        if self.0.imageview.borrow().margin96 == margin {
            return;
        }
        {
            let mut state = self.0.imageview.borrow_mut();
            state.margin96 = margin;
        }
        self.invalidate();
        if self.mode() == ImageViewMode::Ideal {
            self.request_layout();
        }
        self.0.raise_margin_changed();
    }

    /// Returns the path the displayed image was loaded from, if any
    /// (walk's `Image` property holds the image itself; xui keeps
    /// the path).
    pub fn image_path(&self) -> Option<String> {
        self.0.imageview.borrow().image.as_ref().map(|img| img.path.clone())
    }

    /// Loads and displays the image at `path`, publishing
    /// [`image_changed`] and relayouting when the size changed in
    /// `Ideal` mode, as walk's `SetImage` does. Re-setting the same
    /// path is a no-op (walk compares image identity).
    ///
    /// [`image_changed`]: ImageView::image_changed
    pub fn set_image(&self, path: &str) -> Result<()> {
        if self.image_path().as_deref() == Some(path) {
            return Ok(());
        }
        let decoded = image::open(path)
            .map_err(|err| Error::Invalid(format!("cannot load image '{path}': {err}")))?;
        let pixels = decoded.to_rgba8();
        let size96 = Size::new(pixels.width() as i32, pixels.height() as i32);
        let old_size = self.0.imageview.borrow().image.as_ref().map(|img| img.size96);
        self.0.imageview.borrow_mut().image = Some(LoadedImage {
            pixels,
            size96,
            path: path.to_string(),
        });
        self.invalidate();
        if self.mode() == ImageViewMode::Ideal && old_size != Some(size96) {
            self.request_layout();
        }
        self.0.raise_image_changed();
        Ok(())
    }

    /// Removes the displayed image, with the same effects as
    /// [`set_image`] (walk's `SetImage(nil)`).
    ///
    /// [`set_image`]: ImageView::set_image
    pub fn clear_image(&self) {
        if self.0.imageview.borrow().image.is_none() {
            return;
        }
        let old_size = self.0.imageview.borrow().image.as_ref().map(|img| img.size96);
        self.0.imageview.borrow_mut().image = None;
        self.invalidate();
        if self.mode() == ImageViewMode::Ideal && old_size.is_some() {
            self.request_layout();
        }
        self.0.raise_image_changed();
    }

    /// Returns the background color painted behind the image, if
    /// any (the example of walk's ImageView sets an orange one).
    pub fn background(&self) -> Option<Color> {
        self.0.imageview.borrow().background
    }

    /// Sets the background color painted behind the image; `None`
    /// keeps the platform default, as walk's `Background` brush
    /// does around the paint callback.
    pub fn set_background(&self, color: Option<Color>) {
        if self.0.imageview.borrow().background == color {
            return;
        }
        self.0.imageview.borrow_mut().background = color;
        self.invalidate();
    }

    /// Published when the image changes (walk's `ImageChanged`).
    pub fn image_changed(&self) -> Event {
        self.0.image_changed.clone()
    }

    /// Convenience for [`ImageView::image_changed`].
    pub fn on_image_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.image_changed.attach(handler);
    }

    /// Published when the margin changes (walk's `MarginChanged`).
    pub fn margin_changed(&self) -> Event {
        self.0.margin_changed.clone()
    }

    /// Convenience for [`ImageView::margin_changed`].
    pub fn on_margin_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.margin_changed.attach(handler);
    }

    /// Requests a repaint of the whole view (walk's `Invalidate`).
    pub fn invalidate(&self) {
        sys::invalidate(self.0.id);
    }
}

impl Widget for ImageView {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

/// Scales a 1/96 inch value to `dpi` pixels, rounding like walk's
/// `IntFrom96DPI` (MulDiv).
fn scale96(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

/// The paint of an image view: background first, then the image
/// per the mode — walk's `ImageView.drawImage`.
///
/// walk clips `Corner`/`Center` to the margin rect; the native
/// paint already clips to the widget bounds here, so only overflow
/// into the margin (never outside the widget) can differ.
fn draw(canvas: &mut Canvas, core: &Rc<Core>) {
    let state = core.imageview.borrow();
    let dpi = sys::dpi(core.id);
    let client = sys::client_size(core.id);
    let rect = crate::geometry::Rectangle::new(0, 0, client.width, client.height);
    if let Some(color) = state.background {
        canvas.fill_rect(rect, color);
    }
    let Some(image) = state.image.as_ref() else {
        return;
    };

    let margin = scale96(state.margin96, dpi);
    let cb = crate::geometry::Rectangle::new(
        margin,
        margin,
        (client.width - 2 * margin).max(0),
        (client.height - 2 * margin).max(0),
    );
    let s = Size::new(scale96(image.size96.width, dpi), scale96(image.size96.height, dpi));

    let bounds = match state.mode {
        ImageViewMode::Stretch => {
            crate::geometry::Rectangle::new(margin, margin, cb.width, cb.height)
        }
        ImageViewMode::Shrink | ImageViewMode::Zoom => {
            let fits = s.width <= cb.width && s.height <= cb.height;
            let scale = if state.mode == ImageViewMode::Zoom || !fits {
                let sx = f64::from(cb.width) / f64::from(s.width.max(1));
                let sy = f64::from(cb.height) / f64::from(s.height.max(1));
                sx.min(sy)
            } else {
                1.0
            };
            let width = (f64::from(s.width) * scale) as i32;
            let height = (f64::from(s.height) * scale) as i32;
            crate::geometry::Rectangle::new(
                margin + (cb.width - width) / 2,
                margin + (cb.height - height) / 2,
                width,
                height,
            )
        }
        ImageViewMode::Center => crate::geometry::Rectangle::new(
            margin + (cb.width - s.width) / 2,
            margin + (cb.height - s.height) / 2,
            s.width,
            s.height,
        ),
        ImageViewMode::Ideal | ImageViewMode::Corner => {
            crate::geometry::Rectangle::new(margin, margin, s.width, s.height)
        }
    };
    canvas.draw_image(&image.pixels, bounds);
}

/// The size hints of an image view — walk's
/// `ImageView.CreateLayoutItem`: in `Ideal` mode the view is sized
/// to the image plus its margins (flags are zero); every other
/// mode is greedy with a minimal box of the margins plus one pixel.
pub(crate) fn imageview_measure(core: &Core, dpi: u32) -> Measure {
    let state = core.imageview.borrow();
    let ideal_default = Size::new(scale96(100, dpi), scale96(100, dpi));
    if state.mode == ImageViewMode::Ideal {
        let ideal = match state.image.as_ref() {
            Some(image) => {
                let margin2 = scale96(state.margin96, dpi) * 2;
                Size::new(
                    scale96(image.size96.width, dpi) + margin2,
                    scale96(image.size96.height, dpi) + margin2,
                )
            }
            None => ideal_default,
        };
        Measure { min: ideal, ideal }
    } else {
        let s = scale96(state.margin96, dpi) * 2 + 1;
        Measure {
            min: Size::new(s, s),
            ideal: ideal_default,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Core;

    /// A detached core carrying the given image view state.
    fn fake(mode: ImageViewMode, margin96: i32, image: Option<(i32, i32)>) -> Core {
        let core = Core::fake();
        {
            let mut state = core.imageview.borrow_mut();
            state.mode = mode;
            state.margin96 = margin96;
            state.image = image.map(|(width, height)| LoadedImage {
                pixels: image::RgbaImage::new(width as u32, height as u32),
                size96: Size::new(width, height),
                path: String::new(),
            });
        }
        core
    }

    #[test]
    fn ideal_sizes_to_the_image_plus_margin() {
        let core = fake(ImageViewMode::Ideal, 10, Some((40, 30)));
        let measure = imageview_measure(&core, 96);
        // 40x30 image + margin 10 on every side.
        assert_eq!(measure.ideal, Size::new(60, 50));
        assert_eq!(measure.min, measure.ideal, "Ideal's minimum is its ideal size");
    }

    #[test]
    fn ideal_without_image_falls_back_to_the_default_box() {
        let core = fake(ImageViewMode::Ideal, 10, None);
        let measure = imageview_measure(&core, 96);
        assert_eq!(measure.ideal, Size::new(100, 100));
        assert_eq!(measure.min, measure.ideal);
    }

    #[test]
    fn other_modes_are_greedy_with_a_margin_box() {
        for mode in [
            ImageViewMode::Corner,
            ImageViewMode::Center,
            ImageViewMode::Shrink,
            ImageViewMode::Zoom,
            ImageViewMode::Stretch,
        ] {
            let core = fake(mode, 10, Some((40, 30)));
            let measure = imageview_measure(&core, 96);
            // walk: minimum is the margins plus one pixel, ideal is
            // the default 100x100 box.
            assert_eq!(measure.min, Size::new(21, 21), "mode {mode:?}");
            assert_eq!(measure.ideal, Size::new(100, 100), "mode {mode:?}");
        }
    }

    #[test]
    fn size_hints_scale_with_dpi() {
        let core = fake(ImageViewMode::Ideal, 10, Some((40, 30)));
        let measure = imageview_measure(&core, 192);
        // Everything doubled: image 80x60 plus margin 20 per side.
        assert_eq!(measure.ideal, Size::new(120, 100));
    }
}
