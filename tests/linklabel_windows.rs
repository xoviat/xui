//! LinkLabel test for the Windows backend: the markup text round
//! trips through the SysLink control, the maximum width wraps the
//! measured height (walk's `LM_GETIDEALSIZE` path), and a click
//! arrives as `NM_CLICK` carrying the link's id and URL.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::Controls::{LITEM, NMLINK, NM_CLICK};
use xui::{
    BoxLayout, Container, Label, LinkLabel, MainWindow, Size, Size96, Widget,
};

const WALK_TEXT: &str = "I can contain multiple links like <a id=\"this\" href=\"https://golang.org\">this</a> or <a id=\"that\" href=\"https://github.com/lxn/walk\">that one</a>.";

/// The label's bounds, read until two consecutive reads agree and
/// are non-empty (the first frames can still be laying out).
fn stable_bounds(window: &support::Window) -> (i32, i32, i32, i32) {
    let mut previous = window.screen_bounds();
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(10));
        let current = window.screen_bounds();
        if current == previous && current.2 > 0 && current.3 > 0 {
            return current;
        }
        previous = current;
    }
    previous
}

#[test]
fn linklabel_markup_wrapping_and_activation() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(400, 300));
        mw.set_layout(BoxLayout::vertical());

        let status = Label::new(&mw).expect("Label::new");
        status.set_text("idle").expect("status.set_text");

        let label = LinkLabel::new(&mw).expect("LinkLabel::new");
        label.set_text(WALK_TEXT).expect("set_text");
        // walk's example cap — the label wraps at 100 wide.
        label.set_min_max_size(Size::default(), Size::new(100, 0));
        {
            let status = status.clone();
            let watched = label.clone();
            label.on_link_activated(move || {
                if let Some(link) = watched.current_link() {
                    let _ = status.set_text(&format!("{}:{}|{}", link.index, link.id, link.url));
                }
            });
        }

        mw.set_title("xui linklabel test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui linklabel test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let label = window.wait_for_child("SysLink", Duration::from_secs(5));
    let status = window.wait_for_child("STATIC", Duration::from_secs(5));

    // The markup text round-trips through the control (walk's
    // Text property).
    let text = label.text();
    assert!(text.contains("<a id=\"this\""), "markup lost: {text:?}");
    assert!(text.contains("golang.org"), "href lost: {text:?}");

    // The maximum width caps the width and the text wraps: the
    // label is at most 100 wide and much taller than one line.
    let (_, _, width, height) = stable_bounds(&label);
    assert!(width <= 100, "max width not honored: {width}");
    assert!(height > 30, "text did not wrap: {height}");

    // A click on the first link arrives as NM_CLICK; NMLINK
    // overlays the header, carrying index, id and URL.
    let mut notification = NMLINK {
        hdr: Default::default(),
        item: LITEM {
            iLink: 0,
            ..Default::default()
        },
    };
    notification.hdr.hwndFrom = windows::Win32::Foundation::HWND(label.handle() as _);
    notification.hdr.idFrom = label.handle() as _;
    notification.hdr.code = NM_CLICK;
    let id: Vec<u16> = "this".encode_utf16().chain(std::iter::once(0)).collect();
    let url: Vec<u16> = "https://golang.org"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    notification.item.szID[..id.len()].copy_from_slice(&id);
    notification.item.szUrl[..url.len()].copy_from_slice(&url);
    window.send(
        windows::Win32::UI::WindowsAndMessaging::WM_NOTIFY,
        0,
        &notification as *const NMLINK as isize,
    );
    assert_eq!(
        status.text(),
        "0:this|https://golang.org",
        "activation event"
    );

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
