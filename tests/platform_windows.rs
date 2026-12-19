//! The Windows-native extension hands out the real HWND
//! (REVIEW: NWG's public raw handles, without NWG's handle
//! model — `NonZeroIsize`, no `windows-rs` type).

#![cfg(target_os = "windows")]

mod support;

use std::thread;

use support::UiTestLock;
use xui::MainWindow;

#[test]
fn hwnd_is_the_real_nonzero_handle() {
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(|| -> xui::Result<()> {
        let mw = MainWindow::new()?;
        let hwnd = xui::platform::windows::hwnd(&mw).expect("hwnd");
        assert_ne!(hwnd.get(), 0, "a real, non-null HWND");

        // Two windows, two handles.
        let other = MainWindow::new()?;
        let other_hwnd = xui::platform::windows::hwnd(&other).expect("second hwnd");
        assert_ne!(hwnd, other_hwnd, "distinct handles");
        Ok(())
    });
    let outcome = app.join().expect("application thread panicked");
    outcome.expect("the window thread");
}
