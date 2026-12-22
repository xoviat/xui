//! owner test for the GTK backend: `set_owner` maps to the
//! transient-parent link and accepts both windows and a clear.
//! One test function (GTK pins the UI to its first test thread).

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{MainWindow, Size96};

#[test]
fn set_owner_smoke() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let owner = MainWindow::new().expect("owner MainWindow");
        owner.set_size(Size96::new(320, 240));
        owner.set_title("xui owner one").expect("set_title");
        let owned = MainWindow::new().expect("owned MainWindow");
        owned.set_size(Size96::new(320, 240));
        owned.set_title("xui owner two").expect("set_title");

        owned.set_owner(Some(&owner)).expect("set_owner");
        owned.set_owner(None).expect("clear the owner");
        // Give the main context a beat to process the
        // transient-for property change without errors.
        for _ in 0..5 {
            xui::Application::get().pump_events();
            thread::sleep(Duration::from_millis(10));
        }
    });

    app.join().expect("application thread panicked");
}
