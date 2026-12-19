//! DropFiles test for the GTK backend: the portable half — the
//! handler attaches and the payload accessor starts empty.
//! Delivering an actual drop is the Windows-only stage limit (the
//! same one the other Linux tests record; the backend's DropTarget
//! conversion is exercised by construction in enable_drops).

#![cfg(target_os = "linux")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, MainWindow, Size96, TextEdit};

#[test]
fn drop_handler_attaches_and_reads_cleanly() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));
        mw.set_layout(BoxLayout::vertical());

        assert!(mw.current_drop_files().is_empty(), "starts with no drop");

        let edit = TextEdit::new(&mw).expect("TextEdit::new");
        edit.set_read_only(true).expect("set_read_only");

        let fired = Rc::new(Cell::new(false));
        {
            let window = mw.clone();
            let edit = edit.clone();
            let fired = fired.clone();
            mw.on_drop_files(move || {
                fired.set(true);
                let files = window.current_drop_files();
                let text = files
                    .iter()
                    .map(|file| file.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\r\n");
                let _ = edit.set_text(&text);
            });
        }
        assert!(!fired.get(), "no event before a drop");
        assert!(mw.current_drop_files().is_empty(), "payload unchanged");

        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });
        mw.run().expect("mw.run");
    });

    app.join().expect("application thread panicked");
}
