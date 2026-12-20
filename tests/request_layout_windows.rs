//! request_layout test for the Windows backend: the gh-12/gh-13
//! contracts end to end — a text change after the first layout
//! walks through a Form's grid container and re-measures the
//! widget, and text set while the window is hidden is measured
//! by the show-time pass.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{BoxLayout, Composite, Container, Form, Label, MainWindow, PushButton, Size96};

/// The bounds of the control whose text is `text`, polled until
/// they are non-empty.
fn wait_for_text_bounds(
    window: &support::Window,
    text: &str,
    timeout: Duration,
) -> (i32, i32, i32, i32) {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if let Some(child) = window.find_child_with_text("STATIC", text) {
            let bounds = child.screen_bounds();
            if bounds.2 > 0 && bounds.3 > 0 {
                return bounds;
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no bounds for the label with text {text:?}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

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

        // gh-12: a change after the first layout must walk up
        // through the Form's grid container to the form.
        let grow = PushButton::new(&mw).expect("grow");
        grow.set_text("update").expect("set_text");
        {
            let value = value.clone();
            grow.on_clicked(move || {
                let _ = value.set_text("a much longer status value that must re-measure");
            });
        }

        mw.set_title("xui request layout test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui request layout test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));

    // gh-13: the hidden-time text was measured when the window
    // appeared (it is far wider than the initial "-").
    let initial = wait_for_text_bounds(&window, "pre-show value", Duration::from_secs(5));
    assert!(
        initial.2 > 60,
        "the hidden-time request was measured at show, got {}px wide",
        initial.2
    );

    // gh-12: the post-layout change re-measures through the
    // grid-laid container.
    window
        .find_child_with_text("BUTTON", "update")
        .expect("the update button")
        .click();
    let grown = wait_for_text_bounds(
        &window,
        "a much longer status value that must re-measure",
        Duration::from_secs(5),
    );
    assert!(
        grown.2 > initial.2 + 40,
        "the label re-measured through the grid: {}px -> {}px",
        initial.2,
        grown.2
    );

    // WM_CLOSE ends the message loop.
    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
