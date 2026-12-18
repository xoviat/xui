//! ImageView test for the GTK backend: the portable contracts —
//! loading publishes `image_changed` once, the margin publishes
//! its event, and an unreadable path is an error. Pixel output is
//! the Windows stage limit (the same one the other Linux tests
//! record); the mode-dependent size hints are covered by the
//! widget's unit tests, which run here too.

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, ImageView, ImageViewMode, Label, MainWindow, Size};

#[test]
fn imageview_events_and_getters() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // A small generated image, as in the Windows pixel test.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-test");
    std::fs::create_dir_all(&dir).expect("ui-test dir");
    let path = dir.join("imageview-linux.png");
    let pixels = image::RgbaImage::from_pixel(40, 30, image::Rgba([12, 34, 56, 255]));
    pixels.save(&path).expect("save test image");
    let path = path.to_string_lossy().into_owned();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size::new(240, 200));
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
        assert_eq!(view.image_path(), None, "starts empty");

        // A readable path loads and publishes once.
        view.set_image(&path).expect("set_image");
        assert_eq!(view.image_path().as_deref(), Some(path.as_str()), "path");
        assert_eq!(status.text(), "image", "image_changed event");

        // Re-setting the same path is a no-op (walk compares image
        // identity).
        view.set_image(&path).expect("set_image again");
        assert_eq!(status.text(), "image", "no event for the same path");

        // The margin publishes when it changes, not when it
        // repeats.
        view.set_margin(10);
        assert_eq!(view.margin(), 10, "margin getter");
        assert_eq!(status.text(), "margin", "margin_changed event");
        view.set_margin(10);
        assert_eq!(status.text(), "margin", "unchanged margin must not publish");

        // Clearing publishes through the same event.
        view.clear_image();
        assert_eq!(view.image_path(), None, "cleared");
        assert_eq!(status.text(), "image", "clear publishes image_changed");

        // An unreadable path is an error and changes nothing.
        let err = view.set_image("/nonexistent/no-such-image.png");
        assert!(err.is_err(), "unreachable image must fail");
        assert_eq!(view.image_path(), None, "failed load keeps state");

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
