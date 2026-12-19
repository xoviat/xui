//! Dialog contracts on the GTK backend: the result protocol
//! (walk's `Result`/`Accept`/`Cancel`/`Close`) and the modal wait
//! — `run` blocks in the nested loop until the dialog is
//! destroyed, then reports what closed it.

#![cfg(target_os = "linux")]

mod support;

use std::time::{Duration, Instant};

use support::UiTestLock;
use xui::{Dialog, MainWindow, PushButton, Size};

#[test]
fn dialog_result_protocol() {
    let _lock = UiTestLock::acquire();

    let mw = MainWindow::new().expect("MainWindow::new");
    let dlg = Dialog::new(&mw).expect("Dialog::new");
    assert_eq!(dlg.result(), 0, "a fresh dialog has no result");

    // accept/cancel/close set the result and destroy the window
    // (no loop needed — the setters are synchronous).
    let dlg = Dialog::new(&mw).expect("Dialog::new");
    dlg.accept();
    assert_eq!(dlg.result(), Dialog::OK, "accept reports OK");

    let dlg = Dialog::new(&mw).expect("Dialog::new");
    dlg.cancel();
    assert_eq!(dlg.result(), Dialog::CANCEL, "cancel reports CANCEL");

    let dlg = Dialog::new(&mw).expect("Dialog::new");
    dlg.close(Dialog::CLOSE);
    assert_eq!(dlg.result(), Dialog::CLOSE, "close reports its code");

    // walk's descendant rule: a button of another window is
    // refused as default/cancel.
    let other = MainWindow::new().expect("MainWindow::new");
    let foreign = PushButton::new(&other).expect("PushButton::new");
    let dlg = Dialog::new(&mw).expect("Dialog::new");
    assert!(
        dlg.set_default_button(&foreign).is_err(),
        "a foreign button is not a descendant"
    );
    assert!(
        dlg.set_cancel_button(&foreign).is_err(),
        "a foreign button is not a descendant"
    );
}

#[test]
fn dialog_run_blocks_until_it_is_closed() {
    let _lock = UiTestLock::acquire();

    let mw = MainWindow::new().expect("MainWindow::new");
    let dlg = Dialog::new(&mw).expect("Dialog::new");
    dlg.set_title("xui dialog linux test").expect("set_title");
    dlg.set_client_size(Size::new(320, 160));

    let yes = PushButton::new(&dlg).expect("PushButton::new");
    yes.set_text("Yes").expect("set_text");
    dlg.set_default_button(&yes).expect("default");
    yes.on_clicked({
        let dlg = dlg.clone();
        move || dlg.accept()
    });

    // Once the modal loop is running, accept from inside it: the
    // dialog is destroyed, the nested loop ends, run returns with
    // the result. (The button's own click path — IDOK through the
    // default button — is driven for real by the Windows test;
    // GTK's activation needs the native handle xui does not
    // expose.)
    let fired = std::rc::Rc::new(std::cell::Cell::new(false));
    gtk4::glib::timeout_add_local(Duration::from_millis(100), {
        let fired = fired.clone();
        let dlg = dlg.clone();
        move || {
            fired.set(true);
            dlg.accept();
            gtk4::glib::ControlFlow::Break
        }
    });

    let start = Instant::now();
    let _code = dlg.run().expect("dlg.run");
    let waited = start.elapsed();

    assert!(fired.get(), "the loop ran the scheduled click");
    assert!(
        waited >= Duration::from_millis(80),
        "run blocked in the modal loop ({waited:?})"
    );
    assert_eq!(dlg.result(), Dialog::OK, "the click accepted");
}
