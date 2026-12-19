//! The Windows-native extension: borrowed native access for
//! advanced Win32 integration (REVIEW #6), without a
//! `windows-rs` type in the public API — `NonZeroIsize` keeps
//! xui free of any particular `windows` crate generation, the
//! same reasoning as `raw-window-handle`.
//!
//! What lives here:
//! - [`hwnd`]: the widget's native HWND as a borrowed non-zero
//!   value;
//! - designed-but-later (per the review): a scoped raw-message
//!   or subclass hook with explicit lifetime rules, and
//!   Windows-specific operations that do not belong on the
//!   common [`Widget`] trait.
//!
//! The handle is valid while the widget's native window exists
//! — not after `close`/`destroy` tears the window down, the
//! same boundary documented for `raw-window-handle`. A widget
//! handle (`Rc`-based, kept alive by the caller) over a
//! destroyed window still reports its last id; callers holding
//! live windows never see that state.

use std::num::NonZeroIsize;

use crate::core::Widget;

/// The widget's native window handle (HWND) as a borrowed
/// non-zero `isize`.
///
/// `None` only for a zero id — no live xui widget has one. The
/// value is the raw HWND: pass it straight to Win32 calls
/// without a `windows-rs` type or generation crossing into
/// xui's API (REVIEW: NWG's public raw handles, without NWG's
/// handle model).
pub fn hwnd(widget: &impl Widget) -> Option<NonZeroIsize> {
    NonZeroIsize::new(widget.core().id)
}
