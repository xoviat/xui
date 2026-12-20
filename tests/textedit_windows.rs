//! TextEdit test for the Windows backend: multiline text through
//! `EN_CHANGE`, the read-only style, the dialog-code answer that
//! keeps Enter in the edit, and the compact-height
//! height-for-width sizing (the dormant hfw branches of the layout
//! port).

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::WindowsAndMessaging::{DLGC_WANTALLKEYS, WM_GETDLGCODE};
use xui::{BoxLayout, Container, Label, LineEdit, MainWindow, Size96, TextEdit};

const TITLE: &str = "xui textedit test";

/// `ES_READONLY`, for the style check.
const ES_READONLY: u32 = 0x0800;

/// Virtual-key code for Enter (`VK_RETURN`).
const VK_RETURN: usize = 13;

/// Polls `condition` until it holds or two seconds pass: layout
/// after a text change arrives with the message loop.
fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while !condition() {
        if std::time::Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}

/// The window's bounds, read until two consecutive reads agree.
fn stable_bounds(window: &support::Window) -> (i32, i32, i32, i32) {
    let mut previous = window.screen_bounds();
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(10));
        let current = window.screen_bounds();
        if current == previous {
            return current;
        }
        previous = current;
    }
    previous
}

/// gh-14: line endings round-trip portably — `set_text("a\nb")`
/// reads back `"a\nb"` (the Win32 control stores CRLF internally),
/// and `append_text` joins with the portable newline.
#[test]
fn text_line_endings_round_trip() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let mw = MainWindow::new().expect("MainWindow::new");
    mw.set_size(Size96::new(320, 240));
    mw.set_layout(BoxLayout::vertical());

    let edit = TextEdit::new(&mw).expect("TextEdit::new");
    edit.set_text("a\nb").expect("set_text with bare LF");
    assert_eq!(
        edit.text(),
        "a\nb",
        "set_text must round-trip a bare LF through the Win32 CRLF store"
    );

    // CRLF input is the same text: the early-return must compare
    // normalised forms, not raw bytes.
    edit.set_text("a\r\nb").expect("set_text with CRLF");
    assert_eq!(edit.text(), "a\nb", "CRLF normalises to the same text");

    edit.set_text("seed").expect("set_text seed");
    edit.append_text("line").expect("append_text");
    assert_eq!(
        edit.text(),
        "seed\nline",
        "append_text must join with the portable newline"
    );
}

#[test]
fn textedit_events_readonly_and_compact_height() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(|| {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 420));
        mw.set_layout(BoxLayout::vertical());

        let label = Label::new(&mw).expect("Label::new");
        label.set_text("start").expect("label.set_text");

        let edit = TextEdit::new(&mw).expect("TextEdit::new");
        edit.set_text("seed").expect("edit.set_text");
        edit.on_text_changed({
            let label = label.clone();
            move || {
                let _ = label.set_text("typed");
            }
        });
        // The event drive happens here on the UI thread: a
        // multiline edit's WM_SETTEXT does not raise EN_CHANGE on
        // Windows (walk publishes from SetText for the same
        // reason), so the test thread cannot trigger it natively.
        edit.set_text("line1\r\nline2").expect("edit.set_text");

        // A separate read-only edit: the style check lives here
        // (notifications are asserted on the editable one above).
        let locked = TextEdit::new(&mw).expect("TextEdit::new");
        locked.set_text("locked").expect("locked.set_text");
        locked.set_read_only(true).expect("set_read_only");

        let compact = TextEdit::new(&mw).expect("TextEdit::new");
        compact.set_compact_height(true);
        compact.set_text("short").expect("compact.set_text");

        // Password mode round-trips through the native mask
        // (EM_SETPASSWORDCHAR / EM_GETPASSWORDCHAR).
        let secret = LineEdit::new(&mw).expect("LineEdit::new");
        secret.set_text("hunter2").expect("secret.set_text");
        assert!(!secret.password(), "a fresh edit is unmasked");
        secret.set_password(true).expect("set_password(true)");
        assert!(secret.password(), "masked after set_password(true)");
        secret.set_password(false).expect("set_password(false)");
        assert!(!secret.password(), "revealed after set_password(false)");

        mw.set_title(TITLE).expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title(TITLE, Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));

    let label = window.wait_for_child("STATIC", Duration::from_secs(5));
    let edit = window
        .find_child_with_text("EDIT", "line1\r\nline2")
        .expect("no text edit");

    // The fixture's programmatic change published exactly once.
    assert_eq!(label.text(), "typed", "text_changed handler missed");

    // The read-only style is on the native control.
    let locked = window
        .find_child_with_text("EDIT", "locked")
        .expect("no read-only edit");
    assert_ne!(
        locked.style() & ES_READONLY,
        0,
        "ES_READONLY not applied"
    );

    // walk's TextEdit.WndProc answers WM_GETDLGCODE: Enter belongs
    // to the multiline edit (it inserts a newline), so dialog
    // handling must not turn it into a default-button click.
    let code = edit.send(WM_GETDLGCODE, VK_RETURN, 0) as u32;
    assert_ne!(
        code & DLGC_WANTALLKEYS,
        0,
        "the edit does not want Enter (got {code:#x})"
    );

    // Compact height: the height follows the wrapped text. The
    // change re-measures through the hfw path, so the widget grows
    // once the long text wraps to more lines.
    let compact = window
        .find_child_with_text("EDIT", "short")
        .expect("no compact edit");
    let (_, _, _, short_height) = stable_bounds(&compact);
    let long_text = "word ".repeat(60);
    compact.set_text(long_text.trim_end());
    // A native set does not relayout (a multiline edit raises no
    // EN_CHANGE for WM_SETTEXT); a window resize runs a layout
    // pass, which re-measures through the hfw path.
    window.resize(322, 420);
    assert!(
        wait_until(|| stable_bounds(&compact).3 > short_height),
        "compact edit did not grow with the wrapped text: stayed at {short_height}"
    );

    // WM_CLOSE ends the message loop; the thread returns the exit
    // code that `run` produced.
    window.close();
    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 0);
}
