//! A text field for numbers, port of walk's `NumberEdit`.
//!
//! walk builds it from a custom window class holding a
//! number-formatted line edit plus an up/down buddy (`increment`
//! steps of 1 by default); xui keeps the same shape on Windows
//! (wrapper with an edit and an up-down control, sys-internal) and
//! uses GTK's native spin button on Linux. The value and range
//! live portably on the core — walk keeps them on its
//! `numberLineEdit` — so `value()` never sees half-typed text:
//! native changes are committed through the same path walk uses
//! (parse or ignore).

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::{Error, Result};
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// A numeric text field with optional spinner buttons, port of
/// walk's `NumberEdit`.
#[derive(Clone)]
pub struct NumberEdit(pub(crate) Rc<Core>);

impl NumberEdit {
    /// Creates a number edit as a child of `parent`, starting at
    /// 0 with walk's initial range (`±f64::MAX`) and an increment
    /// of 1.
    pub fn new(parent: &dyn Container) -> Result<NumberEdit> {
        let core = create_child(Kind::NumberEdit, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(NumberEdit(core))
    }

    /// The current value (walk's `Value`): the last committed
    /// number, never a partial edit.
    pub fn value(&self) -> f64 {
        self.0.number_value.get()
    }

    /// Sets the value (walk's `SetValue`): out-of-range values are
    /// an error when a real range is set (min != max), as in
    /// walk; publishes [`value_changed`] when the value differs.
    ///
    /// [`value_changed`]: NumberEdit::value_changed
    pub fn set_value(&self, value: f64) -> Result<()> {
        let (min, max) = self.range();
        if min != max && !(min..=max).contains(&value) {
            return Err(Error::Invalid(format!(
                "value {value} out of range [{min}, {max}]"
            )));
        }
        let clamped = value.clamp(min, max);
        sys::number_set_value(self.0.id, clamped)?;
        if self.0.number_value.get() != clamped {
            self.0.number_value.set(clamped);
            self.0.raise_value_changed();
        }
        Ok(())
    }

    /// The accepted range (walk's `MinValue`/`MaxValue`).
    pub fn range(&self) -> (f64, f64) {
        (self.0.number_min.get(), self.0.number_max.get())
    }

    /// Sets the accepted range (walk's `SetRange`): `min > max` is
    /// an error, and the current value is adjusted into the range
    /// — publishing [`value_changed`] for the adjustment, as walk
    /// does through `setValue`.
    ///
    /// [`value_changed`]: NumberEdit::value_changed
    pub fn set_range(&self, min: f64, max: f64) -> Result<()> {
        if min > max {
            return Err(Error::Invalid(format!(
                "invalid range - min: {min}, max: {max}"
            )));
        }
        self.0.number_min.set(min);
        self.0.number_max.set(max);
        sys::number_set_range(self.0.id, min, max)?;
        let value = self.0.number_value.get();
        if value < min || value > max {
            let adjusted = value.clamp(min, max);
            sys::number_set_value(self.0.id, adjusted)?;
            if self.0.number_value.get() != adjusted {
                self.0.number_value.set(adjusted);
                self.0.raise_value_changed();
            }
        }
        Ok(())
    }

    /// The step the spinner buttons apply (walk's `Increment`,
    /// 1 by default).
    pub fn increment(&self) -> f64 {
        self.0.number_increment.get()
    }

    /// Sets the spinner step (walk's `SetIncrement`).
    pub fn set_increment(&self, increment: f64) {
        self.0.number_increment.set(increment);
        let _ = sys::number_set_increment(self.0.id, increment);
    }

    /// Published when the value changes — by the user or by
    /// [`set_value`](NumberEdit::set_value) (walk's
    /// `ValueChanged`).
    pub fn value_changed(&self) -> Event {
        self.0.value_changed.clone()
    }

    /// Convenience for [`NumberEdit::value_changed`].
    pub fn on_value_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.value_changed.attach(handler);
    }

    /// Commits a native text change: called by the backends with
    /// the parsed number — invalid input (a half-typed "-") is
    /// ignored, as walk's edit refuses to commit it. (Only the
    /// live backends call it; macOS gates NumberEdit.)
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn commit(&self, value: f64) {
        if self.0.number_value.get() == value {
            return;
        }
        self.0.number_value.set(value);
        self.0.raise_value_changed();
    }
}

impl crate::core::sealed::Sealed for NumberEdit {}

impl Widget for NumberEdit {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
