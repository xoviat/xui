//! GradientComposite — a composite whose background is a
//! two-color gradient, port of walk's `gradientcomposite.go`.
//!
//! walk renders a one-pixel strip of the gradient and sets it as
//! the widget's bitmap brush; xui renders the same mesh through
//! [`Background`](crate::Background) at a canonical size and the
//! backend stretches it — so the composite only owns the three
//! properties (vertical, color1, color2) and their change
//! events. walk's example binds them with the expression engine;
//! this port wires them by hand (the `databinding` example, which
//! would use `Bind`, is out of scope).

use std::cell::Cell;
use std::rc::Rc;

use crate::brush::{Background, GradientBrush, GradientStop};
use crate::color::Color;
use crate::core::{Container, Core, Widget};
use crate::error::Result;
use crate::event::Event;
use crate::widgets::Composite;

/// A composite with a linear gradient background (walk's
/// `GradientComposite`).
#[derive(Clone)]
pub struct GradientComposite {
    composite: Composite,
    vertical: Cell<bool>,
    color1: Cell<Color>,
    color2: Cell<Color>,
    vertical_changed: Event,
    color1_changed: Event,
    color2_changed: Event,
}

impl GradientComposite {
    /// Creates a gradient composite under `parent` (walk's
    /// `NewGradientComposite`). No gradient shows until a color
    /// changes from the default (both black, as walk's zero
    /// values).
    pub fn new(parent: &dyn Container) -> Result<GradientComposite> {
        Ok(GradientComposite {
            composite: Composite::new(parent)?,
            vertical: Cell::new(false),
            color1: Cell::new(Color::BLACK),
            color2: Cell::new(Color::BLACK),
            vertical_changed: Event::new(),
            color1_changed: Event::new(),
            color2_changed: Event::new(),
        })
    }

    /// Whether the gradient runs top-to-bottom (walk's
    /// `Vertical`).
    pub fn vertical(&self) -> bool {
        self.vertical.get()
    }

    /// Sets the orientation (walk's `SetVertical`).
    pub fn set_vertical(&self, vertical: bool) {
        if self.vertical.replace(vertical) == vertical {
            return;
        }
        self.update_background();
        self.vertical_changed.publish();
    }

    /// Published when the orientation changes (walk's
    /// `VerticalChanged`).
    pub fn on_vertical_changed<F: Fn() + 'static>(&self, handler: F) {
        self.vertical_changed.attach(handler);
    }

    /// The gradient's first color (walk's `Color1`).
    pub fn color1(&self) -> Color {
        self.color1.get()
    }

    /// Sets the first color (walk's `SetColor1`).
    pub fn set_color1(&self, color: Color) {
        if self.color1.replace(color) == color {
            return;
        }
        self.update_background();
        self.color1_changed.publish();
    }

    /// Published when the first color changes (walk's
    /// `Color1Changed`).
    pub fn on_color1_changed<F: Fn() + 'static>(&self, handler: F) {
        self.color1_changed.attach(handler);
    }

    /// The gradient's second color (walk's `Color2`).
    pub fn color2(&self) -> Color {
        self.color2.get()
    }

    /// Sets the second color (walk's `SetColor2`).
    pub fn set_color2(&self, color: Color) {
        if self.color2.replace(color) == color {
            return;
        }
        self.update_background();
        self.color2_changed.publish();
    }

    /// Published when the second color changes (walk's
    /// `Color2Changed`).
    pub fn on_color2_changed<F: Fn() + 'static>(&self, handler: F) {
        self.color2_changed.attach(handler);
    }

    /// walk's `updateBackground`: rebuild the gradient from the
    /// current values and set it as the background.
    fn update_background(&self) {
        let stops = [
            GradientStop {
                offset: 0.0,
                color: self.color1.get(),
            },
            GradientStop {
                offset: 1.0,
                color: self.color2.get(),
            },
        ];
        let brush = if self.vertical.get() {
            GradientBrush::vertical(&stops)
        } else {
            GradientBrush::horizontal(&stops)
        };
        // Two stops at 0 and 1 always build; a failure would mean
        // a bug in the stop construction — keep the old
        // background rather than panicking in a setter.
        if let Ok(brush) = brush {
            self.composite.set_background(Some(Background::Gradient(brush)));
        }
    }
}

impl crate::core::sealed::Sealed for GradientComposite {}

impl Widget for GradientComposite {
    fn core(&self) -> &Rc<Core> {
        self.composite.core()
    }
}

impl Container for GradientComposite {}
