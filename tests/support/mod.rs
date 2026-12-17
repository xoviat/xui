//! The UI test facility: find windows, read and set their state, click
//! controls, and take screenshots.
//!
//! The interaction side uses raw window messages (`EnumWindows`,
//! `WM_GETTEXT`, `BM_CLICK`, ...) — the same approach as Rust GUI test
//! drivers like `forgewright`: no COM, no UIA, nothing that can
//! deadlock against the application's message loop. The screenshots
//! use `xcap`, which also works on Linux once the GTK backend exists.
//!
//! The tests themselves are gated per platform; this module currently
//! has a Windows implementation only.

use std::fs::OpenOptions;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "windows")]
pub use windows::*;

/// The cross-backend nested-tree scenario, shared by every backend's
/// UI test (portable, so it is available on all platforms).
pub mod scenario;

/// Serializes UI tests so that a plain `cargo test` can run them
/// alongside everything else: one UI test at a time, across test
/// threads and across processes (two simultaneous `cargo test` runs in
/// the same checkout).
///
/// The lock is held by a file lock, so the operating system releases
/// it even when a test panics or a process is killed — there is no
/// stale lock to clean up. Each UI test acquires it before starting
/// its application and drops it at the end.
pub struct UiTestLock {
    // Holding the file keeps the OS lock; the field type documents
    // that the guard is not Copy.
    _file: std::fs::File,
}

impl UiTestLock {
    /// Blocks until the UI test lock is free, then takes it.
    pub fn acquire() -> UiTestLock {
        static WAITING_LOGGED: AtomicBool = AtomicBool::new(false);

        let path = lock_path();
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .unwrap_or_else(|e| panic!("cannot open {}: {e}", path.display()));

        if file.try_lock().is_err() {
            // Only print once per test run, and only when we really
            // have to wait for another UI test.
            if !WAITING_LOGGED.swap(true, Ordering::SeqCst) {
                eprintln!("ui tests: waiting for the UI test lock ({})", path.display());
            }
            file.lock()
                .unwrap_or_else(|e| panic!("cannot lock {}: {e}", path.display()));
        }

        UiTestLock { _file: file }
    }
}

fn lock_path() -> PathBuf {
    // `cargo test` runs with the crate root as the working directory,
    // but be independent of it anyway.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("ui-test.lock")
}

#[cfg(test)]
mod tests {
    #[test]
    fn ui_test_lock_is_reentrant_across_handles() {
        // Two acquisitions in sequence (the same process, different
        // handles) must serialize: if this ever deadlocks, the file
        // lock does not work as the facility assumes.
        let a = super::UiTestLock::acquire();
        drop(a);
        let b = super::UiTestLock::acquire();
        drop(b);
    }
}
