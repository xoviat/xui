//! LogView output test for the Windows backend: writes from a
//! background thread — the `io::Write` half walk gives
//! `log.SetOutput` — queue through the wakeup and land in the
//! pane.

#![cfg(target_os = "windows")]

mod support;

use std::io::Write;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{BoxLayout, Container, LogView, MainWindow, Size96};

/// Retries `condition` for a few seconds — the wake messages are
/// processed as the loop runs.
fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    for _ in 0..50 {
        if condition() {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn written_output_appends_from_another_thread() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(300, 200));
        mw.set_layout(BoxLayout::vertical());

        // walk: NewLogView(mw) — a read-only pane.
        let view = LogView::new(&mw).expect("LogView::new");

        // The output handle is what crosses threads (walk's
        // LogView value, usable from any goroutine); the widget
        // handle stays on the UI thread.
        let output = view.output();
        let poster = thread::spawn(move || {
            let mut output = output;
            for i in 0..5 {
                let _ = write!(output, "posted {i}");
            }
        });
        poster.join().expect("poster thread panicked");

        mw.set_title("xui logview test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui logview test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let edit = window.wait_for_child("EDIT", Duration::from_secs(5));

    // Cross-thread WM_GETTEXT reads what the UI thread appended.
    assert!(
        wait_until(|| edit.text().contains("posted 4")),
        "written output never arrived: {:?}",
        edit.text()
    );
    // Each write appended through the normal path, so the earlier
    // lines are there too, separated like append_text does.
    let text = edit.text();
    assert!(text.contains("posted 0"), "first write missing: {text:?}");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
