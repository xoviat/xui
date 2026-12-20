//! Window-owned periodic UI timers (gh-6).
//!
//! A small event-loop integration — not a general timing or async
//! library: [`MainWindow::start_timer`](crate::MainWindow::start_timer)
//! registers a repeating callback that runs on the UI thread, and
//! [`MainWindow::stop_timer`](crate::MainWindow::stop_timer) removes
//! it. There is no thread, no async runtime, and no `Send`
//! requirement: handlers may capture `Rc` widget handles like any
//! other event handler. Blocking work stays on worker threads with
//! `synchronize`/`WakeHandle`.
//!
//! The registry lives thread-local and holds no strong window
//! reference; every native tick validates the window's generation
//! before user code runs, and window teardown forgets every timer.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::core::Core;
use crate::error::{Error, Result};
use crate::sys::{self, NativeId};

/// An opaque id for a timer started on a
/// [`MainWindow`](crate::MainWindow) — returned by
/// [`start_timer`](crate::MainWindow::start_timer) and passed to
/// [`stop_timer`](crate::MainWindow::stop_timer). Only meaningful
/// on the window that issued it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TimerId(u64);

impl TimerId {
    /// The Win32 boundary round-trips the id through `usize`; a
    /// 32-bit overflow fails at registration instead of
    /// truncating (and `WM_TIMER`'s `wParam` converts back).
    // Windows converts `WM_TIMER`'s wParam back; the other
    // backends hand the id to the closure directly.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub(crate) fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    /// The numeric id the native backend knows it by. Hidden:
    /// the field stays private and the id is only meaningful
    /// with its own window — this exists for tests that
    /// fabricate a stale native tick.
    #[doc(hidden)]
    pub fn raw(self) -> u64 {
        self.0
    }
}

struct TimerEntry {
    window: NativeId,
    // Read by `fire`, which macOS never reaches — `start_timer`
    // is Unsupported there — so the platform-honest allows.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    window_generation: u32,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    handler: Rc<dyn Fn()>,
}

thread_local! {
    static TIMERS: RefCell<HashMap<TimerId, TimerEntry>> = RefCell::new(HashMap::new());
    static WINDOW_TIMERS: RefCell<HashMap<NativeId, HashSet<TimerId>>> =
        RefCell::new(HashMap::new());
}

/// Ids start at 1 and increase for the process, so a stale id
/// never aliases a live one.
static NEXT_TIMER_ID: AtomicU64 = AtomicU64::new(1);

/// The native interval for `interval`: durations below one
/// millisecond and above `u32::MAX` milliseconds are rejected
/// (`Error::Invalid`) before anything is registered; fractional
/// milliseconds round **up** so the native tick is never shorter
/// than requested and can never be a zero busy loop.
fn validate_interval(interval: Duration) -> Result<u32> {
    if interval < Duration::from_millis(1) {
        return Err(Error::Invalid(
            "timer interval below one millisecond".into(),
        ));
    }
    let milliseconds = interval.as_nanos().div_ceil(1_000_000);
    if milliseconds > u128::from(u32::MAX) {
        return Err(Error::Invalid(
            "timer interval above u32::MAX milliseconds".into(),
        ));
    }
    Ok(milliseconds as u32)
}

/// Registers a repeating timer for `core`'s window: validation
/// first, then both maps, then the native source — rolled back
/// together if the backend refuses, so no callback or stale
/// entry can remain.
pub(crate) fn start(
    core: &Rc<Core>,
    interval: Duration,
    handler: impl Fn() + 'static,
) -> Result<TimerId> {
    let milliseconds = validate_interval(interval)?;
    let id = TimerId(NEXT_TIMER_ID.fetch_add(1, Ordering::Relaxed));
    let entry = TimerEntry {
        window: core.id,
        window_generation: core.generation,
        handler: Rc::new(handler),
    };
    TIMERS.with(|timers| timers.borrow_mut().insert(id, entry));
    WINDOW_TIMERS.with(|windows| {
        windows
            .borrow_mut()
            .entry(core.id)
            .or_default()
            .insert(id);
    });
    if let Err(error) = sys::start_timer(core.id, core.generation, id, milliseconds) {
        let _ = TIMERS.with(|timers| timers.borrow_mut().remove(&id));
        let _ = WINDOW_TIMERS.with(|windows| {
            windows
                .borrow_mut()
                .get_mut(&core.id)
                .map(|ids| ids.remove(&id))
        });
        return Err(error);
    }
    Ok(id)
}

/// Stops one timer of `window`: the entry is verified against
/// the window and removed from both maps **before** native
/// cancellation, so a queued tick that arrives afterwards finds
/// nothing. Returns whether the timer was live; unknown,
/// already-stopped, foreign and stale ids all return `false`.
pub(crate) fn stop_for_window(window: NativeId, id: TimerId) -> bool {
    let live = TIMERS.with(|timers| {
        let mut timers = timers.borrow_mut();
        match timers.get(&id) {
            Some(entry) if entry.window == window => {
                timers.remove(&id);
                true
            }
            _ => false,
        }
    });
    if !live {
        return false;
    }
    let _ = WINDOW_TIMERS.with(|windows| {
        windows
            .borrow_mut()
            .get_mut(&window)
            .map(|ids| ids.remove(&id))
    });
    sys::stop_timer(window, id);
    true
}

