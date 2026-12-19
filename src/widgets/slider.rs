//! A slider (track bar), port of walk's `Slider`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// A slider with a value within a range.
#[derive(Clone)]
pub struct Slider(pub(crate) Rc<Core>);

impl Slider {
    /// Creates a horizontal slider, as walk's `NewSlider`.
    pub fn new(parent: &dyn Container) -> Result<Slider> {
        Self::with_orientation(parent, Orientation::Horizontal)
    }

    /// Creates a slider with the given orientation.
    pub fn with_orientation(parent: &dyn Container, orientation: Orientation) -> Result<Slider> {
        let core = create_child(Kind::Slider, parent.core(), orientation)?;
        parent.add_child(&core)?;
        Ok(Slider(core))
    }

    /// The lower bound of the range; 0 by default, as in walk.
    pub fn min_value(&self) -> i32 {
        sys::range(self.0.id).0
    }

    /// The upper bound of the range; 100 by default, as in walk.
    pub fn max_value(&self) -> i32 {
        sys::range(self.0.id).1
    }

    /// Sets both bounds of the range. Deliberately infallible: the
    /// native control applies the range as given.
    pub fn set_range(&self, min: i32, max: i32) {
        sys::set_range(self.0.id, min, max);
    }

    /// The current value.
    pub fn value(&self) -> i32 {
        sys::value(self.0.id)
    }

    /// Sets the current value (the control clamps it to the range)
    /// and publishes `value_changed`, as walk's `SetValue` does: the
    /// event fires exactly once, even when the value does not
    /// change — Win32 does not notify about programmatic moves, and
    /// the backend suppresses GTK's signal for them.
    pub fn set_value(&self, value: i32) {
        sys::set_value(self.0.id, value);
        self.0.raise_value_changed();
    }

    /// The event raised when the value changes — by the user or by
    /// [`set_value`](Slider::set_value).
    pub fn value_changed(&self) -> Event {
        self.0.value_changed.clone()
    }

    /// Convenience for [`Slider::value_changed`].
    pub fn on_value_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.value_changed.attach(handler);
    }
}

impl crate::core::sealed::Sealed for Slider {}

impl Widget for Slider {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
