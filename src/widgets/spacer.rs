//! Zero-size filler widgets, port of walk's `HSpacer`/`VSpacer`.
//!
//! A spacer contributes no content, only flags: greedy along its
//! own axis (and shrinkable/growable across it), so boxes and grid
//! cells stretch around it — walk's `NewHSpacer`/`NewVSpacer`
//! flag sets, carried by the creation orientation. walk's fixed
//! variants (`HSpacerFixed`/`VSpacerFixed`) come with the features
//! that need them.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::layout::Orientation;
use crate::widgets::create_child;

/// A horizontal filler (walk's `NewHSpacer`): greedy horizontally,
/// zero-sized.
#[derive(Clone)]
pub struct HSpacer(pub(crate) Rc<Core>);

impl HSpacer {
    /// Creates a horizontal spacer as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<HSpacer> {
        let core = create_child(Kind::Spacer, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(HSpacer(core))
    }
}

impl crate::core::sealed::Sealed for HSpacer {}

impl Widget for HSpacer {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

/// A vertical filler (walk's `NewVSpacer`): greedy vertically,
/// zero-sized.
#[derive(Clone)]
pub struct VSpacer(pub(crate) Rc<Core>);

impl VSpacer {
    /// Creates a vertical spacer as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<VSpacer> {
        let core = create_child(Kind::Spacer, parent.core(), Orientation::Vertical)?;
        parent.add_child(&core)?;
        Ok(VSpacer(core))
    }
}

impl crate::core::sealed::Sealed for VSpacer {}

impl Widget for VSpacer {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
