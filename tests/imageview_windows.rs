//! ImageView pixel test for the Windows backend: the generated
//! test image must appear per the mode, over the background —
//! read back from the window with PrintWindow (the CustomWidget
//! WM_PRINTCLIENT path).

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{BoxLayout, Color, Container, ImageView, ImageViewMode, MainWindow, Size};

/// walk's example background: `RGB(255, 191, 0)` → COLORREF
/// `0x0000BFFF`.
const ORANGE: Color = Color::rgb(255, 191, 0);
const ORANGE_REF: u32 = 0x0000_BFFF;
/// The test image's halves in COLORREF order.
const BLUE_REF: u32 = 0x00FF_0000;
const RED_REF: u32 = 0x0000_00FF;

/// The view's bounds, read until two consecutive reads agree and
/// are non-empty (up to two seconds): the first frames can still
/// be laying out while the test thread reads.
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
fn imageview_draws_background_and_stretched_image() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // A generated image: top half blue, bottom half red. The solid
    // halves catch a misdrawn image, the split catches a flipped
    // one (GDI+/cairo disagree about row order without it).
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-test");
    std::fs::create_dir_all(&dir).expect("ui-test dir");
    let path = dir.join("imageview-split.png");
    let mut pixels = image::RgbaImage::new(100, 100);
    for (_, y, pixel) in pixels.enumerate_pixels_mut() {
        *pixel = if y < 50 {
            image::Rgba([0, 0, 255, 255])
        } else {
            image::Rgba([255, 0, 0, 255])
        };
    }
    pixels.save(&path).expect("save test image");
    let path = path.to_string_lossy().into_owned();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size::new(300, 300));
        mw.set_layout(BoxLayout::vertical());

        let view = ImageView::new(&mw).expect("ImageView::new");
        view.set_background(Some(ORANGE));
        view.set_image(&path).expect("set_image");
        view.set_margin(10);
        view.set_mode(ImageViewMode::Stretch);

        mw.set_title("xui imageview test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui imageview test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let view = window.wait_for_child("XUI_CustomWidget_Class", Duration::from_secs(5));

    // The margin area shows the background; the image fills the
    // rest. Coordinates: view-relative, read through the window
    // (the stage-8 pattern), once the layout has settled.
    let (vx, vy, vw, vh) = stable_bounds(&view);
    let (mx, my, _, _) = window.screen_bounds();
    let at = |x: i32, y: i32| window.pixel(vx - mx + x, vy - my + y);

    // The capture can land before the view's first paint; the
    // correct frame arrives with it, so each expectation is polled
    // for up to a second (a wrong frame never becomes right, so a
    // real drawing bug still fails).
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

    expect_color(2, 2, ORANGE_REF, "top-left margin shows the background");
    expect_color(vw - 3, vh - 3, ORANGE_REF, "bottom-right margin shows the background");

    let inner_height = vh - 20;
    let quarter = (inner_height / 4).max(1);
    expect_color(vw / 2, 10 + quarter, BLUE_REF, "the image's top half is blue (not flipped)");
    expect_color(vw / 2, vh - 10 - quarter, RED_REF, "the image's bottom half is red (not flipped)");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
