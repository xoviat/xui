//! Drawing test for the GTK backend: every new primitive runs in
//! the paint callback (a panic would fail the test) and an
//! explicit invalidate repaints — pixel reads are the Windows-only
//! stage limit, as in the other Linux tests.

#![cfg(target_os = "linux")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{
    Alignment2D, Application, Bitmap, Canvas, Color, Container, CustomWidget, Font, LineDash,
    MainWindow, Margins, Point, Rectangle, Size96,
};

#[test]
fn drawing_primitives_paint() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // The same solid green image as the Windows test.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-test");
    std::fs::create_dir_all(&dir).expect("ui-test dir");
    let path = dir.join("drawing-green-linux.png");
    image::RgbaImage::from_pixel(20, 20, image::Rgba([0, 255, 0, 255]))
        .save(&path)
        .expect("save test image");
    let path = path.to_string_lossy().into_owned();

    let app = thread::spawn(move || {
        // Created here (not captured): Rc is single-threaded, and
        // the count travels out as the thread's return value.
        let paints = Rc::new(Cell::new(0u32));
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(400, 450));
        let layout = xui::BoxLayout::vertical();
        layout.set_margins(Margins::new(0, 0, 0, 0));
        mw.set_layout(layout);

        let widget = CustomWidget::new(&mw, {
            let paints = paints.clone();
            let path = path.clone();
            move |canvas: &mut Canvas, bounds: Rectangle| {
                paints.set(paints.get() + 1);
                canvas.fill_rect(bounds, Color::WHITE);
                canvas.fill_ellipse(Rectangle::new(10, 10, 60, 60), Color::RED);
                canvas.fill_ellipse_hatched(
                    Rectangle::new(bounds.width - 70, 10, 60, 60),
                    Color::GREEN,
                );
                canvas.draw_line_styled(
                    Point::new(bounds.x, bounds.y),
                    Point::new(bounds.x + bounds.width, bounds.y + bounds.height),
                    Color::BLUE,
                    8,
                    LineDash::Dash,
                );
                let y = bounds.height - 40;
                canvas.draw_polyline(
                    &[
                        Point::new(bounds.x, y),
                        Point::new(bounds.x + bounds.width, y),
                    ],
                    Color::BLUE,
                    8,
                    LineDash::Solid,
                );
                if let Ok(decoded) = image::open(&path)
                    && let Ok(bitmap) = Bitmap::from_image(&decoded.to_rgba8())
                {
                    canvas.draw_bitmap(&bitmap, Point::new(80, 100));
                    canvas.fill_rect_pattern(&bitmap, Rectangle::new(80, 140, 20, 20));
                }
                let font = Font::new("Arial", 32).bold();
                canvas.draw_text_styled(
                    Rectangle::new(5, bounds.height - 140, 300, 56),
                    "Walk Drawing Example",
                    Some(&font),
                    Color::BLACK,
                    Alignment2D::HNearVNear,
                    true,
                );
                // The default-font word wrap path too.
                canvas.draw_text_styled(
                    Rectangle::new(5, bounds.height - 200, 300, 40),
                    "default font wrapped text over two lines or so",
                    None,
                    Color::BLACK,
                    Alignment2D::HNearVNear,
                    true,
                );
            }
        })
        .expect("CustomWidget::new");
        widget.set_invalidates_on_resize(true);

        // An explicit repaint while the loop runs: the count must
        // grow beyond the initial frame.
        let repainting = widget.clone();
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(200), move || {
            repainting.invalidate();
            gtk4::glib::ControlFlow::Break
        });
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });

        mw.run().expect("mw.run");
        paints.get()
    });

    let painted = app.join().expect("application thread panicked");
    assert!(painted >= 2, "expected the invalidate to repaint: {painted} paints");
}
