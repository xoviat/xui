//! The settings seam, ported from walk's `Settings` interface
//! (application.go) — as a trait instead of walk's interface with
//! a single INI implementation.
//!
//! walk's `Settings` interface ships with `IniFileSettings` and an
//! application-global installer; xui keeps the *interface* as a
//! `SettingsStore` trait so the library carries no file-format or
//! location policy — a store can be an INI file (the settings
//! example implements walk's exact format on top of this trait), a
//! registry, JSON, or memory in tests. The application installs
//! one with [`set_settings`] and the persistence hooks in
//! `MainWindow::run` and the table view read it through
//! [`current`] — walk's `App().Settings()`.
//!
//! Keys are widget names (walk joins the parent chain into a
//! path; the example's names are unique).

use std::path::PathBuf;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crate::error::{Error, Result};

/// Where settings persist, ported from walk's `Settings`
/// interface (minus `Timestamp`, which walk's hooks never read).
///
/// `put` returns `Result` because backends may reject keys or
/// values they cannot represent — walk's INI store refuses `|=`
/// in keys and line breaks in values; an in-memory store accepts
/// everything. [`load`]/[`save`] are the file-shaped lifecycle
/// (walk's `Load`/`Save`): hydrate before the UI runs, flush when
/// it is done; stores that write through need neither.
pub trait SettingsStore {
    /// The stored value for `key` (walk's `Get`).
    fn get(&self, key: &str) -> Option<String>;

    /// Stores `key` without an expiry (walk's `Put`).
    fn put(&self, key: &str, value: &str) -> Result<()>;

    /// Stores `key` with a timestamp so it can expire after
    /// [`expire_duration`](SettingsStore::expire_duration) without
    /// use (walk's `PutExpiring`).
    fn put_expiring(&self, key: &str, value: &str) -> Result<()>;

    /// Removes `key` (walk's `Remove`).
    fn remove(&self, key: &str);

    /// How long expiring records survive without use (walk's
    /// `ExpireDuration`); zero means never.
    fn expire_duration(&self) -> Duration;

    /// Sets the expiry window (walk's `SetExpireDuration`).
    fn set_expire_duration(&self, duration: Duration);

    /// Hydrates the store (walk's `Load`); a missing source is not
    /// an error.
    fn load(&self) -> Result<()>;

    /// Persists the store, dropping expired records (walk's
    /// `Save`).
    fn save(&self) -> Result<()>;
}

/// The per-user application data directory, walk's `AppDataPath`
/// without the shell APIs: `%APPDATA%` on Windows,
/// `$XDG_CONFIG_HOME` (else `~/.config`) on Linux, and
/// `~/Library/Application Support` on macOS. Path resolution, not
/// a format choice — stores decide what to keep there.
pub fn app_data_dir() -> Result<PathBuf> {
    if cfg!(target_os = "windows") {
        if let Some(path) = std::env::var_os("APPDATA") {
            return Ok(PathBuf::from(path));
        }
    } else if cfg!(target_os = "macos") {
        if let Some(home) = std::env::var_os("HOME") {
            return Ok(PathBuf::from(home)
                .join("Library")
                .join("Application Support"));
        }
    } else if let Some(path) = std::env::var_os("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(path));
    } else if let Some(home) = std::env::var_os("HOME") {
        return Ok(PathBuf::from(home).join(".config"));
    }
    Err(Error::Invalid(
        "no application data directory in the environment".into(),
    ))
}

/// The window's saved geometry: `x y w h` (outer, native pixels),
/// walk's `WINDOWPLACEMENT` reduced to position and size — show
/// state and maximized geometry are v1 gaps, and `x y` is `-1`
/// where the platform cannot report a position (GTK4/wayland).
pub(crate) fn window_state_string(core: &crate::core::Core) -> String {
    // Live frame while the window exists; after the loop the
    // core's last-known frame stands in (walk reads its placement
    // in close(), before dispose).
    let (x, y, width, height) = match crate::sys::window_frame(core.id) {
        Some(frame) => (frame.x, frame.y, frame.width, frame.height),
        None => {
            let frame = core.geometry.borrow().window_frame;
            (frame.x, frame.y, frame.width, frame.height)
        }
    };
    format!("{x} {y} {width} {height}")
}

