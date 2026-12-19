//! LinkLabel test for the GTK backend: walk-style markup is set,
//! stored and read back exactly (the Pango conversion is internal
//! — its parser is unit-tested in the backend), and the portable
//! text event publishes. Driving an activation is the Windows
//! stage limit (the same one the other Linux tests record).

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, LinkLabel, MainWindow, Size96};

const WALK_TEXT: &str = "I can contain multiple links like <a id=\"this\" href=\"https://golang.org\">this</a> or <a id=\"that\" href=\"https://github.com/lxn/walk\">that one</a>.";

#[test]
fn linklabel_markup_roundtrips() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(400, 300));
        mw.set_layout(BoxLayout::vertical());

        let label = LinkLabel::new(&mw).expect("LinkLabel::new");
        assert_eq!(label.text(), "", "starts empty");

        // The walk-style markup is stored as given — the Pango
        // rewrite happens only at the widget.
        let fired = std::rc::Rc::new(std::cell::Cell::new(0u32));
        {
            let fired = fired.clone();
            label.on_text_changed(move || fired.set(fired.get() + 1));
        }
        label.set_text(WALK_TEXT).expect("set_text");
        assert_eq!(label.text(), WALK_TEXT, "markup round-trip");
        assert_eq!(fired.get(), 1, "text_changed for the first set");

        label.set_text("plain <b>text</b>").expect("set_text 2");
        assert_eq!(label.text(), "plain <b>text</b>", "second set");
        assert_eq!(fired.get(), 2, "text_changed for the second set");

        // Setting the same text is a no-op (the getter compares).
        label.set_text("plain <b>text</b>").expect("set_text again");
        assert_eq!(fired.get(), 2, "unchanged text must not publish");

        // The window closes itself shortly after the loop starts,
        // so `run` returns without a step loop.
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });

        mw.run().expect("mw.run");
    });

    app.join().expect("application thread panicked");
}
