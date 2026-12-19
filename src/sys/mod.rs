//! Platform abstraction layer, following the approach proposed in
//! walk's `multiplatform.md`: one public API in the crate root, a
//! separate implementation per operating system. Portable code calls
//! the functions re-exported here; which module provides them is
//! decided by `cfg`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::core::Core;
use crate::geometry::{HAlign, Size};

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

/// One table column as the backends apply it (built portably from
/// the public column).
// The live backends read these fields; macOS gates TableView, so
// the read-never lint is suppressed there rather than the type
// splitting per platform.
#[cfg_attr(target_os = "macos", allow(dead_code))]
#[derive(Clone, Debug)]
pub struct TableColumnSpec {
    pub title: String,
    pub width96: i32,
    pub halign: HAlign,
}

/// Everything a table view shows, as one trip across the seam
/// (walk rebuilds too — its SetModel/column updates land together
/// here).
// The live backends read these fields; macOS gates TableView, so
// the read-never lint is suppressed there rather than the type
// splitting per platform.
#[cfg_attr(target_os = "macos", allow(dead_code))]
#[derive(Debug)]
pub struct TableContentSpec {
    /// Empty with `skip_columns`: leave the native columns alone
    /// (row refresh — walk's SetModel does not touch them).
    pub columns: Vec<TableColumnSpec>,
    /// The widget's full column count — the store's shape even when
    /// `columns` is empty (a refresh must not resize it to zero).
    /// Read by the backends that keep a store (GTK); the others
    /// drive native columns directly (same type-wide pattern as
    /// `StatusItemSpec`'s gated reads).
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    pub column_count: usize,
    pub check_boxes: bool,
    pub multi_selection: bool,
    pub columns_orderable: bool,
    /// Display strings per row, already formatted by the model.
    pub rows: Vec<Vec<String>>,
    pub skip_columns: bool,
}

/// One status bar item as the backends apply it (built portably
/// from the item state, with the alignment tabs already parsed).
///
/// The live backends read these fields; macOS gates StatusBar, so
/// the read-never lint is suppressed there rather than the type
/// splitting per platform.
#[cfg_attr(target_os = "macos", allow(dead_code))]
#[derive(Clone, Debug)]
pub struct StatusItemSpec {
    /// The text without alignment tabs.
    pub text: String,
    /// The tool tip text (empty for none).
    pub tool_tip: String,
    /// The width in 1/96 inch units (a single item stretches
    /// instead, as walk's parts do).
    pub width96: i32,
    /// The horizontal alignment in the part.
    pub halign: HAlign,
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

// The browser backend modules: separate files so hosting
// WebView2/WebKit never grows the main backend files (REVIEW:
// split large implementation files at subsystem boundaries).
#[cfg(all(target_os = "windows", feature = "webview"))]
mod webview_windows;
#[cfg(all(target_os = "linux", feature = "webview"))]
mod webview_linux;
#[cfg(all(target_os = "macos", feature = "webview"))]
mod webview_macos;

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
    // try_with: signal closures can run while the registry is
    // already tearing down (GTK emits selection changes while
    // rows are destroyed with their widgets).
    REGISTRY
        .try_with(|registry| registry.borrow().get(&id).and_then(Weak::upgrade))
        .unwrap_or(None)
}

/// Texts posted from any thread for a control, drained on the UI
/// thread — walk's `LogView` design (a channel plus a window
/// message), keyed by native id here so the wake needs no closure
/// and widget handles stay `Rc`-only.
/// The posted-text queue: generation-tagged lines per control.
type PostedTextQueue = HashMap<NativeId, Vec<(u32, String)>>;

static POSTED_TEXT: std::sync::OnceLock<std::sync::Mutex<PostedTextQueue>> =
    std::sync::OnceLock::new();

/// Queues `text` for `id` from any thread and must be followed by
/// [`post_wake`]. `generation` is the target's generation: text
/// queued for a dead window can never land in a new window that
/// reuses the id.
pub(crate) fn queue_posted_text(id: NativeId, generation: u32, text: &str) {
    let queue = POSTED_TEXT.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(mut queue) = queue.lock() {
        queue.entry(id).or_default().push((generation, text.to_string()));
    }
}

