//! Dialog test for the Windows backend: the modal run ends when
//! the dialog is destroyed and reports the result — walk's
//! `Dialog.Run`/`Result` — and the dialog commands press the
//! default and cancel buttons (walk's `Dialog.WndProc` on
//! IDOK/IDCANCEL).

#![cfg(target_os = "windows")]

mod support;

use std::sync::atomic::{AtomicI32, Ordering};
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Dialog, MainWindow, PushButton, Size96, Widget};

static RESULT: AtomicI32 = AtomicI32::new(-999);

/// The modal run ends on the app thread (BM_CLICK's WM_COMMAND is
/// posted), so the result is polled for a moment instead of read
/// straight after the trigger.
fn wait_for_result() -> i32 {
    let start = std::time::Instant::now();
    loop {
        let result = RESULT.load(Ordering::SeqCst);
        if result != -999 {
            return result;
        }
        if start.elapsed() >= Duration::from_secs(5) {
            return result;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn dialog_runs_modally_and_reports_the_result() {
    let _lock = UiTestLock::acquire();
    RESULT.store(-999, Ordering::SeqCst);

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_title("xui dialog owner").expect("set_title");
        let dlg = Dialog::new(&mw).expect("Dialog::new");
        dlg.set_title("xui dialog test").expect("set_title");
        dlg.set_client_size(Size96::new(320, 160));

        let yes = PushButton::new(&dlg).expect("PushButton::new");
        yes.set_text("Yes").expect("set_text");
        let no = PushButton::new(&dlg).expect("PushButton::new");
        no.set_text("No").expect("set_text");
        // The buttons sit at known spots (no layout: manual bounds
        // are kept, walk's generated dialog_ui does the same).
        yes.set_bounds(xui::Rectangle::new(40, 40, 100, 30));
        no.set_bounds(xui::Rectangle::new(40, 80, 100, 30));

        dlg.set_default_button(&yes).expect("default");
        dlg.set_cancel_button(&no).expect("cancel");

        // The handlers capture the dialog — an accepted test-only
        // cycle: the process ends with it (the Event docs' Weak
        // rule is for long-lived apps).
        yes.on_clicked({
            let dlg = dlg.clone();
            move || dlg.accept()
        });
        no.on_clicked({
            let dlg = dlg.clone();
            move || dlg.cancel()
        });

        // The modal wait: the test thread clicks, the handler
        // destroys the dialog, run() returns with the result.
        let result = dlg.run().expect("dlg.run");
        RESULT.store(result, Ordering::SeqCst);

        // The owner survives the dialog (walk's Run returns to
        // it) — and so does the app loop.
        mw.run().expect("mw.run");
    });

    // The dialog appears modally...
    let dialog = support::Window::wait_for_title("xui dialog test", Duration::from_secs(5));
    dialog.wait_visible(Duration::from_secs(5));

    // ...the owner exists but is disabled while it is up.
    let owner = support::Window::wait_for_title("xui dialog owner", Duration::from_secs(5));
    assert!(
        !owner.is_enabled(),
        "the owner is disabled during the modal run"
    );

    // Enter's button (the default) accepts: click it and the
    // modal run ends with Dialog::OK.
    let yes = dialog
        .find_child_with_text("BUTTON", "Yes")
        .expect("the default button is there");
    yes.click();

    assert_eq!(
        wait_for_result(),
        Dialog::OK,
        "the default button's click accepts the dialog"
    );

    // The owner is re-enabled and its loop runs until closed.
    assert!(owner.is_enabled(), "the owner is re-enabled after run");
    owner.close();
    app.join().expect("app thread");
}

#[test]
fn escape_command_cancels_the_dialog() {
    let _lock = UiTestLock::acquire();
    RESULT.store(-999, Ordering::SeqCst);

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_title("xui dialog cancel owner").expect("set_title");
        let dlg = Dialog::new(&mw).expect("Dialog::new");
        dlg.set_title("xui dialog cancel test").expect("set_title");

        let cancel = PushButton::new(&dlg).expect("PushButton::new");
        cancel.set_text("Cancel").expect("set_text");
        dlg.set_cancel_button(&cancel).expect("cancel");
        cancel.on_clicked({
            let dlg = dlg.clone();
            move || dlg.cancel()
        });

        let result = dlg.run().expect("dlg.run");
        RESULT.store(result, Ordering::SeqCst);
        mw.run().expect("mw.run");
    });

    let dialog = support::Window::wait_for_title(
        "xui dialog cancel test",
        Duration::from_secs(5),
    );
    dialog.wait_visible(Duration::from_secs(5));

    // Escape arrives as WM_COMMAND with IDCANCEL in the low word
    // and no control in lParam — the dialog's command path
    // presses the cancel button.
    dialog.send(0x0111 /* WM_COMMAND */, 2 /* IDCANCEL */, 0);

    assert_eq!(
        wait_for_result(),
        Dialog::CANCEL,
        "IDCANCEL presses the cancel button"
    );

    let owner = support::Window::wait_for_title(
        "xui dialog cancel owner",
        Duration::from_secs(5),
    );
    owner.close();
    app.join().expect("app thread");
}
