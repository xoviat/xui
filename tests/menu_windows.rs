//! Menu/Action test for the Windows backend: builds a menu bar,
//! drives its items with native `WM_COMMAND` messages, and checks
//! the states (grayed, checked, hidden) and the rebuild-on-change
//! model that v1 uses for updates.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::WindowsAndMessaging::WM_COMMAND;
use xui::{Action, Container, Label, MainWindow, Menu, MenuBar, Size96};

const TITLE: &str = "xui menu test";

/// Menu state flags (`GetMenuState`).
const MF_GRAYED: u32 = 0x1;
const MF_CHECKED: u32 = 0x8;

#[test]
fn menu_actions_trigger_and_states_apply() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(|| {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));
        mw.set_layout(xui::BoxLayout::vertical());

        let label = Label::new(&mw).expect("Label::new");
        label.set_text("start").expect("label.set_text");

        let open = Action::new();
        open.set_text("Open file");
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
        wrap.on_triggered({
            let label = label.clone();
            move || {
                let _ = label.set_text("wrap");
            }
        });
        let locked = Action::new();
        locked.set_text("Locked");
        locked.set_enabled(false);
        let nested = Action::new();
        nested.set_text("Nested");
        nested.on_triggered({
            let label = label.clone();
            move || {
                let _ = label.set_text("nested");
            }
        });
        let ghost = Action::new();
        ghost.set_text("Ghost");
        ghost.set_visible(false);

        let file = Menu::new()
            .action(open.clone())
            .separator()
            .action(wrap.clone())
            .action(locked.clone())
            .action(ghost.clone())
            .submenu("More", Menu::new().action(nested.clone()));
        let bar = MenuBar::new().menu("File", file);
        mw.set_menu(&bar).expect("set_menu");

        // Changes after the install rebuild the bar; the test sees
        // only the final state, so each change is observable there.
        open.set_text("Open doc");
        nested.set_visible(false);
        nested.set_visible(true);

        mw.set_title(TITLE).expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title(TITLE, Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));

    let label = window.wait_for_child("STATIC", Duration::from_secs(5));

    // Rebuild-on-change: the text set after install shows and the
    // old text is gone; the hidden action is absent; the visible
    // one is back.
    assert!(
        window.menu_item_id("Open doc").is_some(),
        "set_text did not rebuild the bar"
    );
    assert!(
        window.menu_item_id("Open file").is_none(),
        "the old item text is still present"
    );
    assert!(
        window.menu_item_id("Ghost").is_none(),
        "visible(false) not applied"
    );
    assert!(
        window.menu_item_id("Nested").is_some(),
        "visible(true) did not bring the item back"
    );

    // States survive the rebuilds.
    let locked_id = window
        .menu_item_id("Locked")
        .expect("no locked item");
    assert_ne!(
        window.menu_item_state(locked_id) & MF_GRAYED,
        0,
        "enabled(false) not applied"
    );
    let wrap_id = window.menu_item_id("Wrap").expect("no wrap item");
    assert_ne!(
        window.menu_item_state(wrap_id) & MF_CHECKED,
        0,
        "initial checked missing"
    );

    // Drive a command natively: WM_COMMAND with the item id and
    // lParam == 0 — the full path (wnd_proc → action → event).
    let open_id = window
        .menu_item_id("Open doc")
        .expect("no open item");
    window.send(WM_COMMAND, open_id as usize, 0);
    assert_eq!(label.text(), "open", "triggered handler missed");

    // A checkable action toggles on trigger, and the rebuilt menu
    // shows the new state.
    window.send(WM_COMMAND, wrap_id as usize, 0);
    assert_eq!(label.text(), "wrap", "checkable trigger missed");
    assert_eq!(
        window.menu_item_state(wrap_id) & MF_CHECKED,
        0,
        "check did not toggle"
    );

    // Submenu items are found (the helper recurses) and trigger
    // through the same path.
    let nested_id = window
        .menu_item_id("Nested")
        .expect("no nested item");
    window.send(WM_COMMAND, nested_id as usize, 0);
    assert_eq!(label.text(), "nested", "submenu trigger missed");

    // WM_CLOSE ends the message loop; the thread returns the exit
    // code that `run` produced.
    window.close();
    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 0);
}