/// Takes the text queued for `id` in `generation`; anything
/// queued for another generation (a dead window's) is dropped —
/// it can never be delivered. Called by the backends' wakeup on
/// the UI thread after its generation check.
pub(crate) fn take_posted_text(id: NativeId, generation: u32) -> Vec<String> {
    let Some(queue) = POSTED_TEXT.get() else {
        return Vec::new();
    };
    queue
        .lock()
        .ok()
        .and_then(|mut queue| queue.remove(&id))
        .map(|entries| {
            entries
                .into_iter()
                .filter_map(|(entry_generation, text)| {
                    (entry_generation == generation).then_some(text)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The window with this id is gone: drop everything queued for
/// it (REVIEW: removal paths for id-keyed maps).
pub(crate) fn forget_posted_text(id: NativeId) {
    if let Some(queue) = POSTED_TEXT.get() {
        let _ = queue.lock().map(|mut queue| queue.remove(&id));
    }
}

// The backends provide `post_wake(id, generation)` — the platform wakeup that
// drains the queue on the UI thread, the message walk's
// `TEM_APPENDTEXT` replaces in its `LogView` (re-exported through
// the `cfg`-gated `use`s above, like every seam function).

/// The portable accelerator convention — Win32's, which walk and
/// xui take as the portable rule: `&&` is a literal `&` and a
/// single `&` marks the following character as the mnemonic.
/// Windows renders that natively; GTK stores mnemonics with `_`
/// instead, so mnemonic-capable widgets translate at set time
/// (`&No` → `_No`, `Save &&As` → `Save &As`).
#[cfg(target_os = "linux")]
pub(crate) fn mnemonic_for_gtk(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('&') => out.push('&'),
            Some(next) => {
                out.push('_');
                out.push(next);
            }
            None => {}
        }
    }
    out
}

/// The portable accelerator convention for texts without mnemonic
/// rendering — GTK entries and text views — and for macOS, which
/// has no accelerator marks at all: `&&` → `&`, `&X` → `X`.
/// Reads return the native text, so a text containing `&` reads
/// back translated on these backends (texts without `&` — every
/// line edit in practice — round-trip unchanged).
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn without_accelerators(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        if let Some(next) = chars.next() {
            out.push(next);
        }
    }
    out
}

// The conversions are per-platform (Windows renders the portable
// convention natively), so the tests run with them.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use super::mnemonic_for_gtk;
    use super::without_accelerators;

    #[cfg(target_os = "linux")]
    #[test]
    fn gtk_mnemonics_follow_the_portable_ampersand_rules() {
        assert_eq!(mnemonic_for_gtk("&No"), "_No");
        assert_eq!(mnemonic_for_gtk("Save &&As..."), "Save &As...");
        assert_eq!(mnemonic_for_gtk("plain"), "plain");
        // A trailing '&' marks nothing.
        assert_eq!(mnemonic_for_gtk("odd&"), "odd");
    }

    #[test]
    fn posted_text_is_generation_scoped() {
        use super::{forget_posted_text, queue_posted_text, take_posted_text};
        queue_posted_text(4242, 1, "for the old window");
        assert_eq!(
            take_posted_text(4242, 1),
            vec!["for the old window".to_string()]
        );

        // Text queued for a dead window's generation is dropped
        // when the reused id drains under its own generation.
        queue_posted_text(4243, 1, "stale");
        queue_posted_text(4243, 2, "fresh");
        assert_eq!(take_posted_text(4243, 2), vec!["fresh".to_string()]);
        assert!(take_posted_text(4243, 1).is_empty(), "stale text is gone");

        // The window died before its wake: forget clears it.
        queue_posted_text(4244, 3, "queued");
        forget_posted_text(4244);
        assert!(take_posted_text(4244, 3).is_empty());
    }

    #[test]
    fn accelerators_are_stripped_where_they_cannot_render() {
        assert_eq!(without_accelerators("&No"), "No");
        assert_eq!(without_accelerators("Save &&As..."), "Save &As...");
        assert_eq!(without_accelerators("file_name.txt"), "file_name.txt");
        assert_eq!(without_accelerators("trailing&"), "trailing");
    }
}
