//! Menu/Action test for the GTK backend: the menu builds, installs
//! and rebuilds through the portable changes. Activation is a
//! Windows-only stage limit (no native click driver here), so this
//! file covers the construction and update contracts.

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Action, Application, Container, Label, MainWindow, Menu, MenuBar, Size96};

#[test]
fn menu_builds_and_rebuilds() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));
        mw.set_layout(xui::BoxLayout::vertical());

        let label = Label::new(&mw).expect("Label::new");
        label.set_text("start").expect("label.set_text");

        let open = Action::new();
        open.set_text("Open");
        open.on_triggered({
            let label = label.clone();
            move || {
                let _ = label.set_text("open");
            }
        });
        let wrap = Action::new();
        wrap.set_text("Wrap");
        wrap.set_checkable(true);
        wrap.set_checked(true);
        let ghost = Action::new();
        ghost.set_text("Ghost");
        ghost.set_visible(false);
        let nested = Action::new();
        nested.set_text("Nested");

        let bar = MenuBar::new().menu(
            "File",
            Menu::new()
                .action(open.clone())
                .separator()
                .action(wrap.clone())
                .action(ghost.clone())
                .submenu("More", Menu::new().action(nested.clone())),
        );
        mw.set_menu(&bar).expect("set_menu");

        // Every portable change rebuilds the model; none may fail.
        open.set_text("Open doc");
        wrap.set_enabled(false);
        wrap.set_checked(false);
        ghost.set_visible(true);
        nested.set_visible(false);
        nested.set_visible(true);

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
