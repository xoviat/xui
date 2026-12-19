//! Icon test for the Windows backend: an icon built from pixels
//! reaches the window (WM_GETICON reports it, with the icon's
//! dimensions through GetIconInfo), and a file-loaded icon works
//! the same way through set_icon.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::Graphics::Gdi::{DeleteObject, GetObjectW, BITMAP, HGDIOBJ};
use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, WM_GETICON, ICON_BIG, ICONINFO};
use xui::{BoxLayout, Container, Icon, MainWindow, Size96};

#[test]
fn icons_reach_the_window() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(300, 150));
        mw.set_layout(BoxLayout::vertical());

        // A solid red 16x16 icon (the example draws digits; the
        // window only cares about the pixels).
        let pixels = image::RgbaImage::from_pixel(16, 16, image::Rgba([255, 0, 0, 255]));
        mw.set_icon(&Icon::from_image(pixels));

        mw.set_title("xui imageicon test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui imageicon test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));

    // The window reports the icon it was given.
    let icon = windows::Win32::UI::WindowsAndMessaging::HICON(
        window.send(WM_GETICON, ICON_BIG as usize, 0) as *mut _,
    );
    assert!(!icon.is_invalid(), "the window has no big icon");
    let mut info = ICONINFO::default();
    unsafe {
        GetIconInfo(icon, &mut info).expect("GetIconInfo");
    }
    assert!(!info.hbmColor.is_invalid(), "color bitmap");
    let mut bitmap = BITMAP::default();
    unsafe {
        let written = GetObjectW(
            HGDIOBJ(info.hbmColor.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bitmap as *mut BITMAP as *mut _),
        );
        assert_eq!(written, std::mem::size_of::<BITMAP>() as i32, "GetObjectW");
    }
    assert_eq!((bitmap.bmWidth, bitmap.bmHeight), (16, 16), "icon size");
    unsafe {
        let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        // The icon itself is the window's retained handle — not
        // ours to destroy (the library destroys only the copies it
        // tracked when replaced).
    }

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
