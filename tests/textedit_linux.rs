//! TextEdit test for the GTK backend: the portable contracts —
//! text changes exactly once, read-only, append, compact height —
//! in-process. The bounds-dependent height-for-width growth is
//! pinned natively by `textedit_windows.rs` (stage limit: no
//! pixel/geometry sampling on GTK here).

#![cfg(target_os = "linux")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, Container, Label, LineEdit, MainWindow, Size96, TextEdit};

#[test]
fn textedit_events_readonly_and_append() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 300));
        mw.set_layout(xui::BoxLayout::vertical());

        let label = Label::new(&mw).expect("Label::new");
        label.set_text("start").expect("label.set_text");

        let edit = TextEdit::new(&mw).expect("TextEdit::new");
        edit.set_text("seed").expect("edit.set_text");
        let changes = Rc::new(Cell::new(0u32));
        edit.on_text_changed({
            let label = label.clone();
            let changes = changes.clone();
            move || {
                changes.set(changes.get() + 1);
                let _ = label.set_text("typed");
            }
        });

        // Programmatic change: exactly one event, through the
        // buffer signal with the suppression window.
        edit.set_text("body").expect("edit.set_text");
        assert_eq!(label.text(), "typed", "text_changed handler missed");
        assert_eq!(changes.get(), 1, "set_text must publish once");

        // Append grows the text and publishes again (the platform
        // may normalize the line break, so compare affixes).
        edit.append_text("more").expect("append_text");
        let appended = edit.text();
        assert!(
            appended.starts_with("body") && appended.ends_with("more"),
            "append_text produced {appended:?}"
        );
        assert_eq!(changes.get(), 2, "append_text must publish once");

        // Read-only round-trips through the view's editable flag.
        edit.set_read_only(true).expect("set_read_only");
        assert!(edit.read_only(), "read_only not applied");
        edit.set_read_only(false).expect("set_read_only");
        assert!(!edit.read_only(), "read_only not cleared");

        // Compact height round-trips (its hfw layout effect is
        // covered by the Windows test).
        assert!(!edit.compact_height(), "compact default");
        edit.set_compact_height(true);
        assert!(edit.compact_height(), "compact_height not applied");
        edit.set_compact_height(false);

        // gh-14: line endings round-trip portably — bare LF in,
        // bare LF out, whatever the control stores internally.
        edit.set_text("a\nb").expect("set_text with bare LF");
        assert_eq!(edit.text(), "a\nb", "set_text must round-trip a bare LF");
        edit.append_text("c").expect("append_text");
        assert_eq!(
            edit.text(),
            "a\nb\nc",
            "append_text must join with the portable newline"
        );

        // The window closes itself shortly after the loop starts,
        // so `run` returns without a step loop.
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });

        // Password mode round-trips through the entry's
        // visibility flag.
        let secret = LineEdit::new(&mw).expect("LineEdit::new");
        secret.set_text("hunter2").expect("secret.set_text");
        assert!(!secret.password(), "a fresh edit is unmasked");
        secret.set_password(true).expect("set_password(true)");
        assert!(secret.password(), "masked after set_password(true)");
        secret.set_password(false).expect("set_password(false)");
        assert!(!secret.password(), "revealed after set_password(false)");

        mw.run().expect("mw.run")
    });

    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 0, "run returned a failure");
}
