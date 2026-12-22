//! A time-of-day field, the spinner half of walk's `DateEdit`
//! split.
//!
//! walk has no separate time control: its `DateEdit` shows a time
//! when the Win32 format string contains `Hhms`, with the
//! up/down spinner only reachable through styles walk does not
//! expose. xui's `TimeEdit` is that configuration as a widget —
//! the Win32 `SysDateTimePick32` in time format with
//! `DTS_UPDOWN` (the `ShowUpDown` of the WinForms
//! `DateTimePicker`), hour/minute spin buttons on Linux and
//! `NSDatePicker` in time mode on macOS.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// A time field whose value is a time of day, port of walk's
/// time-mode `DateEdit`.
#[derive(Clone)]
pub struct TimeEdit(pub(crate) Rc<Core>);

/// The value every new time edit starts at — deterministic on
/// all three platforms (the native controls would disagree:
/// Win32 and `GtkCalendar` start at midnight, `NSDatePicker` at
/// the current time).
fn initial_time() -> jiff::civil::Time {
    jiff::civil::Time::default()
}

/// walk zeroes the fields its format does not show; xui's
/// equivalent is the seconds display (off by default).
fn truncate_seconds(time: jiff::civil::Time) -> jiff::civil::Time {
    jiff::civil::Time::new(time.hour(), time.minute(), 0, 0).expect("0 is a valid second")
}

impl TimeEdit {
    /// Creates a time edit as a child of `parent`, starting at
    /// midnight with the hours:minutes display.
    pub fn new(parent: &dyn Container) -> Result<TimeEdit> {
        let core = create_child(Kind::TimeEdit, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        let time = initial_time();
        sys::time_edit_set_show_seconds(core.id, false)?;
        sys::time_edit_set_time(core.id, time)?;
        core.time_value.set(time);
        Ok(TimeEdit(core))
    }

    /// The current time of day (walk's `Date` with only the
    /// time fields real).
    pub fn time(&self) -> jiff::civil::Time {
        self.0.time_value.get()
    }

    /// Sets the time of day: publishes [`time_changed`] when the
    /// time differs. With the seconds display off the seconds
    /// are dropped, as walk drops the fields its format hides.
    ///
    /// [`time_changed`]: TimeEdit::time_changed
    pub fn set_time(&self, time: jiff::civil::Time) -> Result<()> {
        let time = self.normalize(time);
        sys::time_edit_set_time(self.0.id, time)?;
        if self.0.time_value.get() != time {
            self.0.time_value.set(time);
            self.0.raise_time_changed();
        }
        Ok(())
    }

    /// Whether the seconds field is shown (walk shows it only
    /// for formats containing `s`). Off by default.
    pub fn show_seconds(&self) -> bool {
        self.0.time_show_seconds.get()
    }

    /// Shows or hides the seconds field: a presentation change
    /// that also zeroes the stored seconds when hiding them, as
    /// walk's `timeOfDayDisplayed` zeroes the fields its format
    /// hides.
    pub fn set_show_seconds(&self, show: bool) -> Result<()> {
        if self.0.time_show_seconds.get() == show {
            return Ok(());
        }
        sys::time_edit_set_show_seconds(self.0.id, show)?;
        self.0.time_show_seconds.set(show);
        if !show {
            let time = self.0.time_value.get();
            let normalized = truncate_seconds(time);
            if normalized != time {
                self.0.time_value.set(normalized);
                self.0.raise_time_changed();
            }
        }
        Ok(())
    }

    /// Published when the time changes — by the user or by
    /// [`set_time`](TimeEdit::set_time) (walk's `DateChanged`
    /// for the time-mode `DateEdit`).
    pub fn time_changed(&self) -> Event {
        self.0.time_changed.clone()
    }

    /// Convenience for [`TimeEdit::time_changed`].
    pub fn on_time_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.time_changed.attach(handler);
    }

    /// Commits a native change: called by the backends with the
    /// value the user picked.
    pub(crate) fn commit(&self, time: jiff::civil::Time) {
        let time = self.normalize(time);
        if self.0.time_value.get() == time {
            return;
        }
        self.0.time_value.set(time);
        self.0.raise_time_changed();
    }

    fn normalize(&self, time: jiff::civil::Time) -> jiff::civil::Time {
        if self.0.time_show_seconds.get() {
            time
        } else {
            truncate_seconds(time)
        }
    }
}

impl crate::core::sealed::Sealed for TimeEdit {}

impl Widget for TimeEdit {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
