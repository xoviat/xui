//! End-to-end UI test: runs a small xui application on its own thread
//! with its own message loop, drives it through the test facility
//! (raw window messages), and verifies the results.
//!
//! The whole file is gated to Windows for now; the Linux variant
//! arrives with the GTK backend. `support::UiTestLock` makes a plain
//! `cargo test` safe: UI tests never run concurrently with each
//! other, in this process or another.

#![cfg(target_os = "windows")]

mod support;

use std::path::Path;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{BoxLayout, Container, Label, MainWindow, PushButton, Size};

const TITLE: &str = "xui ui test";

#[test]
fn button_click_updates_label() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // The application runs on its own thread with its own message
    // loop, exactly like a real xui program.
    let app = thread::spawn(|| {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size::new(320, 160));
        mw.set_layout(BoxLayout::vertical());

        let label = Label::new(&mw).expect("Label::new");
        label.set_text("before").expect("label.set_text");

        let button = PushButton::new(&mw).expect("PushButton::new");
        button.set_text("click me").expect("button.set_text");

        let label = label.clone();
        button.on_clicked(move || {
            let _ = label.set_text("after");
        });

        // The title is set last: when the test sees it, the whole
        // widget tree exists.
        mw.set_title(TITLE).expect("set_title");

        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title(TITLE, Duration::from_secs(5));
    // Wait for `run` to show the window: the first layout pass runs
    // then, and the screenshots below should show laid-out content.
    window.wait_visible(Duration::from_secs(5));

    let label = window.wait_for_child("STATIC", Duration::from_secs(5));
    let button = window.wait_for_child("BUTTON", Duration::from_secs(5));
    assert_eq!(label.text(), "before");

    shot("01-before.png");

    // Synchronous: when this returns, the click handler has run on
    // the application thread.
    button.click();
    assert_eq!(label.text(), "after");

    shot("02-after.png");

    // WM_CLOSE ends the message loop; the thread returns the exit
    // code that `run` produced.
    window.close();
    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 0);
}

/// Best-effort screenshot into `target/ui-test/`; a runner without
/// capture support must not fail the test.
fn shot(name: &str) {
    if let Err(e) = support::screenshot(TITLE, &Path::new("target/ui-test").join(name)) {
        eprintln!("screenshot {name} skipped: {e}");
    }
}
