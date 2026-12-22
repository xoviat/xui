//! owner test for the Windows backend: `set_owner` moves the
//! `GWLP_HWNDPARENT` link (walk's `FormBase.SetOwner`) and an
//! MDI child refuses an owner, as walk's does.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Dialog, MdiMainWindow, MainWindow, Size96};

#[test]
fn set_owner_moves_the_link_and_mdi_refuses_it() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let owner = MainWindow::new().expect("owner MainWindow");
        owner.set_size(Size96::new(320, 240));
        owner.set_title("xui owner one").expect("set_title");
        let owned = MainWindow::new().expect("owned MainWindow");
        owned.set_size(Size96::new(320, 240));
        owned.set_title("xui owner two").expect("set_title");

        // The link is read back by the test thread through the
        // support facility; drive it here while the windows
        // exist.
        assert_eq!(
            support::Window::wait_for_title("xui owner two", Duration::from_secs(5)).owner_handle(),
            0,
            "a fresh window starts ownerless"
        );
        owned.set_owner(Some(&owner)).expect("set_owner");
        assert_eq!(
            support::Window::find_by_title("xui owner two")
                .expect("owned window")
                .owner_handle(),
            support::Window::find_by_title("xui owner one")
                .expect("owner window")
                .handle(),
            "the link points at the owner"
        );
        owned.set_owner(None).expect("clear the owner");
        assert_eq!(
            support::Window::find_by_title("xui owner two")
                .expect("owned window")
                .owner_handle(),
            0,
            "the link is cleared"
        );

        // A dialog keeps the owner it was created with and can
        // move it (walk's FormBase.SetOwner on a Dialog).
        let dialog = Dialog::new(&owner).expect("Dialog::new");
        dialog.set_title("xui owner dialog").expect("set_title");
        let dialog_window =
            support::Window::wait_for_title("xui owner dialog", Duration::from_secs(5));
        assert_eq!(
            dialog_window.owner_handle(),
            support::Window::find_by_title("xui owner one")
                .expect("owner window")
                .handle(),
            "the dialog's creation owner is the link"
        );
        dialog.set_owner(None).expect("clear the dialog owner");
        assert_eq!(dialog_window.owner_handle(), 0, "cleared");

        // walk: SetOwner on an MDI child returns an error — an
        // MDI child belongs to its frame.
        let frame = MdiMainWindow::new().expect("MdiMainWindow::new");
        let child = frame.new_child().expect("new_child");
        assert!(
            child.set_owner(Some(&owner)).is_err(),
            "an MDI child refuses an owner, as walk's does"
        );
    });

    app.join().expect("application thread panicked");
}
