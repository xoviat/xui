//! time edit test for the GTK backend: the portable contracts —
//! midnight start, one event per change, and the seconds display
//! walk's format string would drive. User picks through the
//! spinners are a Windows-only stage limit (the same one the
//! other Linux tests record).

#![cfg(target_os = "linux")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, Label, MainWindow, Size96, TimeEdit};

fn time(hour: i8, minute: i8, second: i8) -> jiff::civil::Time {
    jiff::civil::Time::new(hour, minute, second, 0).expect("valid time")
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
