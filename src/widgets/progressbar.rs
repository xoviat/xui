//! A progress bar, port of walk's `ProgressBar`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// A progress bar showing a value within a range.
#[derive(Clone)]
pub struct ProgressBar(pub(crate) Rc<Core>);

impl ProgressBar {
    /// Creates a progress bar as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<ProgressBar> {
        let core = create_child(Kind::ProgressBar, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(ProgressBar(core))
    }

    /// The lower bound of the range; 0 by default, as in walk.
    pub fn min_value(&self) -> i32 {
        sys::range(self.0.id).0
    }

    /// The upper bound of the range; 100 by default, as in walk.
    pub fn max_value(&self) -> i32 {
        sys::range(self.0.id).1
    }

    /// Sets both bounds of the range.
    pub fn set_range(&self, min: i32, max: i32) {
        sys::set_range(self.0.id, min, max);
    }

    /// The current value.
    pub fn value(&self) -> i32 {
        sys::value(self.0.id)
    }

    /// Sets the current value; the control clamps it to the range.
    pub fn set_value(&self, value: i32) {
        sys::set_value(self.0.id, value);
    }

    /// Whether the bar runs in walk's indeterminate mode — the
    /// self-animating marquee, where range and value do not
    /// apply.
    pub fn indeterminate(&self) -> bool {
        sys::indeterminate(self.0.id)
    }

    /// Switches between determinate progress and the
    /// indeterminate marquee (walk's `PBS_MARQUEE` + `Pulse`).
    /// Not implemented on macOS yet.
    pub fn set_indeterminate(&self, indeterminate: bool) -> Result<()> {
        sys::set_indeterminate(self.0.id, indeterminate)
    }
}

impl crate::core::sealed::Sealed for ProgressBar {}

impl Widget for ProgressBar {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
