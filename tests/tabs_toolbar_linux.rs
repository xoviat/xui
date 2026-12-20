//! TabWidget and ToolBar test for the GTK backend: the portable
//! contracts — page bookkeeping, exactly-once current-page events,
//! bounds-checked selection errors, and toolbar item counts.
//! Driving a notebook switch is a Windows-only stage limit (the
//! same one the other Linux tests record).

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{
    Action, Application, BoxLayout, Container, Label, MainWindow, Size96, TabWidget, ToolBar, Widget,
};

#[test]
fn tabs_and_toolbar_contracts() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let (bounds_tx, bounds_rx) = std::sync::mpsc::channel::<(i32, i32)>();
    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(400, 300));
        mw.set_layout(BoxLayout::vertical());

        let tabs = TabWidget::new(&mw).expect("TabWidget::new");
        assert_eq!(tabs.current_index(), -1, "starts without pages");
        assert_eq!(tabs.page_count(), 0, "starts empty");
        assert!(
            tabs.set_current_index(0).is_err(),
            "selecting without pages must fail"
        );

        // Exactly-once current-page events: counted through the
        // portable handle.
        let fired = std::rc::Rc::new(std::cell::Cell::new(0u32));
        {
            let fired = fired.clone();
            tabs.on_current_page_changed(move || fired.set(fired.get() + 1));
        }

        let one = tabs.add_page("One").expect("add_page One");
        one.set_layout(BoxLayout::horizontal());
        let one_label = Label::new(&one).expect("label");
        one_label.set_text("page one").expect("set_text");
        assert_eq!(tabs.current_index(), 0, "first page is current");
        assert_eq!(fired.get(), 1, "one event for the first selection");

        let two = tabs.add_page("Two").expect("add_page Two");
        two.set_layout(BoxLayout::horizontal());
        // The gh-1 regression watches the CURRENT page at
        // collection time (page Two): a hidden page never
        // allocates on GTK, so only the current one can be
        // laid out with a real size.
        let two_label = Label::new(&two).expect("label two");
        two_label.set_text("page two").expect("set_text two");
        assert_eq!(tabs.page_count(), 2, "page count");
        assert_eq!(tabs.current_index(), 0, "adding keeps the selection");
        assert!(
            tabs.set_current_index(2).is_err(),
            "out-of-bounds selection must fail"
        );
        assert_eq!(fired.get(), 1, "failed selections must not publish");

        tabs.set_current_index(1).expect("select the second");
        assert_eq!(tabs.current_index(), 1, "second page current");
        assert_eq!(fired.get(), 2, "one event for the switch");
        assert!(tabs.page(1).is_some(), "page() finds the second");
        assert!(tabs.page(5).is_none(), "page() past the end");

        tabs.set_current_index(1).expect("same index again");
        assert_eq!(fired.get(), 2, "unchanged index must not publish");

        // The toolbar builds its button list from shared actions.
        let tool_bar = ToolBar::new(&mw).expect("ToolBar::new");
        assert_eq!(tool_bar.item_count(), 0, "starts empty");
        let action = Action::new();
        action.set_text("Go");
        tool_bar.add_action(&action).expect("add_action");
        tool_bar.add_separator().expect("add_separator");
        assert_eq!(tool_bar.item_count(), 2, "items after add");

        // gh-1 regression: collect the current page's label
        // bounds while the loop runs — they used to stay at
        // their creation (zero) size because the recursion
        // stopped at the TabWidget.
        {
            let bounds_tx = bounds_tx.clone();
            let label = two_label.clone();
            let mut attempt = 0;
            let _ = gtk4::glib::timeout_add_local(Duration::from_millis(50), move || {
                attempt += 1;
                let bounds = label.bounds();
                if bounds.width > 0 && bounds.height > 0 || attempt >= 8 {
                    let _ = bounds_tx.send((bounds.width, bounds.height));
                    gtk4::glib::ControlFlow::Break
                } else {
                    gtk4::glib::ControlFlow::Continue
                }
            });
        }

        // The window closes itself shortly after the loop starts,
        // so `run` returns without a step loop.
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });

        mw.run().expect("mw.run");
    });

    app.join().expect("application thread panicked");

    let (width, height) = bounds_rx
        .try_recv()
        .expect("the bounds pass ran before the window closed");
    assert!(width > 0 && height > 0, "the page's label is laid out (gh-1)");
}
