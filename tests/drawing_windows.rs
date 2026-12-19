//! Drawing test for the Windows backend: every new primitive read
//! back from the widget's pixels — the solid ellipse, a polyline
//! band, a blitted bitmap, a pattern fill, and font text (the
//! hatched ellipse and the dashed line run without pixel
//! expectations: gaps make exact positions unreliable).

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{
    Alignment2D, Bitmap, Canvas, Color, Container, CustomWidget, Font, LineDash, MainWindow,
    Margins, Point, Rectangle, Size96,
};

/// COLORREF order.
const WHITE_REF: u32 = 0x00FF_FFFF;
const RED_REF: u32 = 0x0000_00FF;
const BLUE_REF: u32 = 0x00FF_0000;
const GREEN_REF: u32 = 0x0000_FF00;

/// The view's bounds, read until two consecutive reads agree and
/// are non-empty (the first frames can still be laying out).
fn stable_bounds(window: &support::Window) -> (i32, i32, i32, i32) {
    let mut previous = window.screen_bounds();
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(10));
        let current = window.screen_bounds();
        if current == previous && current.2 > 0 && current.3 > 0 {
            return current;
        }
        previous = current;
    }
    previous
}

#[test]
fn drawing_primitives_render() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // A solid green image for the bitmap and pattern assertions.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-test");
    std::fs::create_dir_all(&dir).expect("ui-test dir");
    let path = dir.join("drawing-green.png");
    image::RgbaImage::from_pixel(20, 20, image::Rgba([0, 255, 0, 255]))
        .save(&path)
        .expect("save test image");
    let path = path.to_string_lossy().into_owned();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(400, 450));
        let layout = xui::BoxLayout::vertical();
        layout.set_margins(Margins::new(0, 0, 0, 0));
        mw.set_layout(layout);

        let widget = CustomWidget::new(&mw, {
            let path = path.clone();
            move |canvas: &mut Canvas, bounds: Rectangle| {
                canvas.fill_rect(bounds, Color::WHITE);
                // Solid ellipse: predictable center.
                canvas.fill_ellipse(Rectangle::new(10, 10, 60, 60), Color::RED);
                // walk's hatched ellipse and dashed diagonal run
                // without pixel expectations (see module docs).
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
                // A solid polyline band: predictable row.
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
                // A blitted bitmap and a pattern of the same one.
                if let Ok(decoded) = image::open(&path)
                    && let Ok(bitmap) = Bitmap::from_image(&decoded.to_rgba8())
                {
                    canvas.draw_bitmap(&bitmap, Point::new(80, 100));
                    canvas.fill_rect_pattern(&bitmap, Rectangle::new(80, 140, 20, 20));
                }
                // Styled font text: some ink must appear.
                let font = Font::new("Arial", 32).bold();
                canvas.draw_text_styled(
                    Rectangle::new(5, bounds.height - 140, 260, 56),
                    "Walk Drawing Example",
                    Some(&font),
                    Color::BLACK,
                    Alignment2D::HNearVNear,
                    true,
                );
            }
        })
        .expect("CustomWidget::new");
        widget.set_invalidates_on_resize(true);

        mw.set_title("xui drawing test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui drawing test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let view = window.wait_for_child("XUI_CustomWidget_Class", Duration::from_secs(5));
    let (vx, vy, vw, vh) = stable_bounds(&view);
    let (mx, my, _, _) = window.screen_bounds();
    let at = |x: i32, y: i32| window.pixel(vx - mx + x, vy - my + y);

    // The capture can land before the first paint; the correct
    // frame arrives with it, so expectations are polled (a wrong
    // frame never becomes right).
    let expect_color = |x: i32, y: i32, expected: u32, what: &str| {
        let mut last = 0;
        for _ in 0..50 {
            last = at(x, y);
            if last == expected {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("{what}: got {last:#x}, expected {expected:#x}");
    };

    // Positions chosen clear of the dashed diagonal, which runs
    // corner to corner.
    expect_color(vw / 2, 8, WHITE_REF, "background fill");
    expect_color(40, 20, RED_REF, "solid ellipse interior");
    expect_color(vw / 2, vh - 40, BLUE_REF, "solid polyline band row");
    expect_color(85, 105, GREEN_REF, "blitted bitmap");
    expect_color(85, 145, GREEN_REF, "pattern fill");

    // Styled text: any non-white pixel inside its (diagonal-free)
    // rect. The color polls above prove the paint ran, so the ink
    // is there — one coarse scan, retried once for safety.
    let mut ink = false;
    for _ in 0..2 {
        for x in (5..265).step_by(4) {
            for y in (vh - 140..vh - 84).step_by(4) {
                if at(x, y) != WHITE_REF {
                    ink = true;
                    break;
                }
            }
            if ink {
                break;
            }
        }
        if ink {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(ink, "styled text drew no ink in its rect");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
