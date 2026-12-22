//! date edit test for the GTK backend: the portable contracts —
//! today's initial value, one event per change, the range and
//! the none option (walk's `DateEdit`). User picks through the
//! calendar popover are a Windows-only stage limit (the same one
//! the other Linux tests record).

#![cfg(target_os = "linux")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, DateEdit, Label, MainWindow, Size96};

fn date(year: i16, month: i8, day: i8) -> jiff::civil::Date {
    jiff::civil::Date::new(year, month, day).expect("valid date")
}

#[test]
fn date_edit_value_range_and_none() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));

        let status = Label::new(&mw).expect("Label::new");
        status.set_text("none").expect("status.set_text");

        let edit = DateEdit::new(&mw).expect("DateEdit::new");
        // The GTK entry starts on today's date, like walk's
        // fresh Win32 control.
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
        // current value moves into the range with an event (GTK
        // cannot bound the calendar itself, so the portable half
        // enforces and clamps).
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

        // The window closes itself shortly after the loop
        // starts, so `run` returns without a step loop.
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });
        mw.run().expect("mw.run")
    });

    app.join().expect("application thread panicked");
}
