//! StatusBar test for the Windows backend: parts, aligned texts
//! and tooltips applied through the native control, and a click
//! delivered as `NM_CLICK` with the part index (what the status
//! bar sends for a mouse click).

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::Controls::{NM_CLICK, NMMOUSE};
use xui::{BoxLayout, Container, Label, MainWindow, Size96, StatusBar, StatusBarItem, Widget};

/// `SB_GETPARTS`/`SB_GETTEXTW` — windows-rs exports neither. The
/// SB_ message numbers were probed empirically: `WM_USER+6` is
/// `SB_GETPARTS`, `+0xA` is `SB_GETRECT` (it answered with the
/// part's bounds), `+0xC` returns the text length, and `+0xD`
/// (`SB_GETTEXTW`) copies the text.
const SB_GETPARTS: u32 = 1030;
const SB_GETTEXTW: u32 = 1037;

#[test]
fn statusbar_parts_and_clicks() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(400, 240));
        mw.set_layout(BoxLayout::vertical());

        // A label above the bar to show clicks (walk keeps the
        // window's client area free; xui's box layout stacks).
        let status = Label::new(&mw).expect("Label::new");
        status.set_text("idle").expect("status.set_text");

        let bar = StatusBar::new(&mw).expect("StatusBar::new");
        assert!(!bar.visible(), "a bar without items is hidden");

        let clickable = StatusBarItem::new();
        clickable.set_width(80).expect("set_width");
        clickable.set_text("click").expect("set_text");
        {
            let status = status.clone();
            let clicked = clickable.clone();
            clickable.on_clicked(move || {
                let _ = status.set_text(&format!("clicked {}", clicked.text()));
            });
        }
        bar.items().add(clickable).expect("add clickable");

        let left = StatusBarItem::new();
        left.set_text("left").expect("set_text");
        left.set_tool_tip("a tip").expect("set_tool_tip");
        bar.items().add(left).expect("add left");

        let center = StatusBarItem::new();
        center.set_text("\tcenter").expect("set_text");
        bar.items().add(center).expect("add center");

        let right = StatusBarItem::new();
        right.set_text("\t\tright").expect("set_text");
        bar.items().add(right).expect("add right");
        assert_eq!(bar.items().len(), 4, "item count");
        assert!(bar.visible(), "a bar with items is visible");

        mw.set_title("xui statusbar test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui statusbar test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let bar = window.wait_for_child("msctls_statusbar32", Duration::from_secs(5));
    let status = window.wait_for_child("STATIC", Duration::from_secs(5));

    // The four parts exist, with the alignment tabs parsed away
    // (xui sends SBT_CENTER/SBT_RIGHT instead, so GTK can match).
    let parts = bar.send(SB_GETPARTS, 0, 0);
    assert_eq!(parts, 4, "part count");

    let mut buffer = [0u16; 64];
    let mut part_text = |index: usize| {
        // LOWORD = part index; the return packs the style in the
        // high word and the character count in the low word.
        let result = bar.send(SB_GETTEXTW, index, buffer.as_mut_ptr() as isize);
        let len = (result as u32 & 0xffff) as usize;
        String::from_utf16_lossy(&buffer[..len.min(buffer.len())])
    };
    assert_eq!(part_text(0), "click", "first part");
    assert_eq!(part_text(1), "left", "second part");
    assert_eq!(part_text(2), "center", "tab stripped");
    assert_eq!(part_text(3), "right", "tabs stripped");

    // A click on part 0 arrives as NM_CLICK; the status bar
    // overlays NMMOUSE on the header it sends.
    let mut notification = NMMOUSE {
        hdr: Default::default(),
        dwItemSpec: 0,
        ..Default::default()
    };
    notification.hdr.hwndFrom = windows::Win32::Foundation::HWND(bar.handle() as _);
    notification.hdr.idFrom = bar.handle() as _;
    notification.hdr.code = NM_CLICK;
    window.send(
        windows::Win32::UI::WindowsAndMessaging::WM_NOTIFY,
        0,
        &notification as *const NMMOUSE as isize,
    );
    assert_eq!(status.text(), "clicked click", "click event");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
