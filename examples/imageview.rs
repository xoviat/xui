//! Port of walk's ImageView example: the six image modes side by
//! side, each with a label, over an orange background.
//!
//! Deviations from walk: walk lays the label/view pairs out with
//! `Grid{Columns: 2}`; xui has no grid layout yet, so every pair
//! is a horizontal row in a vertical box (the same column layout
//! walk's grid produces here). The image comes from
//! `examples/img/open.png` — walk's `../img` root, the Tango icons
//! (public domain, see `examples/img/README`).

use xui::{
    BoxLayout, Color, Composite, Container, ImageView, ImageViewMode, Label, MainWindow, Size96,
};

/// walk: `walk.Resources.SetRootDirPath("../img")` + `Image:
/// "open.png"`; xui takes the path directly.
const OPEN_PNG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/img/open.png");

fn main() -> xui::Result<()> {
    let modes = [
        (ImageViewMode::Ideal, "ImageViewModeIdeal"),
        (ImageViewMode::Corner, "ImageViewModeCorner"),
        (ImageViewMode::Center, "ImageViewModeCenter"),
        (ImageViewMode::Shrink, "ImageViewModeShrink"),
        (ImageViewMode::Zoom, "ImageViewModeZoom"),
        (ImageViewMode::Stretch, "ImageViewModeStretch"),
    ];

    let mw = MainWindow::new()?;
    mw.set_title("Walk ImageView Example")?;
    mw.set_size(Size96::new(400, 600));
    mw.set_layout(BoxLayout::vertical());

    for (mode, name) in modes {
        let row = Composite::new(&mw)?;
        row.set_layout(BoxLayout::horizontal());

        let label = Label::new(&row)?;
        label.set_text(name)?;

        let view = ImageView::new(&row)?;
        view.set_background(Some(Color::rgb(255, 191, 0)));
        // The application decodes; xui takes the pixels.
        view.set_image(image::open(OPEN_PNG)?.to_rgba8());
        view.set_margin(10);
        view.set_mode(mode);
    }

    mw.run()?;
    Ok(())
}
