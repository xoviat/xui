//! Top-level raw-window-handle interop (REVIEW): a main window
//! hands out its real Win32 HWND — the contract `wgpu`-style
//! consumers rely on. Feature-gated; the default build never
//! sees it.

#![cfg(all(feature = "raw-window-handle", target_os = "windows"))]

mod support;

use std::thread;

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};
use support::UiTestLock;
use xui::MainWindow;

#[test]
fn main_window_exposes_its_win32_handle() {
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(|| -> xui::Result<()> {
        let mw = MainWindow::new()?;

        let window = mw.window_handle().expect("window handle");
        match window.as_raw() {
            RawWindowHandle::Win32(win32) => {
                assert_ne!(win32.hwnd.get(), 0, "a real, non-null HWND");
            }
            other => panic!("expected a Win32 handle, got {other:?}"),
        }

        // The display side exists too (Win32 needs no data).
        mw.display_handle().expect("display handle");

        // A second window hands out a different handle.
        let other = MainWindow::new()?;
        let other_raw = other.window_handle().expect("second window handle");
        assert_ne!(
            other_raw.as_raw(),
            window.as_raw(),
            "two windows, two handles"
        );
        Ok(())
    });
    let outcome = app.join().expect("application thread panicked");
    outcome.expect("the window thread");
}
