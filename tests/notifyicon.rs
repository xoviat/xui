//! NotifyIcon contracts, portable across backends: creation, the
//! deduplicating setters, the one-icon-per-window rule, and
//! disposal — no message loop needed (the shell calls are
//! synchronous). The tray callback path itself is Windows-only —
//! see `notifyicon_windows.rs`.
//!
//! macOS is excluded: AppKit requires widgets on the process main
//! thread and libtest runs tests on worker threads (the reason
//! `ui_macos.rs` is a custom harness — that one covers AppKit
//! end-to-end; the tray is a documented no-op there anyway).

#![cfg(not(target_os = "macos"))]

mod support;

use image::RgbaImage;
use support::UiTestLock;
use xui::{Icon, MainWindow, NotifyIcon};

#[test]
fn notify_icon_lifecycle() {
    let _lock = UiTestLock::acquire();

    // No run(): the setters talk to the shell (or the no-op
    // backend) directly, and the window is destroyed by the drop.
    let mw = MainWindow::new().expect("MainWindow::new");
    mw.set_title("xui notifyicon test").expect("set_title");

    // Create: hidden, no icon, no tool tip. Some sessions cannot
    // reach the shell at all (a job object with
    // JOB_OBJECT_UILIMIT_HANDLES makes NIM_ADD fail with
    // ERROR_INVALID_WINDOW_HANDLE — environmental, like a
    // Gtk-WARNING); the dispatch path is covered by the lib's
    // unit tests, which need no shell.
    let ni = match NotifyIcon::new(&mw) {
        Ok(ni) => ni,
        Err(error) => {
            eprintln!("note: tray unavailable in this session, skipping: {error}");
            return;
        }
    };
    assert!(!ni.visible(), "starts hidden");
    assert!(ni.icon().is_none(), "starts without an icon");
    assert!(ni.tool_tip().is_empty(), "starts without a tool tip");

    // Setters: values stick, and the setters are idempotent
    // (walk returns early when nothing changed).
    let icon = Icon::from_image(RgbaImage::new(16, 16));
    ni.set_icon(Some(&icon)).expect("set_icon");
    assert_eq!(
        ni.icon().as_ref().map(|icon| icon.size()),
        Some(icon.size())
    );
    ni.set_icon(Some(&icon)).expect("set_icon again");
    ni.set_tool_tip("a tip").expect("set_tool_tip");
    assert_eq!(ni.tool_tip(), "a tip");
    ni.set_tool_tip("a tip").expect("set_tool_tip again");
    ni.set_visible(true).expect("set_visible");
    assert!(ni.visible());
    ni.set_visible(true).expect("set_visible again");
    ni.set_icon(None).expect("clear the icon");

    // Balloons: the calls succeed (on Windows the shell shows
    // them; elsewhere they are no-ops).
    ni.show_message("t", "i").expect("show_message");
    ni.show_info("t", "i").expect("show_info");
    ni.show_warning("t", "i").expect("show_warning");
    ni.show_error("t", "i").expect("show_error");
    ni.show_custom("t", "i", Some(&icon)).expect("show_custom");

    // One icon per window (walk's single message slot).
    assert!(
        NotifyIcon::new(&mw).is_err(),
        "a second icon on the same window fails"
    );

    // The weak handle a handler would capture: alive now, gone
    // after dispose (the strong handles are dropped with it).
    let weak = ni.downgrade();
    assert!(weak.upgrade().is_some(), "weak handle upgrades");

    ni.dispose().expect("dispose");
    ni.dispose().expect("dispose is idempotent");
    drop(ni);
    assert!(
        weak.upgrade().is_none(),
        "weak handle is gone with the last strong handle"
    );
}
