//! ComboBox test for the GTK backend: the portable contracts —
//! items round-trip, the selection event publishes exactly once
//! for programmatic changes, rebuilding clears the selection,
//! and walk's invalid-index error holds. User picks are a
//! Windows-only stage limit (the same one the other Linux tests
//! record).

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, ComboBox, Container, Label, MainWindow, Size96};

#[test]
fn combobox_items_and_selection() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(240, 320));
        mw.set_layout(xui::BoxLayout::vertical());

        let status = Label::new(&mw).expect("Label::new");
        status.set_text("none").expect("status.set_text");

        let combo = ComboBox::new(&mw).expect("ComboBox::new");
        combo.set_items(["alpha", "beta", "gamma"]);
        {
            let status = status.clone();
            let watched = combo.clone();
            combo.on_current_index_changed(move || {
                let _ = status.set_text(&format!("idx {}", watched.current_index()));
            });
        }

        // Items round-trip through the native control.
        assert_eq!(combo.items(), ["alpha", "beta", "gamma"], "items");
        assert_eq!(combo.item_text(1), "beta", "item text");

        // The programmatic selection publishes exactly once (the
        // native signal is swallowed), and the index reads back.
        combo.set_current_index(1).expect("select 1");
        assert_eq!(combo.current_index(), 1, "current index");
        assert_eq!(status.text(), "idx 1", "selection event");

        // Setting the same index again publishes nothing.
        combo.set_current_index(1).expect("same index");
        assert_eq!(status.text(), "idx 1", "unchanged index must not publish");

        // walk's invalid index: past the items, and not -1.
        assert!(
            combo.set_current_index(9).is_err(),
            "an index past the items is an error"
        );
        assert_eq!(status.text(), "idx 1", "a rejected index must not publish");

        // Rebuilding clears the selection and announces it.
        combo.set_items(["one", "two"]);
        assert_eq!(combo.current_index(), -1, "rebuild clears selection");
        assert_eq!(status.text(), "idx -1", "rebuild event");

        // The window closes itself shortly after the loop starts,
        // so `run` returns without a step loop.
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });

        mw.run().expect("mw.run")
    });

    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 0, "run returned a failure");
}
