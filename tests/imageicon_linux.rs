//! Icon test for the GTK backend: icons are portable data —
//! loading and sizing round-trip — and `set_icon` is the
//! documented no-op (GTK4 has no per-window icon from pixels).

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, Icon, MainWindow, Size96};

#[test]
fn icons_are_portable_data() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(300, 150));
        mw.set_layout(BoxLayout::vertical());

        // from_image round-trips the size.
        let icon = Icon::from_image(image::RgbaImage::from_pixel(16, 16, image::Rgba([1, 2, 3, 4])));
        assert_eq!(
            (icon.size().width, icon.size().height),
            (16, 16),
            "icon size"
        );

        // Decoding is the application's job (walk's example
        // image lives in examples/img): the example decodes, xui
        // takes the pixels.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/img/open.png");
        let file_icon = Icon::from_image(image::open(path).expect("decode").to_rgba8());
        assert!(file_icon.size().width > 0, "decoded width");

        // The no-op still accepts the call.
        mw.set_icon(&icon);
        mw.set_icon(&file_icon);

        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });
        mw.run().expect("mw.run");
    });

    app.join().expect("application thread panicked");
}
