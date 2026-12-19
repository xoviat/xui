//! ProgressIndicator — taskbar progress for a window, port of
//! walk's `progressindicator.go`.
//!
//! The state (walk's `PIState`, total, completed, overlay) lives
//! here; the backends apply it — Windows through
//! `ITaskbarList3` (CoCreateInstance + HrInit, as walk does),
//! GTK and macOS as documented no-ops (neither has a taskbar
//! progress API).
//!
//! The indicator itself is used on the window's thread. For
//! background work — walk's example drives progress from a
//! goroutine — take a [`ProgressHandle`]: it is `Send + Sync`,
//! writes the shared state and wakes the window thread, whose
//! drain applies the values to the taskbar object (COM lives in
//! one apartment, so the calls must stay on the window thread;
//! walk's goroutines get there by Go's runtime, xui marshals
//! explicitly).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::core::Widget;
use crate::error::Result;
use crate::icon::Icon;
use crate::sys::{self, NativeId};

/// The taskbar progress state, port of walk's `PIState`
/// (`TBPF_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressState {
    /// No progress shown (walk's `PINoProgress`).
    NoProgress,
    /// A pulsing indicator (walk's `PIIndeterminate`).
    Indeterminate,
    /// Normal progress (walk's `PINormal`).
    Normal,
    /// An error state (walk's `PIError`).
    Error,
    /// A paused state (walk's `PIPaused`).
    Paused,
}

/// The state shared between an indicator and its handles — one
/// `Arc`, so a handle's writes are what a later `completed()` /
/// `state()` read sees, and the drain applies the same values to
/// the taskbar. The last drop releases the taskbar object (walk's
/// `release` when the form is disposed): from the window thread
/// that is a real release; from a worker thread the backend's
/// thread-local lookup simply misses, leaving the object to die
/// with the process — no cross-apartment call is ever made.
struct Shared {
    id: NativeId,
    state: Mutex<ProgressState>,
    total: AtomicU64,
    completed: AtomicU64,
    overlay: Mutex<Option<(Option<Icon>, String)>>,
}

impl Shared {
    fn new(id: NativeId) -> Shared {
        Shared {
            id,
            state: Mutex::new(ProgressState::NoProgress),
            total: AtomicU64::new(0),
            completed: AtomicU64::new(0),
            overlay: Mutex::new(None),
        }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        INDICATORS.with(|map| map.borrow_mut().remove(&self.id));
        sys::progress_release(self.id);
    }
}

thread_local! {
    /// The live indicators by window — the wake's drain finds its
    /// shared state here (UI thread only). Weak: the map must not
    /// keep the state alive past its handles.
    static INDICATORS: RefCell<HashMap<NativeId, Weak<Shared>>> =
        RefCell::new(HashMap::new());
}

/// Taskbar progress on a window (walk's `ProgressIndicator`),
/// created from any form. Cloning shares the state (the example's
/// handlers capture it); releasing the underlying taskbar object
/// happens when the last handle drops.
#[derive(Clone)]
pub struct ProgressIndicator {
    id: NativeId,
    generation: u32,
    shared: Arc<Shared>,
}

impl ProgressIndicator {
    /// Attaches a progress indicator to `form`'s window (walk's
    /// `newTaskbarList3`: `CoCreateInstance` + `HrInit`). On a
    /// system where the taskbar object cannot be created the call
    /// fails and the state stays local — the example logs it, as
    /// walk's `log.Print`s an error.
    pub fn new(form: &dyn Widget) -> Result<ProgressIndicator> {
        let id = form.core().id;
        let generation = form.core().generation;
        sys::progress_attach(id)?;
        let shared = Arc::new(Shared::new(id));
        INDICATORS.with(|map| map.borrow_mut().insert(id, Arc::downgrade(&shared)));
        Ok(ProgressIndicator {
            id,
            generation,
            shared,
        })
    }

    /// The current state (walk's `State`).
    pub fn state(&self) -> ProgressState {
        *self.shared.state.lock().expect("progress state mutex")
    }

    /// Sets the state (walk's `SetState`).
    pub fn set_state(&self, state: ProgressState) -> Result<()> {
        *self.shared.state.lock().expect("progress state mutex") = state;
        sys::progress_set_state(self.id, state)
    }

