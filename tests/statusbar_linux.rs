//! StatusBar test for the GTK backend: the portable list
//! contracts — containment, rollback-shaped errors, visibility
//! following the item count. Native part rendering and clicks are
//! the Windows stage limit (the same one the other Linux tests
//! record).

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, MainWindow, Size96, StatusBar, StatusBarItem, Widget};

#[test]
fn statusbar_list_contracts() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(400, 240));
        mw.set_layout(BoxLayout::vertical());

        let bar = StatusBar::new(&mw).expect("StatusBar::new");
        assert!(!bar.visible(), "a bar without items is hidden");
        assert!(bar.items().is_empty(), "starts empty");

        let first = StatusBarItem::new();
        first.set_text("left").expect("set_text");
        first.set_tool_tip("a tip").expect("set_tool_tip");
        first.set_width(80).expect("set_width");
        bar.items().add(first.clone()).expect("add first");
        assert!(bar.visible(), "the bar shows with its first item");
        assert_eq!(bar.items().len(), 1, "item count");
        assert!(bar.items().contains(&first), "contains added item");

        // walk's containment rule: an item already in a bar cannot
        // be added to another (or again).
        let err = bar.items().add(first.clone());
        assert!(err.is_err(), "double containment must fail");
        assert_eq!(bar.items().len(), 1, "failed add leaves the list");

        // Out-of-bounds indices are errors, not panics.
        assert!(bar.items().at(5).is_none(), "at() past the end");
        assert!(
            bar.items().insert(9, StatusBarItem::new()).is_err(),
            "insert out of bounds"
        );
        assert!(
            bar.items().remove_at(9).is_err(),
            "remove out of bounds"
        );

        let second = StatusBarItem::new();
        second.set_text("\tcenter").expect("set_text");
        bar.items().add(second.clone()).expect("add second");
        assert_eq!(bar.items().len(), 2, "second item");
        assert_eq!(bar.items().at(1).unwrap().text(), "\tcenter", "stored as given");

        // Removal and clearing restore the hidden state when the
        // bar runs out of items.
        bar.items().remove(&second).expect("remove");
        assert_eq!(bar.items().len(), 1, "after remove");
        assert!(!bar.items().contains(&second), "removed item is out");
        bar.items().clear().expect("clear");
        assert!(bar.items().is_empty(), "cleared");
        assert!(!bar.visible(), "the bar hides without items");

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