/// Applies a saved [`window_state_string`] — walk's
/// `FormBase.RestoreState` setting the placement.
pub(crate) fn apply_window_state(core: &crate::core::Core, state: &str) {
    let numbers: Option<Vec<i32>> = state
        .split_whitespace()
        .map(|part| part.parse::<i32>().ok())
        .collect();
    let Some([x, y, width, height]) = numbers.as_deref() else {
        return;
    };
    if *width > 0 && *height > 0 {
        // walk clamps the restored size up to the window's
        // minimum (FormBase.RestoreState). The borrow is scoped to
        // the read: set_window_outer_size synchronously re-enters
        // layout through WM_WINDOWPOSCHANGED, which mutably
        // borrows the geometry.
        let (min_width, min_height) = {
            let geometry = core.geometry.borrow();
            (geometry.min_size.width, geometry.min_size.height)
        };
        let width = (*width).max(min_width);
        let height = (*height).max(min_height);
        crate::sys::set_window_outer_size(core.id, crate::geometry::Size::new(width, height));
    }
    if *x >= 0 && *y >= 0 {
        crate::sys::set_window_position(core.id, crate::geometry::Point::new(*x, *y));
    }
}

/// Writes the window's own state and its named descendants —
/// walk's `FormBase.close` (SaveState before dispose). Called on
/// WM_CLOSE (while the window is still alive — walk's timing) and
/// again after the loop as a backstop for exits that skip the
/// close message (the table skips itself when its native side is
/// already gone; the geometry falls back to the core's frame).
/// Writes the window's own state and its named descendants —
/// walk's `FormBase.close` (SaveState before dispose). Called on
/// WM_CLOSE (while the window is still alive — walk's timing) and
/// again after the loop as a backstop for exits that skip the
/// close message (the table skips itself when its native side is
/// already gone; the geometry falls back to the core's frame).
pub(crate) fn save_window_persistence(window: &crate::core::Core) {
    if let Some(store) = current() {
        if !window.name.borrow().is_empty() {
            let state = window_state_string(window);
            let _ = store.put_expiring(&window.name.borrow(), &state);
        }
        save_widget_tree(window);
    }
}

/// Writes the state of every named descendant into the store —
/// walk's `FormBase.close` → `clientComposite.SaveState`
/// recursion; each kind writes its own slice (v1: TableView
/// columns; more kinds as they gain persistent state).
pub(crate) fn save_widget_tree(core: &crate::core::Core) {
    for child in core.children.borrow().iter() {
        save_widget_tree(child);
        if child.name.borrow().is_empty() {
            continue;
        }
        if child.kind == crate::core::Kind::TableView {
            let _ = crate::tableview::save_state(child);
        }
    }
}

/// Restores the saved state of every named descendant — walk's
/// `FormBase.RestoreState` → `clientComposite.RestoreState`
/// recursion (v1: TableView columns).
pub(crate) fn restore_widget_tree(core: &crate::core::Core) {
    for child in core.children.borrow().iter() {
        restore_widget_tree(child);
        if child.name.borrow().is_empty() {
            continue;
        }
        if child.kind == crate::core::Kind::TableView {
            let _ = crate::tableview::restore_state(child);
        }
    }
}

thread_local! {
    /// The store installed for the application's persistence hooks
    /// (walk's `App().SetSettings`): thread-local like every other
    /// registry here — the UI is single-threaded.
    static CURRENT: RefCell<Option<Rc<dyn SettingsStore>>> = RefCell::new(None);
}

/// Installs the settings store the hooks read (walk's
/// `App().SetSettings`).
pub fn set_settings(store: impl SettingsStore + 'static) {
    CURRENT.with(|current| {
        *current.borrow_mut() = Some(Rc::new(store));
    });
}

/// The installed store (walk's `App().Settings()`): `None` until
/// one is installed, so persistence stays inert by default, as in
/// walk.
pub fn current() -> Option<Rc<dyn SettingsStore>> {
    CURRENT.try_with(|current| current.borrow().clone()).ok().flatten()
}
