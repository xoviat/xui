//! ExternalWidget contracts, portable across the live backends:
//! class registration (a no-op where classes mean nothing),
//! children of a registered class, and the widget surface —
//! name, background, mouse events.
//!
//! macOS is excluded (widget creation on libtest's worker thread
//! is refused by AppKit — `ui_macos.rs` covers that platform).

#![cfg(not(target_os = "macos"))]

mod support;

use support::UiTestLock;
use xui::{
    register_window_class, Background, BoxLayout, Color, Container, ExternalWidget, MainWindow,
    Size96, Widget,
};

#[test]
fn external_widget_of_a_registered_class() {
    let _lock = UiTestLock::acquire();

    // Registering twice succeeds (walk's registeredWindowClasses
    // allows it too) — a no-op on GTK.
    register_window_class("Xui Test Widget Class").expect("register");
    register_window_class("Xui Test Widget Class").expect("register again");

    let mw = MainWindow::new().expect("MainWindow::new");
    mw.set_title("xui external widgets test").expect("set_title");
    mw.set_size(Size96::new(320, 240));
    mw.set_layout(BoxLayout::horizontal());

    let widget = ExternalWidget::new(&mw, "Xui Test Widget Class").expect("create");
    widget.set_name("first");
    assert_eq!(widget.name(), "first", "name round-trips");

    // walk's green solid brush through the stage-34 background.
    widget.set_background(Some(Background::Solid(Color::rgb(0, 255, 0))));
    assert_eq!(
        widget.background(),
        Some(Background::Solid(Color::rgb(0, 255, 0))),
        "background round-trip"
    );
    widget.set_background(None);
    assert!(widget.background().is_none(), "cleared");

    // The mouse event exists to attach to (the payload reads
    // through `current_mouse_event`; firing it needs real input
    // — the Windows test sends the message).
    let clicks = std::rc::Rc::new(std::cell::Cell::new(0u32));
    widget.mouse_down().attach({
        let clicks = clicks.clone();
        move || clicks.set(clicks.get() + 1)
    });
    assert_eq!(clicks.get(), 0, "nothing fired yet");

    // A second widget of the same class (walk's a, b, c loop).
    let second = ExternalWidget::new(&mw, "Xui Test Widget Class").expect("create second");
    second.set_name("second");
    assert_eq!(second.name(), "second");
}

/// On Windows the class runs our window procedure, so a real
/// `WM_LBUTTONDOWN` publishes the event — the path walk's
/// example logs from its custom WndProc.
#[cfg(target_os = "windows")]
#[test]
fn external_widget_mouse_from_the_window_procedure() {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread;
    use std::time::Duration;

    static FIRED: AtomicU32 = AtomicU32::new(0);

    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        register_window_class("Xui Test Mouse Class").expect("register");
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_title("xui external mouse test").expect("set_title");
        let widget = ExternalWidget::new(&mw, "Xui Test Mouse Class").expect("create");
        widget.mouse_down().attach(|| {
            FIRED.fetch_add(1, Ordering::SeqCst);
        });
        mw.run().expect("mw.run");
    });

    let window = support::Window::wait_for_title(
        "xui external mouse test",
        Duration::from_secs(5),
    );
    window.wait_visible(Duration::from_secs(5));
    let child = window
        .find_child("Xui Test Mouse Class")
        .expect("the external widget is there");

    // The real message, as the mouse would send it (client
    // coordinates in lParam).
    child.send(0x0201 /* WM_LBUTTONDOWN */, 0, (10 << 16) | 20);
    assert_eq!(
        FIRED.load(Ordering::SeqCst),
        1,
        "the window procedure published mouse_down"
    );

    window.close();
    app.join().expect("app thread");
}
