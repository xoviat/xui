//! `raw-window-handle` interop — REVIEW's "good optional
//! integration": [`HasWindowHandle`]/[`HasDisplayHandle`] for
//! top-level windows only, where xui can honor the validity
//! contract. An opaque `GtkWidget` or a child `NativeId` is
//! deliberately *not* promised a portable raw handle.
//!
//! The window handle borrows the `MainWindow`/`Dialog`, which
//! keeps the portable side — and the native window behind it —
//! alive for that borrow: valid while the window lives, not
//! after `close` destroys the native window (the documented
//! boundary of the contract).
//!
//! Windows provides the real HWND and display. On Linux the
//! feature pulls in `gdk4-wayland`, so a Wayland session gets
//! real `wl_surface`/`wl_display` handles; on X11 (and on
//! macOS) the call reports [`HandleError::Unavailable`] — an
//! XID would need `gdk4-x11` and an AppKit view pointer an
//! Objective-C walk, neither of which this optional seam pulls
//! into the dependency tree.

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

use crate::core::Widget;
use crate::widgets::{Dialog, MainWindow};

/// The top-level window's raw handle, borrowed for the caller's
/// lifetime (see the module docs for the validity boundary).
fn window_handle(core: &crate::core::Core) -> Result<WindowHandle<'_>, HandleError> {
    #[cfg(target_os = "windows")]
    {
        use std::num::NonZeroIsize;

        let hwnd = NonZeroIsize::new(core.id).ok_or(HandleError::Unavailable)?;
        let raw = raw_window_handle::Win32WindowHandle::new(hwnd);
        // SAFETY: the handle borrows `core`, which the caller's
        // `&MainWindow`/`&Dialog` keeps alive — and with it the
        // native window the HWND belongs to.
        Ok(unsafe {
            WindowHandle::borrow_raw(raw_window_handle::RawWindowHandle::Win32(raw))
        })
    }
    #[cfg(target_os = "linux")]
    {
        use gdk4_wayland::prelude::*;
        use gtk4::prelude::*;

        // The window's GdkSurface, downcast to its Wayland
        // class — on X11 the downcast fails and the handle is
        // Unavailable (gdk4-x11 is deliberately not pulled in).
        let surface = crate::sys::widget(core.id)
            .ok()
            .and_then(|widget| widget.native())
            .and_then(|native| native.surface())
            .and_then(|surface| surface.downcast::<gdk4_wayland::WaylandSurface>().ok())
            .ok_or(HandleError::Unavailable)?;
        let wl_surface = surface.wl_surface_raw().ok_or(HandleError::Unavailable)?;
        let raw = raw_window_handle::WaylandWindowHandle::new(wl_surface);
        // SAFETY: the handle borrows `core`, kept alive by the
        // caller's `&MainWindow`/`&Dialog` — the surface lives
        // with that window.
        Ok(unsafe {
            WindowHandle::borrow_raw(raw_window_handle::RawWindowHandle::Wayland(raw))
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = core;
        Err(HandleError::Unavailable)
    }
}

/// The display backing the top-level window (no data needed on
/// Win32; unavailable elsewhere for the same reason as above).
fn display_handle<'a>() -> Result<DisplayHandle<'a>, HandleError> {
    #[cfg(target_os = "windows")]
    {
        let raw = raw_window_handle::WindowsDisplayHandle::new();
        Ok(unsafe {
            DisplayHandle::borrow_raw(raw_window_handle::RawDisplayHandle::Windows(raw))
        })
    }
    #[cfg(target_os = "linux")]
    {
        use gdk4_wayland::prelude::*;

        // The GDK display, downcast to its Wayland class (X11
        // sessions report Unavailable).
        let display = gtk4::gdk::Display::default()
            .ok_or(HandleError::Unavailable)?
            .downcast::<gdk4_wayland::WaylandDisplay>()
            .map_err(|_| HandleError::Unavailable)?;
        let wl_display = display.wl_display_raw().ok_or(HandleError::Unavailable)?;
        let raw = raw_window_handle::WaylandDisplayHandle::new(wl_display);
        Ok(unsafe {
            DisplayHandle::borrow_raw(raw_window_handle::RawDisplayHandle::Wayland(raw))
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Err(HandleError::Unavailable)
    }
}

impl HasWindowHandle for MainWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        window_handle(self.core())
    }
}

impl HasDisplayHandle for MainWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        display_handle()
    }
}

impl HasWindowHandle for Dialog {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        window_handle(self.core())
    }
}

impl HasDisplayHandle for Dialog {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        display_handle()
    }
}