/// The only native entry point: runs a tick for `window`'s timer
/// `id` and reports whether the periodic native source should
/// stay alive. Nothing from the registry is borrowed while user
/// code runs, so a handler may stop its own or another timer,
/// start new ones, or close the window.
// macOS has no timers to fire (start_timer is Unsupported).
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn fire(window: NativeId, generation: u32, id: TimerId) -> bool {
    // Clone what we need; no registry borrow is held below.
    let handler = TIMERS.with(|timers| {
        timers.borrow().get(&id).map(|entry| {
            (
                entry.handler.clone(),
                (entry.window, entry.window_generation),
            )
        })
    });
    let Some((handler, (entry_window, recorded_generation))) = handler else {
        return false;
    };

    // The window must still be the same live generation — a
    // destroyed window (or an id the OS has since reused) finds
    // no matching core and the entry is dropped, never invoked.
    let stale = match sys::lookup(window) {
        Some(core) => {
            core.id != entry_window
                || core.generation != recorded_generation
                || generation != recorded_generation
        }
        None => true,
    };
    if stale {
        let _ = TIMERS.with(|timers| timers.borrow_mut().remove(&id));
        let _ = WINDOW_TIMERS.with(|windows| {
            windows
                .borrow_mut()
                .get_mut(&window)
                .map(|ids| ids.remove(&id))
        });
        sys::stop_timer(window, id);
        return false;
    }

    if catch_unwind(AssertUnwindSafe(|| handler())).is_err() {
        eprintln!("xui: a panic in a timer handler was contained");
    }

    // Still registered? Self-stop and window-close during the
    // callback decide the native ControlFlow.
    TIMERS.with(|timers| timers.borrow().contains_key(&id))
}

/// Forgets every timer of `window` — called from
/// `application::forget_window`, which the WM_DESTROY, GTK
/// close-request and `Core::drop` paths all reach. Tolerates
/// repeated calls and thread-local teardown.
pub(crate) fn forget_window(window: NativeId) {
    let ids: Vec<TimerId> = WINDOW_TIMERS
        .try_with(|windows| {
            windows
                .borrow_mut()
                .remove(&window)
                .map(|ids| ids.into_iter().collect())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    if ids.is_empty() {
        return;
    }
    let _ = TIMERS.try_with(|timers| {
        let mut timers = timers.borrow_mut();
        for id in &ids {
            timers.remove(id);
        }
    });
    for id in ids {
        sys::stop_timer(window, id);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn fake_window() -> NativeId {
        // A window id no backend can resolve: `fire` treats it
        // as stale, which is exactly what these registry tests
        // assert.
        0x00ff_00ff
    }

    #[test]
    fn duration_rejection_and_rounding() {
        assert!(validate_interval(Duration::from_nanos(999_999)).is_err());
        assert!(validate_interval(Duration::ZERO).is_err());
        assert_eq!(validate_interval(Duration::from_millis(1)), Ok(1));
        // Fractional milliseconds round UP: 1.000001ms is two.
        assert_eq!(validate_interval(Duration::from_nanos(1_000_001)), Ok(2));
        assert_eq!(
            validate_interval(Duration::from_millis(1500)),
            Ok(1500)
        );
        assert!(
            validate_interval(Duration::from_millis(u64::from(u32::MAX)) + Duration::from_millis(1))
                .is_err()
        );
    }

    #[test]
    fn ids_are_unique_and_never_zero() {
        // The counter is process-global (tests share it), so
        // only the shape is asserted: distinct, nonzero, and
        // allocated from the same source `start` uses.
        let first = TimerId(NEXT_TIMER_ID.fetch_add(1, Ordering::Relaxed));
        let second = TimerId(NEXT_TIMER_ID.fetch_add(1, Ordering::Relaxed));
        assert_ne!(first, second);
        assert_ne!(first.raw(), 0, "ids never alias the null timer");
    }

    /// Installs an entry directly — the registry-only shape the
    /// spec asks for, no native window involved.
    fn register(window: NativeId, generation: u32) -> (TimerId, Rc<Cell<u32>>) {
        let count = Rc::new(Cell::new(0u32));
        let calls = count.clone();
        let id = TimerId(NEXT_TIMER_ID.fetch_add(1, Ordering::Relaxed));
        let entry = TimerEntry {
            window,
            window_generation: generation,
            handler: Rc::new(move || calls.set(calls.get() + 1)),
        };
        TIMERS.with(|timers| timers.borrow_mut().insert(id, entry));
        WINDOW_TIMERS.with(|windows| {
            windows
                .borrow_mut()
                .entry(window)
                .or_default()
                .insert(id);
        });
        (id, count)
    }

    #[test]
    fn foreign_and_repeated_stops_return_false() {
        let window = fake_window();
        let (id, count) = register(window, 7);
        assert!(!stop_for_window(window + 1, id), "foreign window");
        assert!(TIMERS.with(|t| t.borrow().contains_key(&id)), "still live");
        assert!(stop_for_window(window, id), "the owner stops it");
        assert!(!stop_for_window(window, id), "idempotent");
        assert_eq!(count.get(), 0, "never invoked");
    }

    #[test]
    fn stale_fire_never_invokes_and_clears_the_entry() {
        let window = fake_window();
        let (id, count) = register(window, 7);
        // No live core resolves for this id: stale path.
        assert!(!fire(window, 7, id));
        assert_eq!(count.get(), 0, "the handler must not run");
        assert!(
            !TIMERS.with(|t| t.borrow().contains_key(&id)),
            "the stale entry is removed"
        );
    }

    #[test]
    fn forget_window_removes_every_handler() {
        let window = fake_window();
        let (a, _) = register(window, 1);
        let (b, _) = register(window, 1);
        let (other, _) = register(window + 1, 1);
        forget_window(window);
        assert!(!TIMERS.with(|t| t.borrow().contains_key(&a)));
        assert!(!TIMERS.with(|t| t.borrow().contains_key(&b)));
        assert!(TIMERS.with(|t| t.borrow().contains_key(&other)));
        // Repeated calls are harmless.
        forget_window(window);
        forget_window(window + 1);
        let _ = stop_for_window(window + 1, other);
    }
}
