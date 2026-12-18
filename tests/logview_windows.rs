//! TextSender test for the Windows backend: text queued by a
//! background thread reaches the UI thread through the wake
//! message and lands in the edit.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{BoxLayout, Container, MainWindow, Size, TextEdit};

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
fn posted_text_appends_from_another_thread() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size::new(300, 200));
        mw.set_layout(BoxLayout::vertical());

        let view = TextEdit::new(&mw).expect("TextEdit::new");
        let sender = view.text_sender();

        // A background thread queues every line before the loop
        // starts; the wake messages drain as soon as it runs. The
        // sender is what crosses threads — the widget handle stays
        // on the UI thread.
        let poster = thread::spawn(move || {
            for i in 0..5 {
                sender.send(&format!("posted {i}"));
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
        "posted text never arrived: {:?}",
        edit.text()
    );
    // Each line appended through the normal path, so the earlier
    // lines are there too, separated like append_text does.
    let text = edit.text();
    assert!(text.contains("posted 0"), "first line missing: {text:?}");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
