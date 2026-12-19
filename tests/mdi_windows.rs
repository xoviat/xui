//! MDI test for the Windows backend: a frame with documents —
//! creation through WM_MDICREATE, activation tracking (the
//! portable active-child event fires from WM_MDIACTIVATE),
//! titles, and closing through the client.

#![cfg(target_os = "windows")]

mod support;

use support::UiTestLock;
use xui::MdiMainWindow;

#[test]
fn mdi_children_activate_and_close() {
    let _lock = UiTestLock::acquire();

    let frame = MdiMainWindow::new().expect("MdiMainWindow::new");
    frame.set_title("xui mdi test").expect("set_title");

    let fired = std::rc::Rc::new(std::cell::Cell::new(0u32));
    frame.on_active_mdi_child_changed({
        let fired = fired.clone();
        move || fired.set(fired.get() + 1)
    });

    // Two documents (walk's newDocument loop).
    let first = frame.new_child().expect("first child");
    first.set_title("Document 1").expect("title");
    first.set_bounds(xui::Rectangle::new(0, 0, 400, 250));
    let second = frame.new_child().expect("second child");
    second.set_title("Document 2").expect("title");
    second.set_bounds(xui::Rectangle::new(20, 20, 400, 250));
    assert_eq!(frame.mdi_children().len(), 2, "both registered");

    // Activating publishes through the portable event (the
    // backend reads WM_MDIACTIVATE synchronously).
    first.activate().expect("activate first");
    assert!(first.is_active(), "first is active");
    assert_eq!(
        frame
            .active_mdi_child()
            .map(|child| child.title())
            .as_deref(),
        Some("Document 1"),
        "active child readable"
    );
    let after_first = fired.get();
    assert!(after_first >= 1, "the activation published");

    second.activate().expect("activate second");
    assert!(second.is_active() && !first.is_active());
    assert!(fired.get() > after_first, "the change published again");

    // Titles flow through the child (and, when active, to the
    // frame — the portable setter does both).
    second.set_title("Document 2 (changed)").expect("retitle");
    assert_eq!(second.title(), "Document 2 (changed)");

    // Maximize/restore state queries answer (the window is real).
    second.maximize();
    assert!(second.is_maximized(), "maximized");
    second.restore();
    assert!(!second.is_maximized(), "restored");

    // Closing through the client removes it from the frame and
    // republishes the active child.
    second.close();
    assert_eq!(frame.mdi_children().len(), 1, "one left");
    assert_ne!(
        frame.active_mdi_child().map(|child| child.title()),
        Some("Document 2 (changed)".to_string()),
        "the closed child is not active"
    );

    // The Window menu needs a menu bar on the frame first (the
    // client re-parents the submenu into it), then the arrange
    // commands run — the client accepts them with one child.
    let dummy = xui::Action::new();
    dummy.set_text("Dummy");
    let window_menu = xui::Menu::new().action(dummy);
    let bar = xui::MenuBar::new().menu("&Window", window_menu.clone());
    frame.set_menu(&bar).expect("menu bar");
    frame.set_window_menu(&window_menu).expect("window menu");
    frame.cascade().expect("cascade");
    frame.tile_horizontally().expect("tile h");
    frame.tile_vertically().expect("tile v");
    frame.arrange_icons().expect("icons");

    frame.close_all_mdi_children();
    assert!(
        frame.mdi_children().is_empty(),
        "close all emptied the frame"
    );
}
