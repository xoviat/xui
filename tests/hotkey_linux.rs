//! hotkey test for the GTK backend: `GlobalHotkey` reports
//! Unsupported, as walk's windows-only type does off Windows.

#![cfg(target_os = "linux")]

mod support;

use std::thread;

use support::UiTestLock;
use xui::{GlobalHotkey, MainWindow, Modifiers, Size96};

#[test]
fn global_hotkey_is_unsupported() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));
        match GlobalHotkey::new(&mw, Modifiers::CONTROL, 0x7B) {
            Err(error) => assert!(
                error.to_string().contains("not supported"),
                "Unsupported names the operation: {error}"
            ),
            Ok(_) => panic!("GlobalHotkey must be unsupported off Windows"),
        }
    });

    app.join().expect("application thread panicked");
}
