//! The non-Windows stub: only the Windows backend exists so
//! far. Every operation reports [`Error::Unsupported`] instead
//! of pretending to work, so a test fails loudly rather than
//! asserting on nothing.

use crate::{Error, Rect, Result, Screenshot};

/// No native handle off Windows.
pub type Handle = ();

fn unsupported<T>(operation: &'static str) -> Result<T> {
    Err(Error::Unsupported(operation))
}

pub fn find_window(_pid: u32, _title: &str) -> Result<Option<Handle>> {
    unsupported("find_window")
}

pub fn window_title(_handle: Handle) -> Result<String> {
    unsupported("window_title")
}

pub fn child_by_text(_parent: Handle, _class: &str, _text: &str) -> Result<Option<Handle>> {
    unsupported("child_by_text")
}

pub fn client_size(_handle: Handle) -> Result<(i32, i32)> {
    unsupported("client_size")
}

pub fn click_at(_handle: Handle, _x: i32, _y: i32) -> Result<()> {
    unsupported("click_at")
}

pub fn type_text(_handle: Handle, _text: &str) -> Result<()> {
    unsupported("type_text")
}

pub fn child_text(_parent: Handle, _class: &str) -> Result<Option<String>> {
    unsupported("child_text")
}

pub fn tab_item(_handle: Handle, _text: &str) -> Result<(Handle, Rect)> {
    unsupported("tab_item")
}

pub fn close_window(_handle: Handle) -> Result<()> {
    unsupported("close_window")
}

pub fn screenshot(_handle: Handle) -> Result<Screenshot> {
    unsupported("screenshot")
}