    /// The total the completion is measured against (walk's
    /// `Total`) — stored only, as walk does; it takes effect with
    /// the next value update.
    pub fn total(&self) -> u64 {
        self.shared.total.load(Ordering::SeqCst)
    }

    /// Sets the total (walk's `SetTotal`) — stored only, as walk
    /// does.
    pub fn set_total(&self, total: u64) {
        self.shared.total.store(total, Ordering::SeqCst);
    }

    /// The completed amount (walk's `Completed`).
    pub fn completed(&self) -> u64 {
        self.shared.completed.load(Ordering::SeqCst)
    }

    /// Sets the completed amount against the current total
    /// (walk's `SetCompleted`).
    pub fn set_completed(&self, completed: u64) -> Result<()> {
        self.shared.completed.store(completed, Ordering::SeqCst);
        let total = self.shared.total.load(Ordering::SeqCst);
        sys::progress_set_value(self.id, completed, total)
    }

    /// Shows an overlay icon with an accessibility description on
    /// the progress (walk's `SetOverlayIcon`; `None` clears it).
    pub fn set_overlay_icon(&self, icon: Option<&Icon>, description: &str) -> Result<()> {
        *self.shared.overlay.lock().expect("progress overlay mutex") =
            Some((icon.cloned(), description.to_string()));
        sys::progress_set_overlay(self.id, icon, description)
    }

    /// A `Send + Sync` handle to the same state for background
    /// work (walk's example calls `SetCompleted` from a
    /// goroutine): writes land in the shared state and wake the
    /// window thread to apply them to the taskbar.
    pub fn handle(&self) -> ProgressHandle {
        ProgressHandle {
            id: self.id,
            generation: self.generation,
            shared: self.shared.clone(),
        }
    }
}

/// The background-work half of a [`ProgressIndicator`] (walk's
/// progress calls from a goroutine): `Send + Sync`, writes the
/// shared state and wakes the window thread, where `drain`
/// applies it.
#[derive(Clone)]
pub struct ProgressHandle {
    id: NativeId,
    generation: u32,
    shared: Arc<Shared>,
}

impl ProgressHandle {
    /// Queues a state change for the window thread (walk's
    /// `SetState` from a goroutine).
    pub fn set_state(&self, state: ProgressState) -> Result<()> {
        *self.shared.state.lock().expect("progress state mutex") = state;
        sys::post_wake(self.id, self.generation);
        Ok(())
    }

    /// Sets the total (walk's `SetTotal`) — stored only, as walk
    /// does; no wake needed.
    pub fn set_total(&self, total: u64) {
        self.shared.total.store(total, Ordering::SeqCst);
    }

    /// Queues a completed amount for the window thread (walk's
    /// `SetCompleted` from a goroutine).
    pub fn set_completed(&self, completed: u64) -> Result<()> {
        self.shared.completed.store(completed, Ordering::SeqCst);
        sys::post_wake(self.id, self.generation);
        Ok(())
    }

    /// Queues an overlay icon for the window thread (walk's
    /// `SetOverlayIcon` from a goroutine).
    pub fn set_overlay_icon(&self, icon: Option<&Icon>, description: &str) -> Result<()> {
        *self.shared.overlay.lock().expect("progress overlay mutex") =
            Some((icon.cloned(), description.to_string()));
        sys::post_wake(self.id, self.generation);
        Ok(())
    }
}

/// Applies whatever the handles queued — called by each backend's
/// wake (walk's values reach the taskbar from the window's
/// thread). Failures are reported to stderr, as walk's example
/// does with `log.Print`.
pub(crate) fn drain(id: NativeId) {
    let Some(shared) = INDICATORS
        .with(|map| map.borrow().get(&id).and_then(Weak::upgrade))
    else {
        return;
    };
    let state = *shared.state.lock().expect("progress state mutex");
    let completed = shared.completed.load(Ordering::SeqCst);
    let total = shared.total.load(Ordering::SeqCst);
    if let Err(error) = sys::progress_set_state(id, state) {
        eprintln!("xui: progress state: {error}");
    }
    if let Err(error) = sys::progress_set_value(id, completed, total) {
        eprintln!("xui: progress value: {error}");
    }
    let overlay = shared.overlay.lock().expect("progress overlay mutex").take();
    if let Some((icon, description)) = overlay
        && let Err(error) = sys::progress_set_overlay(id, icon.as_ref(), &description)
    {
        eprintln!("xui: progress overlay: {error}");
    }
}
