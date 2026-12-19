//! Port of walk's drawing example: everything walk draws with its
//! Canvas — a rectangle, a cross-hatched ellipse, dashed diagonals
//! and a parabola polyline, plus an offscreen bitmap combining a
//! pattern fill with Times text.
//!
//! Deviations: none in the drawing itself — the hatch, the dashed
//! geometric pen, the bitmap brush and the font all have xui
//! equivalents (walk's `ClearsBackground` maps to keeping the
//! system erase, which walk's paint mode does too; the callback
//! now always receives the full client area, as walk's paint reads
//! `ClientBounds`).

use xui::{
    Alignment2D, Bitmap, BitmapCanvas, Canvas, Color, Container, CustomWidget, Font, LineDash,
    MainWindow, Margins, Point, Rectangle, Size, Size96, Widget,
};

/// walk: `../img/plus.png` from the example's directory.
const PLUS_PNG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/img/plus.png");

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk Drawing Example")?;
    mw.set_min_max_size(Size::new(320, 240), Size::default());
    mw.set_size(Size96::new(800, 600));
    let layout = xui::BoxLayout::vertical();
    layout.set_margins(Margins::new(0, 0, 0, 0));
    mw.set_layout(layout);

    // walk: CustomWidget with Paint: mw.drawStuff,
    // InvalidatesOnResize: true.
    let paint_widget = CustomWidget::new(&mw, |canvas, bounds| {
        draw_stuff(canvas, bounds);
    })?;
    paint_widget.set_invalidates_on_resize(true);

    mw.run()?;
    Ok(())
}

/// walk's `MyMainWindow.drawStuff`.
fn draw_stuff(canvas: &mut Canvas, bounds: Rectangle) {
    // walk: rectPen, red, DrawRectangle over ClientBounds.
    canvas.stroke_rect(bounds, Color::RED);

    // walk: ellipseBrush, green HatchCross, FillEllipse over the
    // same bounds.
    canvas.fill_ellipse_hatched(bounds, Color::GREEN);

    // walk: linesPen, blue, PenDash, width 8 — the two diagonals.
    let top_right = Point::new(bounds.x + bounds.width, bounds.y);
    let bottom_right = Point::new(bounds.x + bounds.width, bounds.y + bounds.height);
    canvas.draw_line_styled(Point::new(bounds.x, bounds.y), bottom_right, Color::BLUE, 8, LineDash::Dash);
    canvas.draw_line_styled(Point::new(bounds.x, bounds.y + bounds.height), top_right, Color::BLUE, 8, LineDash::Dash);

    // walk: the ten-point parabola polyline, same pen.
    let points: Vec<Point> = (0..10)
        .map(|index| {
            let dx = bounds.width / 9;
            let x = index * dx;
            let half = f64::from(bounds.width / 2);
            let y = (f64::from(bounds.height) / half.powi(2) * (f64::from(x) - half).powi(2))
                as i32;
            Point::new(x, y)
        })
        .collect();
    canvas.draw_polyline(&points, Color::BLUE, 8, LineDash::Dash);

    // walk: createBitmap() per paint, DrawImage centered.
    if let Ok(bitmap) = create_bitmap() {
        canvas.draw_bitmap(
            &bitmap,
            Point::new(
                (bounds.width - bitmap.size().width) / 2,
                (bounds.height - bitmap.size().height) / 2,
            ),
        );
    }
}

/// walk's `createBitmap`: a 200x200 bitmap filled with the
/// `plus.png` pattern and the title in Times 40 bold italic.
fn create_bitmap() -> xui::Result<Bitmap> {
    let bitmap = Bitmap::new(200, 200)?;
    let mut canvas = BitmapCanvas::new(&bitmap);

    // walk: brushBmp = plus.png, NewBitmapBrush, FillRectangle.
    // The application decodes (walk's example loads the file);
    // xui takes the pixels.
    let brush = Bitmap::from_image(&image::open(PLUS_PNG)?.to_rgba8())?;
    canvas.fill_rect_pattern(&brush, Rectangle::new(0, 0, 200, 200));

    // walk: NewFont("Times New Roman", 40, FontBold|FontItalic),
    // DrawText with TextWordbreak.
    let font = Font::new("Times New Roman", 40).bold().italic();
    canvas.draw_text_styled(
        Rectangle::new(0, 0, 200, 200),
        "Walk Drawing Example",
        Some(&font),
        Color::BLACK,
        Alignment2D::HNearVNear,
        true,
    );
    Ok(bitmap)
}
