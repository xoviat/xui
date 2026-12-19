//! LogView output test for the GTK backend: writes from a
//! background thread are drained by the idle callback on the UI
//! thread — the portable half of walk's LogView design.

#![cfg(target_os = "linux")]

mod support;

use std::io::Write;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, LogView, MainWindow, Size96};

#[test]
fn written_output_appends_from_another_thread() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(300, 200));
        mw.set_layout(BoxLayout::vertical());

        // walk: NewLogView(mw) — read-only (user edits must not
        // disturb the log).
        let view = LogView::new(&mw).expect("LogView::new");
        assert!(view.text().is_empty(), "starts empty");

        // The background thread writes everything before the loop
        // starts; the idle wakeups run when it does.
        let output = view.output();
        let poster = thread::spawn(move || {
            let mut output = output;
            for i in 0..5 {
                let _ = write!(output, "posted {i}");
            }
        });
        poster.join().expect("poster thread panicked");

        // The window closes itself shortly after the loop starts,
        // giving the idle callbacks time to drain first.
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });

        mw.run().expect("mw.run");

        // The drained text is still readable after the loop: the
        // widget handle owns the buffer.
        view.text()
    });

    let text = app.join().expect("application thread panicked");
    assert!(text.contains("posted 4"), "written output never arrived: {text:?}");
    assert!(text.contains("posted 0"), "first write missing: {text:?}");
}
