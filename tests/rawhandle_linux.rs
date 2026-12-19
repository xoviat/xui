//! Top-level raw-window-handle interop on GTK (REVIEW): under a
//! Wayland session the window hands out its real `wl_surface`;
//! under X11 — what CI's Xvfb provides — it reports
//! `HandleError::Unavailable` because `gdk4-x11` is not pulled
//! in by the feature. Both outcomes are the contract; a panic
//! is not.

#![cfg(all(feature = "raw-window-handle", target_os = "linux"))]

mod support;

use std::thread;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use support::UiTestLock;
use xui::MainWindow;

#[test]
fn window_handle_is_wayland_or_honestly_unavailable() {
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(|| -> xui::Result<()> {
        let mw = MainWindow::new()?;
        match mw.window_handle() {
            Ok(window) => match window.as_raw() {
                RawWindowHandle::Wayland(_) => {
                    // `surface` is a `NonNull` by type: the
                    // Wayland downcast plus `wl_surface_raw`
                    // already proved a real surface exists.
                }
                other => panic!("expected a Wayland handle, got {other:?}"),
            },
            Err(raw_window_handle::HandleError::Unavailable) => {
                // X11 session: documented, honest.
            }
            Err(other) => panic!("unexpected handle error: {other:?}"),
        }
        Ok(())
    });
    let outcome = app.join().expect("application thread panicked");
    outcome.expect("the window thread");
}
