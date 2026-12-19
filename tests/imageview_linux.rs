//! ImageView test for the GTK backend: the portable contracts —
//! setting pixels publishes `image_changed` once, the margin
//! publishes its event, and clearing resets the view. Pixel
//! output is the Windows stage limit (the same one the other
//! Linux tests record); the mode-dependent size hints are covered
//! by the widget's unit tests, which run here too.

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, ImageView, ImageViewMode, Label, MainWindow, Size, Size96};

#[test]
fn imageview_events_and_getters() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // A small generated image, as in the Windows pixel test —
    // handed to the view directly (no file round trip: decoding
    // and file I/O live in the application).
    let pixels = image::RgbaImage::from_pixel(40, 30, image::Rgba([12, 34, 56, 255]));

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(240, 200));
        mw.set_layout(BoxLayout::vertical());

        let status = Label::new(&mw).expect("Label::new");
        status.set_text("idle").expect("status.set_text");

        let view = ImageView::new(&mw).expect("ImageView::new");
        {
            let status = status.clone();
            view.on_image_changed(move || {
                let _ = status.set_text("image");
            });
        }
        {
            let status = status.clone();
            view.on_margin_changed(move || {
                let _ = status.set_text("margin");
            });
        }

        // The default is walk's zero value: Ideal mode, no margin,
        // no image.
        assert_eq!(view.mode(), ImageViewMode::Ideal, "default mode");
        assert_eq!(view.margin(), 0, "default margin");
        assert_eq!(view.image_size(), None, "starts empty");

        // Setting pixels displays them and publishes once.
        view.set_image(pixels);
        assert_eq!(view.image_size(), Some(Size::new(40, 30)), "image size");
        assert_eq!(status.text(), "image", "image_changed event");

        // The margin publishes when it changes, not when it
        // repeats.
        view.set_margin(10);
        assert_eq!(view.margin(), 10, "margin getter");
        assert_eq!(status.text(), "margin", "margin_changed event");
        view.set_margin(10);
        assert_eq!(status.text(), "margin", "unchanged margin must not publish");

        // Clearing publishes through the same event.
        view.clear_image();
        assert_eq!(view.image_size(), None, "cleared");
        assert_eq!(status.text(), "image", "clear publishes image_changed");

        // The window closes itself shortly after the loop starts,
        // so `run` returns without a step loop.
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });

        mw.run().expect("mw.run")
    });

    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 0, "run returned a failure");
}
