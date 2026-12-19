//! Stage-28 test for the Windows backend: the pieces the
//! multiplepages example builds from — a vertical toolbar (walk's
//! CCS_VERT styles, buttons present) and Container::remove_child
//! (walk's page disposal: the child leaves the container and its
//! native window disappears).

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{
    Action, BoxLayout, Composite, Container, HSpacer, Label, MainWindow, Orientation, Size96,
    ToolBar,
};

#[test]
fn vertical_toolbar_and_remove_child() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(420, 320));
        let layout = BoxLayout::horizontal();
        layout.set_margins(xui::Margins::new(0, 0, 0, 0));
        layout.set_spacing(0).expect("spacing");
        mw.set_layout(layout);

        // walk's nav bar: vertical, carrying the page actions.
        let nav = ToolBar::with_orientation(&mw, Orientation::Vertical).expect("vertical bar");
        for title in ["Foo", "Bar", "Baz"] {
            let action = Action::new();
            action.set_text(title);
            action.set_checkable(true);
            nav.add_action(&action).expect("add_action");
        }
        assert_eq!(nav.item_count(), 3, "nav actions");

        // The page area: a composite whose child gets removed and
        // re-created, as walk's setCurrentAction disposes pages.
        let page_container = Composite::new(&mw).expect("page container");
        let page_layout = BoxLayout::horizontal();
        page_layout.set_margins(xui::Margins::new(0, 0, 0, 0));
        page_layout.set_spacing(0).expect("spacing");
        page_container.set_layout(page_layout);

        let page = Composite::new(&page_container).expect("page");
        page.set_layout(BoxLayout::horizontal());
        HSpacer::new(&page).expect("HSpacer");
        let label = Label::new(&page).expect("label");
        label.set_text("I'm the Foo page").expect("set_text");
        assert_eq!(page_container.children().len(), 1, "one page child");

        page_container.remove_child(&page);
        assert_eq!(
            page_container.children().len(),
            0,
            "the page left the container"
        );
        drop(page);

        mw.set_title("xui multiplepages test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui multiplepages test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));

    // The vertical toolbar: walk's CCS_VERT style on the control.
    let nav = window.wait_for_child("ToolbarWindow32", Duration::from_secs(5));
    const CCS_VERT: u32 = 1;
    assert_ne!(
        nav.style() & CCS_VERT,
        0,
        "the nav bar is not vertical"
    );
    let buttons = nav.send(
        windows::Win32::UI::Controls::TB_BUTTONCOUNT,
        0,
        0,
    );
    assert_eq!(buttons, 3, "three page buttons");

    // The removed page's label is gone (its native window died
    // with the handle).
    let mut still_there = true;
    for _ in 0..40 {
        if window.find_child_with_text("STATIC", "I'm the Foo page").is_none() {
            still_there = false;
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    assert!(!still_there, "the removed page's label outlived it");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
