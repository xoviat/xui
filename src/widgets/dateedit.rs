//! A date field with a dropdown calendar, port of walk's
//! `DateEdit`.
//!
//! walk builds it from the Win32 `SysDateTimePick32` (its file is
//! `//go:build windows`); xui keeps that control on Windows, an
//! entry with a [`gtk4::Calendar`] popover on Linux and
//! `NSDatePicker` on macOS. walk decides whether the time fields
//! are real by sniffing its format string for `Hhms`
//! (`timeOfDayDisplayed`); xui splits the control in two instead
//! — this widget is date-only by construction, [`TimeEdit`] owns
//! the time of day.
//!
//! [`gtk4::Calendar`]: https://docs.rs/gtk4/latest/gtk4/struct.Calendar.html
//! [`TimeEdit`]: crate::widgets::TimeEdit

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::{Error, Result};
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child_with;

/// A date field whose value is a calendar date, port of walk's
/// `DateEdit`.
#[derive(Clone)]
pub struct DateEdit(pub(crate) Rc<Core>);

impl DateEdit {
    /// Creates a date edit as a child of `parent`, showing
    /// today's date (walk's `NewDateEdit`).
    pub fn new(parent: &dyn Container) -> Result<DateEdit> {
        Self::create(parent, false)
    }

    /// Creates a date edit that may show no date (walk's
    /// `NewDateEditWithNoneOption`, `DTS_SHOWNONE`): the value is
    /// [`None`](DateEdit::date) until a date is set.
    pub fn with_none(parent: &dyn Container) -> Result<DateEdit> {
        Self::create(parent, true)
    }

    fn create(parent: &dyn Container, none: bool) -> Result<DateEdit> {
        // The none option has to reach creation: the Win32
        // control fixes DTS_SHOWNONE when it is created (a later
        // style change is ignored — GDT_NONE would be refused).
        let title = if none { "none" } else { "" };
        let core = create_child_with(Kind::DateEdit, parent.core(), Orientation::Horizontal, title)?;
        parent.add_child(&core)?;
        if none {
            core.date_none.set(true);
            sys::date_edit_clear(core.id)?;
        }
        // The control's initial value (today, or none): read it
        // once so `date()` answers before any user interaction.
        core.date_value.set(sys::date_edit_date(core.id)?);
        Ok(DateEdit(core))
    }

    /// The current date (walk's `Date`): `None` when the edit
    /// shows no date — only reachable through [`with_none`].
    ///
    /// [`with_none`]: DateEdit::with_none
    pub fn date(&self) -> Option<jiff::civil::Date> {
        self.0.date_value.get()
    }

    /// Sets the date (walk's `SetDate`): a value outside the
    /// range is an error, and a differing date publishes
    /// [`date_changed`].
    ///
    /// [`date_changed`]: DateEdit::date_changed
    pub fn set_date(&self, date: jiff::civil::Date) -> Result<()> {
        if let Some(min) = self.0.date_min.get()
            && date < min
        {
            return Err(Error::Invalid(format!("date {date} before range start {min}")));
        }
        if let Some(max) = self.0.date_max.get()
            && date > max
        {
            return Err(Error::Invalid(format!("date {date} past range end {max}")));
        }
        sys::date_edit_set_date(self.0.id, date)?;
        if self.0.date_value.get() != Some(date) {
            self.0.date_value.set(Some(date));
            self.0.raise_date_changed();
        }
        Ok(())
    }

    /// Clears the date (walk's `SetDate` with a zero time): only
    /// a [`with_none`] edit can show no date — an error
    /// otherwise.
    ///
    /// [`with_none`]: DateEdit::with_none
    pub fn clear(&self) -> Result<()> {
        if !self.0.date_none.get() {
            return Err(Error::Invalid(
                "this date edit has no none option".into(),
            ));
        }
        sys::date_edit_clear(self.0.id)?;
        if self.0.date_value.get().is_some() {
            self.0.date_value.set(None);
            self.0.raise_date_changed();
        }
        Ok(())
    }

    /// The accepted range (walk's `Range`): `None` means
    /// unbounded on that side.
    pub fn range(&self) -> (Option<jiff::civil::Date>, Option<jiff::civil::Date>) {
        (self.0.date_min.get(), self.0.date_max.get())
    }

    /// Sets the accepted range (walk's `SetRange`): `min > max`
    /// is an error, and the current date is adjusted into the
    /// range — publishing [`date_changed`] for the adjustment,
    /// as walk does through the control.
    ///
    /// [`date_changed`]: DateEdit::date_changed
    pub fn set_range(&self, min: jiff::civil::Date, max: jiff::civil::Date) -> Result<()> {
        if min > max {
            return Err(Error::Invalid(format!("invalid range - min: {min}, max: {max}")));
        }
        self.0.date_min.set(Some(min));
        self.0.date_max.set(Some(max));
        sys::date_edit_set_range(self.0.id, Some(min), Some(max))?;
        if let Some(date) = self.0.date_value.get() {
            let clamped = if date < min {
                min
            } else if date > max {
                max
            } else {
                date
            };
            if clamped != date {
                self.set_date(clamped)?;
            }
        }
        Ok(())
    }

    /// Published when the date changes — by the user or by
    /// [`set_date`](DateEdit::set_date) /
    /// [`clear`](DateEdit::clear) (walk's `DateChanged`).
    pub fn date_changed(&self) -> Event {
        self.0.date_changed.clone()
    }

    /// Convenience for [`DateEdit::date_changed`].
    pub fn on_date_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.date_changed.attach(handler);
    }

    /// Commits a native change: called by the backends with the
    /// value the user picked. A pick outside the range is
    /// clamped — the Windows control enforces the range itself,
    /// `GtkCalendar` cannot — and the control is re-synced when
    /// clamping changed anything.
    pub(crate) fn commit(&self, date: Option<jiff::civil::Date>) {
        let clamped = self.clamp(date);
        if clamped != date
            && let Some(clamped) = clamped
        {
            let _ = sys::date_edit_set_date(self.0.id, clamped);
        }
        if self.0.date_value.get() == clamped {
            return;
        }
        self.0.date_value.set(clamped);
        self.0.raise_date_changed();
    }

    fn clamp(&self, date: Option<jiff::civil::Date>) -> Option<jiff::civil::Date> {
        let date = date?;
        let min = self.0.date_min.get();
        let max = self.0.date_max.get();
        if let Some(min) = min
            && date < min
        {
            return Some(min);
        }
        if let Some(max) = max
            && date > max
        {
            return Some(max);
        }
        Some(date)
    }
}

impl crate::core::sealed::Sealed for DateEdit {}

impl Widget for DateEdit {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
