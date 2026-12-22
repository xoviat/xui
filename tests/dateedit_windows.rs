//! date edit test for the Windows backend: walk's `DateEdit`
//! contract on the `SysDateTimePick32` — value round-trips, one
//! event per change, the range, the none option, and the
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
use xui::{DateEdit, Label, MainWindow, Size96};

/// `DTM_SETSYSTEMTIME` — what the control answers and accepts
/// (the test drives the same message a user pick produces
/// internally, so the control emits `DTN_DATETIMECHANGE`).
const DTM_SETSYSTEMTIME: u32 = 4098;
/// `GDT_VALID` for `DTM_SETSYSTEMTIME`'s wparam.
const GDT_VALID: usize = 0;

fn date(year: i16, month: i8, day: i8) -> jiff::civil::Date {
    jiff::civil::Date::new(year, month, day).expect("valid date")
}

/// The `DTN_DATETIMECHANGE` a user pick delivers to the parent.
/// The control only notifies on interaction (a programmatic
/// `DTM_SETSYSTEMTIME` changes the value silently), so the test
/// delivers the notification itself — the way the combobox test
/// delivers `CBN_SELCHANGE` ("exactly what a dropdown pick
/// produces").
fn notify_date_change(parent: &support::Window, control: &support::Window) {
    let hdr = NMHDR {
        hwndFrom: HWND(control.handle() as _),
        idFrom: 0,
        code: DTN_DATETIMECHANGE,
    };
    parent.send(WM_NOTIFY, 0, &hdr as *const NMHDR as isize);
}

#[test]
fn date_edit_value_range_and_none() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));

        // The label doubles as the event probe: the handler
        // writes the value the portable side committed, which
        // the test thread reads back.
        let status = Label::new(&mw).expect("Label::new");
        status.set_text("none").expect("status.set_text");

        let edit = DateEdit::new(&mw).expect("DateEdit::new");
        // walk's fresh control shows today's date.
        let today = jiff::Timestamp::now()
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .date();
        assert_eq!(edit.date(), Some(today), "the fresh control shows today");

        let changes = Rc::new(Cell::new(0));
        {
            let status = status.clone();
            let watched = edit.clone();
            let count = changes.clone();
            edit.on_date_changed(move || {
                count.set(count.get() + 1);
                let text = match watched.date() {
                    Some(date) => format!("date {date}"),
                    None => "empty".to_string(),
                };
                let _ = status.set_text(&text);
            });
        }

        // One event per change, silence when nothing changes.
        let picked = date(2030, 6, 15);
        edit.set_date(picked).expect("set_date");
        assert_eq!(edit.date(), Some(picked), "the value round-trips");
        assert_eq!(changes.get(), 1, "one event for one change");
        edit.set_date(picked).expect("set_date again");
        assert_eq!(changes.get(), 1, "an unchanged set publishes nothing");

        // walk's SetRange: out-of-range sets are errors and the
        // current value moves into the range with an event.
        let min = date(2031, 1, 1);
        let max = date(2031, 12, 31);
        edit.set_range(min, max).expect("set_range");
        assert_eq!(edit.date(), Some(min), "the current date moved into the range");
        assert_eq!(changes.get(), 2, "the adjustment published");
        assert!(
            edit.set_date(date(2020, 1, 1)).is_err(),
            "a date before the range is an error"
        );
        assert_eq!(edit.date(), Some(min), "the refused date changed nothing");
        assert_eq!(changes.get(), 2, "the refusal published nothing");

        // walk's none option (NewDateEditWithNoneOption): a
        // plain edit refuses to clear, a none edit starts empty.
        let plain = DateEdit::new(&mw).expect("second DateEdit");
        assert!(plain.clear().is_err(), "a plain edit has no none option");
        let optional = DateEdit::with_none(&mw).expect("DateEdit::with_none");
        assert_eq!(optional.date(), None, "a none edit starts empty");
        optional.set_date(picked).expect("set_date");
        assert_eq!(optional.date(), Some(picked), "set fills it");
        optional.clear().expect("clear");
        assert_eq!(optional.date(), None, "clear empties it");

        mw.set_title("xui date edit test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui date edit test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let status = window.wait_for_child("STATIC", Duration::from_secs(5));

    // A user pick: the value arrives through the same
    // DTM_SETSYSTEMTIME the pick uses, and the notification
    // through notify_date_change. The window holds three pickers
    // (plain, range-bounded, none), so both steps go to all of
    // them — only the watched one writes the status. The range
    // from the portable checks still bounds it, so the pick
    // stays inside.
    let st = SYSTEMTIME {
        wYear: 2031,
        wMonth: 7,
        wDay: 8,
        ..Default::default()
    };
    let mut sent = 0;
    for child in window.children() {
        if child.class_name() == "SysDateTimePick32" {
            child.send(
                DTM_SETSYSTEMTIME,
                GDT_VALID,
                &st as *const SYSTEMTIME as isize,
            );
            notify_date_change(&window, &child);
            sent += 1;
        }
    }
    assert_eq!(sent, 3, "the window holds the three pickers");
    assert_eq!(status.text(), "date 2031-07-08", "the native change committed");

    window.close();
    app.join().expect("application thread panicked");
}
