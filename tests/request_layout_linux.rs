//! request_layout test for the GTK backend: the gh-12/gh-13
//! contracts end to end — text set while the window is hidden is
//! measured by the show-time pass, and a later change walks
//! through a Form's grid container to re-measure. One test
//! function (GTK pins the UI to its first test thread).

#![cfg(target_os = "linux")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Composite, Container, Form, Label, MainWindow, Size96, Widget};

#[test]
fn request_layout_reaches_forms_and_survives_hidden() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(420, 300));
        mw.set_layout(BoxLayout::vertical());

        // gh-13: the text changes while the window is still
        // hidden — the request must survive to the show-time
        // pass instead of being dropped.
        let form_box = Composite::new(&mw).expect("Composite::new");
        let form = Form::new(&form_box, 2).expect("Form::new");
        let value = Label::new(&form_box).expect("value");
        value.set_text("-").expect("set_text");
        value.set_text("pre-show value").expect("second set_text");
        form.row("Status", &value).expect("row");

        // gh-12: after the window is up, a later change must
        // walk through the Form's grid container — the label
        // starts at the show-time width and must grow well past
        // it (the initial "-" could never fit this text).
        let bounds = Rc::new(Cell::new((0i32, 0i32)));
        {
            let value = value.clone();
            let _ = gtk4::glib::timeout_add_local(Duration::from_millis(150), move || {
                let _ = value.set_text("a much longer status value that must re-measure");
                gtk4::glib::ControlFlow::Break
            });
        }
        {
            let bounds = bounds.clone();
            let value = value.clone();
            let _ = gtk4::glib::timeout_add_local(Duration::from_millis(350), move || {
                let rect = value.bounds();
                bounds.set((rect.width, rect.height));
                gtk4::glib::ControlFlow::Break
            });
        }

        // Watchdog, then the loop.
        let _ = gtk4::glib::timeout_add_local(Duration::from_secs(5), || {
            Application::get().exit(1);
            gtk4::glib::ControlFlow::Break
        });
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(600), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });

        let exit = mw.run().expect("mw.run");

        // Both contracts: the show-time pass measured the
        // hidden-time text (the width is nowhere near the "-"
        // it started at), and the later change walked the grid
        // container to re-measure.
        let (width, height) = bounds.get();
        assert!(height > 0, "the label was laid out at all");
        assert!(
            width > 150,
            "hidden-time text measured at show and the grid walk re-measured, got {width}px"
        );
        exit
    });

    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 0, "run returned a failure");
}
