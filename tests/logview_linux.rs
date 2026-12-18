//! TextSender test for the GTK backend: text queued by a
//! background thread is drained by the idle callback on the UI
//! thread — the portable half of walk's LogView design.

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, MainWindow, Size, TextEdit};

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

        // The background thread queues everything before the loop
        // starts; the idle wakeups run when it does.
        let poster = thread::spawn(move || {
            for i in 0..5 {
                sender.send(&format!("posted {i}"));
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
    assert!(text.contains("posted 4"), "posted text never arrived: {text:?}");
    assert!(text.contains("posted 0"), "first line missing: {text:?}");
}
