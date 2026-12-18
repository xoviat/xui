//! Platform abstraction layer, following the approach proposed in
//! walk's `multiplatform.md`: one public API in the crate root, a
//! separate implementation per operating system. Portable code calls
//! the functions re-exported here; which module provides them is
//! decided by `cfg`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::core::Core;
use crate::geometry::Size;

/// Opaque native widget reference: `HWND` on Windows, `*mut GtkWidget`
/// on Linux. The portable layer only compares and stores it.
pub type NativeId = isize;

/// Size hints of a leaf widget, in native pixels.
#[derive(Clone, Copy, Debug, Default)]
pub struct Measure {
    /// Minimum size the widget can sensibly have.
    pub min: Size,
    /// Preferred (ideal) size.
    pub ideal: Size,
}

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub(crate) use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::*;

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
compile_error!("xui supports only Windows, Linux and macOS");

// ---------------------------------------------------------------------------
// Registry: native id -> widget core. Shared by all backends so that
// native callbacks (window procedures, GTK signals) can find the widget
// state. References are weak: the widget tree, owned top-down by parent
// handles, decides when a widget is dropped.
// ---------------------------------------------------------------------------

thread_local! {
    static REGISTRY: RefCell<HashMap<NativeId, Weak<Core>>> = RefCell::new(HashMap::new());
}

pub(crate) fn register(id: NativeId, core: &Rc<Core>) {
    REGISTRY.with(|registry| {
        registry.borrow_mut().insert(id, Rc::downgrade(core));
    });
}

pub(crate) fn unregister(id: NativeId) {
    // try_with: a Core can drop while the registry is already
    // tearing down (menu action closures keep widget handles alive
    // until their own thread locals die).
    let _ = REGISTRY.try_with(|registry| {
        registry.borrow_mut().remove(&id);
    });
}

pub(crate) fn lookup(id: NativeId) -> Option<Rc<Core>> {
    REGISTRY.with(|registry| registry.borrow().get(&id).and_then(Weak::upgrade))
}
