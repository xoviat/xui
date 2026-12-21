//! Dialog test for the Windows backend: a message box and a file
//! dialog are modal on the application thread, so the test thread
//! finds each dialog by title and presses its own buttons — the
//! answers flow back (No → IDNO, a cancelled file dialog → no
//! paths).

#![cfg(target_os = "windows")]

mod support;

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{msg_box, msg_box_in, FileDialog, MainWindow, MsgBoxStyle, IDNO};

/// Finds a dialog button by label, ignoring the accelerator
/// ampersand Windows puts in the text (`"&No"`).
fn find_button(dialog: &support::Window, label: &str) -> support::Window {
    dialog
        .children()
        .into_iter()
        .find(|window| {
            window.class_name().eq_ignore_ascii_case("Button")
                && window.text().trim_start_matches('&') == label
        })
        .unwrap_or_else(|| panic!("no {label} button in the dialog"))
}

#[test]
fn msg_box_and_file_dialog_answer() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let (tx, rx) = mpsc::channel::<(i32, Vec<std::path::PathBuf>)>();

    let app = thread::spawn(move || {
        // A Yes/No box: the test thread presses its No button.
        let answer =
            msg_box("xui msgbox test", "question?", MsgBoxStyle::YES_NO).expect("msg_box");

        // An owned box: the owner window is the modal parent
        // (walk's MsgBox with an owner) and it answers the same
        // way.
        let mw = MainWindow::new().expect("MainWindow::new");
        let owned =
            msg_box_in(&mw, "xui owned msgbox", "owned?", MsgBoxStyle::YES_NO).expect("msg_box_in");
        assert_eq!(owned, IDNO, "the owned box answers IDNO too");

        // An open dialog, cancelled through its own Cancel button:
        // no paths come back, and the filter round-trips.
        let mut dialog = FileDialog::new();
        dialog.set_title("xui file dialog");
        dialog.set_filter("Text files (*.txt)|*.txt|All files (*.*)|*.*");
        dialog.set_default_extension("txt");
        assert_eq!(
            dialog.default_extension(),
            "txt",
            "default extension round-trips"
        );
        let paths = dialog.show_open().expect("show_open");
        assert!(dialog.file_paths().is_empty() || !paths.is_empty());

        let _ = tx.send((answer, paths));
    });

    // Press the message box's own No button — system cancel
    // messages (WM_CLOSE, WM_COMMAND/IDCANCEL, SC_CLOSE) are
    // ignored by the dialog proc, but a button click is what a
    // user does and it answers reliably.
    let message = support::Window::wait_for_title("xui msgbox test", Duration::from_secs(5));
    find_button(&message, "No").click();

    // The owned box: same protocol, modal to its owner.
    let owned = support::Window::wait_for_title("xui owned msgbox", Duration::from_secs(5));
    find_button(&owned, "No").click();

    // Cancel the file dialog the same way.
    let dialog = support::Window::wait_for_title("xui file dialog", Duration::from_secs(5));
    find_button(&dialog, "Cancel").click();

    let (answer, paths) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("dialog answers");
    assert_eq!(answer, IDNO, "the No button answers IDNO");
    assert!(
        paths.is_empty(),
        "a cancelled file dialog returns no paths, got {paths:?}"
    );

    app.join().expect("application thread panicked");
}

#[test]
fn folder_picker_is_new_style_and_owned() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let (tx, rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_title("xui folder owner").expect("set_title");
        let mut dialog = FileDialog::new();
        dialog.set_title("xui folder picker");
        let paths = dialog
            .show_browse_folder_in(&mw)
            .expect("show_browse_folder_in");
        tx.send(paths).expect("send paths");
        // Keep the owner window alive until the test has read
        // its state back.
        let _ = done_rx.recv_timeout(Duration::from_secs(5));
    });

    // The caption IS the title: only walk's modern IFileDialog
    // shows it — the classic SHBrowseForFolder window is
    // captioned "Browse For Folder" and demotes the title to
    // instruction text, so finding this window by its title
    // pins the style.
    let owner = support::Window::wait_for_title("xui folder owner", Duration::from_secs(5));
    let picker = support::Window::wait_for_title("xui folder picker", Duration::from_secs(5));
    picker.wait_visible(Duration::from_secs(5));
    // The owner is disabled for the modal run; poll briefly in
    // case the picker window becomes visible a beat ahead of
    // the disable.
    let disable_deadline = std::time::Instant::now() + Duration::from_secs(5);
    while owner.is_enabled() && std::time::Instant::now() < disable_deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !owner.is_enabled(),
        "the owner is disabled while the picker is modal to it"
    );

    find_button(&picker, "Cancel").click();

    let paths = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the picker answers");
    assert!(
        paths.is_empty(),
        "a cancelled picker returns no paths, got {paths:?}"
    );
    assert!(
        owner.is_enabled(),
        "the owner re-enables when the picker closes"
    );

    let _ = done_tx.send(());
    app.join().expect("application thread panicked");
}
