//! task dialog test for the Windows backend: the dialog shows
//! with its own caption, and pressing a custom button returns
//! its id — the walk contract of `Show`.

#![cfg(target_os = "windows")]

mod support;

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{TaskDialog, TaskDialogButton, TaskDialogCommonButtons, TaskDialogIcon};

#[test]
fn task_dialog_answers_with_the_chosen_button() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    if !TaskDialog::available() {
        eprintln!("note: TaskDialogIndirect unavailable, skipping");
        return;
    }

    let (tx, rx) = mpsc::channel();
    let app = thread::spawn(move || {
        let dialog = TaskDialog {
            title: "xui task dialog".into(),
            main_instruction: "Pick one".into(),
            content: "A custom button and two common ones.".into(),
            icon: TaskDialogIcon::Information,
            common_buttons: TaskDialogCommonButtons::YES | TaskDialogCommonButtons::NO,
            buttons: vec![TaskDialogButton {
                id: 100,
                text: "Custom".into(),
            }],
            allow_cancel: true,
            ..Default::default()
        };
        let result = dialog.show().expect("show");
        tx.send(result.button).expect("send the button id");
    });

    let window = support::Window::wait_for_title("xui task dialog", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    find_button(&window, "Custom").click();

    let button = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the dialog answers");
    assert_eq!(button, 100, "the custom button's id comes back");

    app.join().expect("application thread panicked");
}

/// Finds a dialog button by label, ignoring the accelerator
/// ampersand Windows puts in the text.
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
