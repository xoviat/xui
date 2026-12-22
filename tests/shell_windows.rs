//! shell test for the Windows backend: the Recycle Bin move is
//! real (the file must be gone) and ShellOpen's no-UI flag
//! returns errors instead of prompting.

#![cfg(target_os = "windows")]

mod support;

use std::fs;
use std::thread;

use support::UiTestLock;
use xui::{move_to_recycle_bin, shell_open, shell_open_in, MainWindow, Size96};

fn temp_file(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("xui-shell-{name}-{}", std::process::id()));
    fs::write(&path, b"recycle me").expect("write temp file");
    path
}

#[test]
fn recycle_bin_and_shell_open() {
    // An empty list moves nothing and is not an error (walk's
    // early return).
    move_to_recycle_bin::<std::path::PathBuf>(&[]).expect("empty move");

    let path = temp_file("bin");
    assert!(path.exists(), "the temp file was written");
    move_to_recycle_bin(std::slice::from_ref(&path)).expect("move_to_recycle_bin");
    assert!(!path.exists(), "the file went to the Recycle Bin");

    // SEE_MASK_FLAG_NO_UI: a missing target comes back as an
    // error — no dialog can hang the test.
    let missing = std::env::temp_dir().join(format!("xui-shell-missing-{}", std::process::id()));
    let _ = fs::remove_file(&missing);
    assert!(
        shell_open(&missing).is_err(),
        "a missing target must error instead of prompting"
    );
}

#[test]
fn shell_open_in_owns_the_shell_dialogs() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 200));
        let missing = std::env::temp_dir().join(format!("xui-shell-owned-{}", std::process::id()));
        let _ = fs::remove_file(&missing);
        assert!(
            shell_open_in(&mw, &missing).is_err(),
            "the owner-taking variant reports the same error"
        );
    });
    app.join().expect("application thread panicked");
}
