//! Widget types, port of walk's widget set. Two controls in this
//! first stage: `Label` and `PushButton`, plus the containers
//! `Composite` and `MainWindow`.

mod button;
mod composite;
mod label;
mod mainwindow;

pub use button::PushButton;
pub use composite::Composite;
pub use label::Label;
pub use mainwindow::MainWindow;

use std::rc::Rc;

use crate::core::{Core, Kind};
use crate::error::Result;
use crate::sys;

/// Creates a native child widget and wraps it in a [`Core`], the first
/// half of every widget constructor: `create -> Core::new -> register`
/// is done here, `Container::add_child` (which links it into the tree
/// and requests layout) by the constructor.
pub(crate) fn create_child(kind: Kind, parent: &Rc<Core>) -> Result<Rc<Core>> {
    let id = sys::create_widget(kind, Some(parent.id), "")?;
    let core = Core::new(id, kind, true);
    sys::register(id, &core);
    Ok(core)
}
