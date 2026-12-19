//! Stage-28 test for the GTK backend: the portable contracts of
//! the multiplepages pieces — remove_child bookkeeping and the
//! vertical toolbar's action list. Geometry and native styles are
//! the Windows-only stage limit, as in the other Linux tests.

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{
    Action, Application, BoxLayout, Composite, Container, HSpacer, Label, MainWindow, Orientation,
    Size96, ToolBar, Widget,
};

#[test]
fn page_container_and_vertical_toolbar() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(420, 320));
        mw.set_layout(BoxLayout::vertical());

        let nav = ToolBar::with_orientation(&mw, Orientation::Vertical).expect("vertical bar");
        let action = Action::new();
        action.set_text("Foo");
        action.set_checkable(true);
        nav.add_action(&action).expect("add_action");
        assert_eq!(nav.item_count(), 1, "nav actions");

        let page_container = Composite::new(&mw).expect("page container");
        page_container.set_layout(BoxLayout::horizontal());
        let page = Composite::new(&page_container).expect("page");
        page.set_layout(BoxLayout::horizontal());
        let label = Label::new(&page).expect("label");
        label.set_text("I'm the Foo page").expect("set_text");
        HSpacer::new(&page).expect("HSpacer");
        assert_eq!(page_container.children().len(), 1, "one page");

        // walk's page switch: remove + drop, then re-create.
        page_container.remove_child(&page);
        assert_eq!(page_container.children().len(), 0, "removed");
        assert!(!page_container.children().iter().any(|c| std::rc::Rc::ptr_eq(c, page.core())),
            "the container dropped the child");
        drop(page);

        let rebuilt = Composite::new(&page_container).expect("rebuild");
        rebuilt.set_layout(BoxLayout::horizontal());
        let label = Label::new(&rebuilt).expect("label");
        label.set_text("I'm the Bar page").expect("set_text");
        assert_eq!(page_container.children().len(), 1, "recreated");

        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });
        mw.run().expect("mw.run");
    });

    app.join().expect("application thread panicked");
}
