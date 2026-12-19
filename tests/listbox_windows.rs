//! ListBox test for the Windows backend: items through the native
//! control, and selection/activation through the LBN notifications
//! a user click would produce.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::WindowsAndMessaging::WM_COMMAND;
use xui::{BoxLayout, Container, Label, ListBox, MainWindow, Size96};

/// The list box notifications (walk's `LBN_SELCHANGE`, `LBN_DBLCLK`).
const LBN_SELCHANGE: usize = 1;
const LBN_DBLCLK: usize = 2;

/// `LB_GETCOUNT`, `LB_GETTEXT`, `LB_SETCURSEL` — the messages the
/// test drives directly (windows-rs has the LBS/LBN constants but
/// not every LB_* message).
const LB_GETCOUNT: u32 = 0x018B;
const LB_GETTEXT: u32 = 0x0189;
const LB_SETCURSEL: u32 = 0x0186;

#[test]
fn listbox_items_selection_and_activation() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(240, 320));
        mw.set_layout(BoxLayout::vertical());

        let status = Label::new(&mw).expect("Label::new");
        status.set_text("none").expect("status.set_text");

        let list = ListBox::new(&mw).expect("ListBox::new");
        list.set_items(["alpha", "beta", "gamma"]);
        {
            let status = status.clone();
            let watched = list.clone();
            list.on_current_index_changed(move || {
                let _ = status.set_text(&format!("idx {}", watched.current_index()));
            });
        }
        {
            let status = status.clone();
            list.on_item_activated(move || {
                let _ = status.set_text("activated");
            });
        }

        mw.set_title("xui listbox test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui listbox test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let status = window.wait_for_child("STATIC", Duration::from_secs(5));

    // The items reached the native control.
    let list = window.find_child("LISTBOX").expect("no list box");
    assert_eq!(list.send(LB_GETCOUNT, 0, 0), 3, "item count");
    let mut buffer = [0u16; 32];
    let copied = list.send(LB_GETTEXT, 0, buffer.as_mut_ptr() as isize);
    assert_eq!(copied, 5, "first item length");
    assert_eq!(
        String::from_utf16_lossy(&buffer[..copied as usize]),
        "alpha",
        "first item text"
    );

    // A user selection: the control changes the current index by
    // itself (LB_SETCURSEL does not notify), then delivers the
    // LBN_SELCHANGE notification to the PARENT — exactly what a
    // click produces (the system list box has its own wnd_proc;
    // ours sees the command on the parent).
    list.send(LB_SETCURSEL, 1, 0);
    window.send(WM_COMMAND, LBN_SELCHANGE << 16, list.handle());
    assert_eq!(status.text(), "idx 1", "selection event");

    // A double click: LBN_DBLCLK, also to the parent.
    window.send(WM_COMMAND, LBN_DBLCLK << 16, list.handle());
    assert_eq!(status.text(), "activated", "activation event");

    // WM_CLOSE ends the message loop; the thread returns the exit
    // code that `run` produced.
    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
