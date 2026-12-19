//! Background painting for the Windows backend: a solid fill and
//! a two-color gradient actually reach the pixels (walk's
//! `SetBackground` through the paint path).

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Background, Color, GradientComposite, MainWindow, Rectangle, Size96, Widget};

// The capture packs colors as 0x00BBGGRR (COLORREF), as in the
// drawing tests — the assertions unpack them in `rgb`.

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
fn solid_and_gradient_backgrounds_paint() {
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_title("xui gradient test").expect("set_title");
        mw.set_size(Size96::new(320, 240));
        // No layout: the children keep the bounds they are given.
        mw.set_background(Some(Background::Solid(Color::rgb(255, 0, 0))));

        let gc = GradientComposite::new(&mw).expect("GradientComposite::new");
        // Narrow enough that the right edge stays clear of the
        // window's frame (the client area is 304 wide).
        gc.set_bounds(Rectangle::new(10, 10, 280, 80));
        gc.set_color1(Color::rgb(255, 255, 255));
        gc.set_color2(Color::rgb(0, 0, 255));
        // Horizontal: white on the left, blue on the right.

        mw.run().expect("mw.run");
    });

    let window = support::Window::wait_for_title("xui gradient test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let gc_window = window
        .find_child("XUI_Composite_Class")
        .expect("the gradient composite is there");
    let (gx, gy, gw, gh) = stable_bounds(&gc_window);
    let (mx, my, _, _) = window.screen_bounds();


    // The capture can land before the first paint; poll for a
    // frame that satisfies the predicate (a wrong frame never
    // becomes right). Colors are matched with a tolerance:
    // GDI+ renders the raster and PrintWindow reads it back, and
    // that round trip is off by a few points per channel (the
    // drawing test's exact values come from GDI primitives
    // drawn straight onto the DC).
    let rgb = |packed: u32| (packed & 0xFF, (packed >> 8) & 0xFF, (packed >> 16) & 0xFF);
    let expect = |x: i32, y: i32, ok: &dyn Fn(u32, u32, u32) -> bool, what: &str| {
        let mut last = 0;
        for _ in 0..50 {
            last = window.pixel(x, y);
            let (r, g, b) = rgb(last);
            if ok(r, g, b) {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("{what}: got {last:#08x}");
    };

    // The window's own background, below the composite — pixel()
    // takes window-relative coordinates (the drawing tests'
    // pattern): title bar + client offset puts the solid area at
    // rows ~31..232, below the composite's ~41..121.
    expect(
        160,
        200,
        &|r, g, b| r >= 224 && g <= 48 && b <= 48,
        "solid red background",
    );

    // The gradient inside the composite: white at the left edge,
    // blue-dominant at the right edge.
    let at = |x: i32, y: i32| window.pixel(gx - mx + x, gy - my + y);
    expect(
        gx - mx + 2,
        gy - my + gh / 2,
        &|r, g, b| r >= 224 && g >= 224 && b >= 224,
        "gradient left (color1, white)",
    );
    let mut right = 0;
    for _ in 0..50 {
        right = at(gw - 2, gh / 2);
        let (r, g, b) = rgb(right);
        if b >= 224 && r <= 64 && g <= 64 {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let (r, g, b) = rgb(right);
    assert!(b >= 224 && r <= 64 && g <= 64, "gradient right is blue-dominant, got {right:#08x}");
    assert_ne!(
        at(2, gh / 2),
        at(gw - 2, gh / 2),
        "the gradient runs across"
    );

    window.close();
    app.join().expect("app thread");
}
