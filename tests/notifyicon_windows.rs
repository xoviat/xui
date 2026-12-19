//! NotifyIcon test for the Windows backend: the tray callback
//! arrives as the registered message on the owner window and
//! publishes the portable events — a fabricated delivery is the
//! real arrival path, exactly as the shell posts it (walk's
//! `notifyIconWndProc` switch).

#![cfg(target_os = "windows")]

mod support;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{MainWindow, NotifyIcon};

const WM_XUI_TRAY: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 2;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_RBUTTONDBLCLK: u32 = 0x0206;
const NIN_SELECT: u32 = 0x0400;
const NIN_KEYSELECT: u32 = 0x0401;
const NIN_BALLOONUSERCLICK: u32 = 0x0405;

// The handlers run on the app thread; these are the rendezvous
// for the test thread (never reset between runs — a second run of
// this test in the same process asserts the delta it caused).
static SHELL: AtomicBool = AtomicBool::new(true);
static ACTIVATED: AtomicU32 = AtomicU32::new(0);
static MESSAGE_CLICKED: AtomicU32 = AtomicU32::new(0);
static MOUSE_DOWN: AtomicU32 = AtomicU32::new(0);
static DOUBLE_CLICK: AtomicU32 = AtomicU32::new(0);

#[test]
fn tray_callbacks_publish_the_events() {
    let _lock = UiTestLock::acquire();

    let activated_before = ACTIVATED.load(Ordering::SeqCst);
    let message_before = MESSAGE_CLICKED.load(Ordering::SeqCst);
    let mouse_before = MOUSE_DOWN.load(Ordering::SeqCst);
    let double_before = DOUBLE_CLICK.load(Ordering::SeqCst);

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        // Registration needs the shell (see the portable test's
        // note); without it the routing test cannot run — but the
        // window still has to appear so the test thread can close
        // the loop either way.
        let ni = match NotifyIcon::new(&mw) {
            Ok(ni) => {
                ni.set_visible(true).expect("set_visible");
                ni.on_activated(|| {
                    ACTIVATED.fetch_add(1, Ordering::SeqCst);
                });
                ni.on_message_clicked(|| {
                    MESSAGE_CLICKED.fetch_add(1, Ordering::SeqCst);
                });
                ni.on_mouse_down(|_| {
                    MOUSE_DOWN.fetch_add(1, Ordering::SeqCst);
                });
                ni.on_mouse_double_click(|_| {
                    DOUBLE_CLICK.fetch_add(1, Ordering::SeqCst);
                });
                Some(ni)
            }
            Err(error) => {
                eprintln!("note: tray unavailable in this session, skipping: {error}");
                SHELL.store(false, Ordering::SeqCst);
                None
            }
        };

        mw.set_title("xui notifyicon win test").expect("set_title");
        mw.run().expect("mw.run");

        if let Some(ni) = ni {
            ni.dispose().expect("dispose");
        }
    });

    let window = support::Window::wait_for_title(
        "xui notifyicon win test",
        Duration::from_secs(5),
    );
    window.wait_visible(Duration::from_secs(5));
    if !SHELL.load(std::sync::atomic::Ordering::SeqCst) {
        window.close();
        app.join().expect("app thread");
        return;
    }

    // Left click and the keyboard selection (Windows+B, Enter)
    // both mean "activated" (walk's NIN_SELECT / NIN_KEYSELECT).
    window.send(WM_XUI_TRAY, 0, NIN_SELECT as isize);
    window.send(WM_XUI_TRAY, 0, NIN_KEYSELECT as isize);
    // A click on the balloon.
    window.send(WM_XUI_TRAY, 0, NIN_BALLOONUSERCLICK as isize);
    // Mouse events carry the cursor position via the accessor —
    // dispatched synchronously inside `send`.
    window.send(WM_XUI_TRAY, 0, WM_LBUTTONDOWN as isize);
    // A double click — but never WM_RBUTTONUP here: that would
    // open the real context menu and wait for input.
    window.send(WM_XUI_TRAY, 0, WM_RBUTTONDBLCLK as isize);

    assert_eq!(
        ACTIVATED.load(Ordering::SeqCst) - activated_before,
        2,
        "NIN_SELECT + NIN_KEYSELECT publish activated"
    );
    assert_eq!(
        MESSAGE_CLICKED.load(Ordering::SeqCst) - message_before,
        1,
        "the balloon click publishes message_clicked"
    );
    assert_eq!(
        MOUSE_DOWN.load(Ordering::SeqCst) - mouse_before,
        1,
        "the left button down publishes mouse_down"
    );
    assert_eq!(
        DOUBLE_CLICK.load(Ordering::SeqCst) - double_before,
        1,
        "a double click publishes mouse_double_click"
    );

    // Close the window so the loop ends.
    window.close();
    app.join().expect("app thread");

    // After dispose the tray routes nowhere: a further callback
    // must not reach the (already dropped) handlers.
    let after = ACTIVATED.load(Ordering::SeqCst);
    window.send(WM_XUI_TRAY, 0, NIN_SELECT as isize);
    assert_eq!(
        ACTIVATED.load(Ordering::SeqCst),
        after,
        "no events after dispose"
    );
}
