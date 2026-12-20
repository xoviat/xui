//! Drives the compiled `drive_me` example with `xui-test`:
//! launch, find the window by title, screenshot with
//! `PrintWindow`, click a button and a tab, type into an edit,
//! read it back, and close through the title bar's ✕. The
//! backend is Windows-only for now, so the whole file is.

#![cfg(windows)]

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use xui_test::{launch, Screenshot};

/// The workspace root — the manifest of `..`.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xui-test has a parent")
        .to_path_buf()
}

/// Build the binary under test and return its path.
fn build_drive_me() -> PathBuf {
    let root = workspace_root();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let status = Command::new(cargo)
        .current_dir(&root)
        .args(["build", "-p", "xui-test", "--example", "drive_me"])
        .status()
        .expect("cargo build -p xui-test --example drive_me");
    assert!(status.success(), "the drive_me example must build");
    root.join("target/debug/examples/drive_me.exe")
}

/// Distinct colors over a coarse sample of the screenshot — a
/// painted window has several, a blank surface has one.
fn distinct_colors(screenshot: &Screenshot) -> usize {
    let (width, height) = screenshot.dimensions();
    let mut seen = HashSet::new();
    let step = 4.max(width / 160);
    let mut y = 0;
    while y < height {
        let mut x = 0;
        while x < width {
            seen.insert(screenshot.pixel(x, y));
            x += step;
        }
        y += step;
    }
    seen.len()
}

#[test]
fn drive_a_compiled_gui_end_to_end() {
    let exe = build_drive_me();
    let mut gui = launch(&exe).expect("launch drive_me");

    // Locate the window this process owns, by exact title.
    let window = gui
        .wait_for_window("xui-test drive me", Duration::from_secs(15))
        .expect("the window appears");

    // Screenshot: real pixels through PrintWindow.
    let before = window.screenshot().expect("first screenshot");
    let (width, height) = before.dimensions();
    assert!(width > 100 && height > 100, "got {width}x{height}");
    assert!(
        distinct_colors(&before) >= 3,
        "the window paints content, not a blank surface"
    );
    let _ = before.save_png(workspace_root().join("target/ui-test/drive-before.png"));

    // Click the push button: its label changes, so pixels change.
    window.click_button("Click me").expect("click the button");
    std::thread::sleep(Duration::from_millis(300));
    let after_click = window.screenshot().expect("second screenshot");
    assert_ne!(
        before.as_rgba(),
        after_click.as_rgba(),
        "the click changed the UI"
    );

    // Switch to the second tab.
    window.click_tab("Second").expect("click the tab");
    std::thread::sleep(Duration::from_millis(300));
    let after_tab = window.screenshot().expect("third screenshot");
    assert_ne!(
        after_click.as_rgba(),
        after_tab.as_rgba(),
        "the tab switch changed the UI"
    );

    // Focus the edit on that page and type into it.
    window.click_edit("").expect("focus the edit");
    window
        .type_text("typed by xui-test")
        .expect("type into the edit");
    std::thread::sleep(Duration::from_millis(300));
    let text = window.child_text("EDIT").expect("read the edit back");
    assert_eq!(text, "typed by xui-test");

    // Close with the title bar's ✕; the process must exit.
    window.close().expect("click the ✕");
    let status = gui.wait_for_exit(Duration::from_secs(10)).expect("exit");
    assert!(status.success(), "drive_me exits cleanly: {status}");
}
