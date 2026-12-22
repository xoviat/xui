//! time edit test for the Windows backend: the time-mode
//! `SysDateTimePick32` (walk's DateEdit with a time format, the
//! WinForms `ShowUpDown` + `Format = Time`) — value round-trips,
//! the seconds display walk's format string would drive, and the
//! `DTN_DATETIMECHANGE` path a user change takes.

#![cfg(target_os = "windows")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::Foundation::{HWND, SYSTEMTIME};
use windows::Win32::UI::Controls::{DTN_DATETIMECHANGE, NMHDR};
use windows::Win32::UI::WindowsAndMessaging::WM_NOTIFY;
use xui::{Label, MainWindow, Size96, TimeEdit};

/// `DTM_SETSYSTEMTIME` — what the control answers and accepts
/// (the test drives the same message a user pick produces
/// internally, so the control emits `DTN_DATETIMECHANGE`).
const DTM_SETSYSTEMTIME: u32 = 4098;
/// `GDT_VALID` for `DTM_SETSYSTEMTIME`'s wparam.
const GDT_VALID: usize = 0;

fn time(hour: i8, minute: i8, second: i8) -> jiff::civil::Time {
    jiff::civil::Time::new(hour, minute, second, 0).expect("valid time")
}

/// The `DTN_DATETIMECHANGE` a user pick delivers to the parent
/// (the combobox test delivers `CBN_SELCHANGE` the same way).
/// The time control does notify on a programmatic set as well —
/// delivering it again is a no-op, because commit's equality
/// check sees the value already committed.
fn notify_time_change(parent: &support::Window, control: &support::Window) {
    let hdr = NMHDR {
        hwndFrom: HWND(control.handle() as _),
        idFrom: 0,
        code: DTN_DATETIMECHANGE,
    };
    parent.send(WM_NOTIFY, 0, &hdr as *const NMHDR as isize);
}

#[test]
fn time_edit_value_and_seconds_display() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));

        let status = Label::new(&mw).expect("Label::new");
        status.set_text("none").expect("status.set_text");

        let edit = TimeEdit::new(&mw).expect("TimeEdit::new");
        assert_eq!(edit.time(), jiff::civil::Time::default(), "starts at midnight");
        assert!(!edit.show_seconds(), "hours and minutes by default");

        let changes = Rc::new(Cell::new(0));
        {
            let status = status.clone();
            let watched = edit.clone();
            let count = changes.clone();
            edit.on_time_changed(move || {
                count.set(count.get() + 1);
                let _ = status.set_text(&format!("time {}", watched.time()));
            });
        }

        // One event per change, silence when nothing changes.
        let picked = time(13, 45, 0);
        edit.set_time(picked).expect("set_time");
        assert_eq!(edit.time(), picked, "the value round-trips");
        assert_eq!(changes.get(), 1, "one event for one change");
        edit.set_time(picked).expect("set_time again");
        assert_eq!(changes.get(), 1, "an unchanged set publishes nothing");

        // walk hides what its format does not show: with the
        // seconds display off the seconds never reach the value.
        let with_seconds = time(9, 8, 7);
        edit.set_time(with_seconds).expect("set_time");
        assert_eq!(edit.time(), time(9, 8, 0), "the seconds were dropped");
        edit.set_show_seconds(true).expect("show seconds");
        assert!(edit.show_seconds(), "the display changed");
        edit.set_time(with_seconds).expect("set_time with seconds");
        assert_eq!(edit.time(), with_seconds, "seconds are kept when shown");
        assert_eq!(changes.get(), 3, "each real change published");

        mw.set_title("xui time edit test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui time edit test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let status = window.wait_for_child("STATIC", Duration::from_secs(5));

    // A user pick: the value arrives through the same
    // DTM_SETSYSTEMTIME the pick uses, and the notification
    // through notify_time_change.
    let picker = window
        .find_child("SysDateTimePick32")
        .expect("the time picker control");
    let st = SYSTEMTIME {
        // The control validates the date fields even in time
        // mode — a zero date would be refused.
        wYear: 1601,
        wMonth: 1,
        wDay: 1,
        wHour: 22,
        wMinute: 5,
        wSecond: 6,
        ..Default::default()
    };
    picker.send(
        DTM_SETSYSTEMTIME,
        GDT_VALID,
        &st as *const SYSTEMTIME as isize,
    );
    notify_time_change(&window, &picker);
    assert_eq!(status.text(), "time 22:05:06", "the native change committed");

    window.close();
    app.join().expect("application thread panicked");
}
