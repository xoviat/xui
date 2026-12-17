//! xui: a cross-platform GUI library for Rust.
//!
//! xui is a port of [walk], the "Windows Application Library Kit" for
//! Go: native controls, its own layout engine, one public API with a
//! separate implementation per operating system (the approach of
//! walk's `multiplatform.md`).
//!
//! The API follows walk: widgets are cheap `Clone` handles, layouts
//! are box layouts with margins and spacing in 1/96 inch units, and
//! sizes passed to top-level windows are in 1/96 inch units while
//! widget geometry is in native pixels.
//!
//! ```no_run
//! use xui::{BoxLayout, Container, Label, MainWindow, PushButton};
//!
//! fn main() -> xui::Result<()> {
//!     let mw = MainWindow::new()?;
//!     mw.set_title("Hello")?;
//!     mw.set_layout(BoxLayout::vertical());
//!
//!     let label = Label::new(&mw)?;
//!     label.set_text("Hello, xui!")?;
//!
//!     let button = PushButton::new(&mw)?;
//!     button.set_text("Click me")?;
//!     let label = label.clone();
//!     button.on_clicked(move || {
//!         let _ = label.set_text("Clicked!");
//!     });
//!
//!     mw.run()?;
//!     Ok(())
//! }
//! ```
//!
//! [walk]: https://github.com/lpintes/walk

mod application;
mod core;
mod error;
mod event;
mod geometry;
mod layout;
mod sys;
mod widgets;

pub use application::Application;
pub use core::{Container, Widget};
pub use error::{Error, Result};
pub use event::Event;
pub use geometry::{
    int_from_96dpi, int_to_96dpi, margins_from_96dpi, size_from_96dpi, size_to_96dpi,
    Alignment1D, Alignment2D, Margins, Point, Rectangle, Size,
};
pub use layout::{BoxLayout, LayoutFlags, Orientation};
pub use widgets::{
    CheckBox, Composite, Label, LineEdit, MainWindow, ProgressBar, PushButton, Slider,
};
