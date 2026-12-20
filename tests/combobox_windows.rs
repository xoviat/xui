//! ComboBox test for the Windows backend: items through the
//! native control, and selection through the CBN_SELCHANGE
//! notification a user pick would produce (the portable side
//! validates and publishes; walk's "invalid index" is the range
//! check).

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::WindowsAndMessaging::WM_COMMAND;
use xui::{BoxLayout, ComboBox, Container, Label, MainWindow, Size96};

/// The combo's selection notification (walk's `CBN_SELCHANGE`).
const CBN_SELCHANGE: usize = 1;

/// `CB_GETCOUNT`, `CB_GETLBTEXT`, `CB_SETCURSEL` — the messages
/// the test drives directly (windows-rs carries the CB_* family,
/// but local constants match the list box test's style).
const CB_GETCOUNT: u32 = 0x0146;
const CB_GETLBTEXT: u32 = 0x0148;
const CB_SETCURSEL: u32 = 0x014E;

#[test]
fn combobox_items_and_selection() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(240, 320));
        mw.set_layout(BoxLayout::vertical());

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

        // Portable contracts: the items, a selection that
        // publishes once, the unchanged index staying silent,
        // and walk's invalid-index error.
        assert_eq!(combo.items(), ["alpha", "beta", "gamma"], "items");
        combo.set_current_index(0).expect("select 0");
        assert_eq!(combo.current_index(), 0, "current index");
        assert_eq!(status.text(), "idx 0", "selection event");
        combo.set_current_index(0).expect("same index");
        assert_eq!(status.text(), "idx 0", "unchanged index must not publish");
        assert!(
            combo.set_current_index(9).is_err(),
            "an index past the items is walk's invalid index"
        );
        combo.set_current_index(-1).expect("clear");
        assert_eq!(combo.current_index(), -1, "cleared");
        assert_eq!(status.text(), "idx -1", "clear event");

        mw.set_title("xui combobox test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui combobox test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let status = window.wait_for_child("STATIC", Duration::from_secs(5));

    // The items reached the native control.
    let combo = window.find_child("COMBOBOX").expect("no combo box");
    assert_eq!(combo.send(CB_GETCOUNT, 0, 0), 3, "item count");
    let mut buffer = [0u16; 32];
    let copied = combo.send(CB_GETLBTEXT, 0, buffer.as_mut_ptr() as isize);
    assert_eq!(copied, 5, "first item length");
    assert_eq!(
        String::from_utf16_lossy(&buffer[..copied as usize]),
        "alpha",
        "first item text"
    );

    // A user pick: the control changes the current index by
    // itself (CB_SETCURSEL does not notify), then delivers the
    // CBN_SELCHANGE notification to the PARENT — exactly what a
    // dropdown pick produces.
    combo.send(CB_SETCURSEL, 1, 0);
    window.send(WM_COMMAND, CBN_SELCHANGE << 16, combo.handle());
    assert_eq!(status.text(), "idx 1", "selection event");

    // WM_CLOSE ends the message loop; the thread returns the exit
    // code that `run` produced.
    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
