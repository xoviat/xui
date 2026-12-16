//! Linux implementation of the platform layer.
//!
//! Stage 1: a stub with the full interface, so that the portable code
//! builds and the layout tests run on Linux from the start. The real
//! GTK 4 backend follows, following walk's `multiplatform.md`: same
//! public API, own layout engine, GTK only for measure/place/scale
//! and the event loop.

use super::{Measure, NativeId};
use crate::core::{Core, Kind};
use crate::error::{Error, Result};
use crate::geometry::{Rectangle, Size};

fn unsupported<T>() -> Result<T> {
    Err(Error::Unsupported("the GTK 4 backend is not implemented yet"))
}

pub(crate) fn create_widget(_kind: Kind, _parent: Option<NativeId>, _title: &str) -> Result<NativeId> {
    unsupported()
}

pub(crate) fn destroy(_id: NativeId) {}

pub(crate) fn show(_id: NativeId, _visible: bool) {}

pub(crate) fn set_enabled(_id: NativeId, _enabled: bool) {}

pub(crate) fn set_text(_id: NativeId, _text: &str) -> Result<()> {
    unsupported()
}

pub(crate) fn set_title(_id: NativeId, _title: &str) -> Result<()> {
    unsupported()
}

pub(crate) fn get_text(_id: NativeId) -> String {
    String::new()
}

pub(crate) fn set_bounds(_id: NativeId, _bounds: Rectangle) {}

pub(crate) fn set_size_pixels(_id: NativeId, _size: Size) {}

pub(crate) fn client_size(_id: NativeId) -> Size {
    Size::default()
}

pub(crate) fn dpi(_id: NativeId) -> u32 {
    // On Linux the toolkit works in logical pixels; walk's proposal
    // is DPI() == 96 there, which makes Pixel values equal the 1/96"
    // values.
    96
}

pub(crate) fn outer_size_from_client(_id: NativeId, client: Size) -> Size {
    client
}

pub(crate) fn measure(_core: &Core) -> Measure {
    Measure::default()
}

pub(crate) fn run_message_loop() -> Result<i32> {
    unsupported()
}

pub(crate) fn set_active_form(_id: NativeId) {}

pub(crate) fn focus_first_tabstop(_id: NativeId) {}
