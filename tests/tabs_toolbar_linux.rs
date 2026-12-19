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
    Action, Application, BoxLayout, Container, MainWindow, Size96, TabWidget, ToolBar,
};

#[test]
fn tabs_and_toolbar_contracts() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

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
        assert_eq!(tabs.current_index(), 0, "first page is current");
        assert_eq!(fired.get(), 1, "one event for the first selection");

        let two = tabs.add_page("Two").expect("add_page Two");
        two.set_layout(BoxLayout::horizontal());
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
