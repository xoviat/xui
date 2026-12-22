//! The application object, port of walk's `Application`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

use crate::sys;

/// Closures waiting for the UI thread (walk's
/// `Synchronize`-style queue): a background thread pushes here
/// and wakes the window; the wake drains on the UI thread.
static SYNCHRONIZED: Mutex<Vec<Box<dyn FnOnce() + Send>>> = Mutex::new(Vec::new());

/// Queues `f` for the UI thread and wakes `window` — walk's
/// `Form.Synchronize`. Safe from any thread; the closure runs
/// when the window's wakeup arrives. `generation` is the window's
/// [`Core::generation`](crate::Core) at call time: the wake is
/// dropped if the id now belongs to another window.
///
/// [`Core::generation`]: crate::Core
pub(crate) fn synchronize(
    window: crate::sys::NativeId,
    generation: u32,
    f: Box<dyn FnOnce() + Send>,
) {
    if let Ok(mut queue) = SYNCHRONIZED.lock() {
        queue.push(f);
    }
    sys::post_wake(window, generation);
}

/// One window's wake handlers and the generation they were
/// registered under (UI thread only).
struct WakeEntry {
    generation: u32,
    // `Rc`, not `Box`: the drain clones the list out of the
    // registry before running it, so a handler that destroys a
    // window (Core::drop -> forget_window -> borrow_mut) cannot
    // trip the RefCell (gh-15).
    handlers: Vec<Rc<dyn Fn()>>,
}

thread_local! {
    /// Per-window handlers that run when that window is woken
    /// (UI thread) — the capture rule is the widget one: they are
    /// created and stored on the UI thread, so `Rc` handles
    /// inside are fine; the background thread only has the
    /// [`WakeHandle`]. The generation guards id reuse: handlers
    /// registered for a dead window are replaced, never run for
    /// a new window that inherited the id.
    static WAKE_HANDLERS: RefCell<HashMap<crate::sys::NativeId, WakeEntry>> =
        RefCell::new(HashMap::new());
}

/// Registers `handler` to run on `window`'s thread at every
/// wakeup — how the portable side answers a [`WakeHandle::wake`]
/// from a background thread (the LogView's posted-text pattern,
/// generalized).
pub(crate) fn add_wake_handler(
    window: crate::sys::NativeId,
    generation: u32,
    handler: Box<dyn Fn()>,
) {
    WAKE_HANDLERS.with(|handlers| {
        let mut handlers = handlers.borrow_mut();
        let stale = handlers
            .get(&window)
            .is_some_and(|entry| entry.generation != generation);
        if stale {
            handlers.remove(&window);
        }
        handlers
            .entry(window)
            .or_insert_with(|| WakeEntry {
                generation,
                handlers: Vec::new(),
            })
            .handlers
            .push(Rc::from(handler));
    });
}

/// Runs everything queued for the UI thread — called by each
/// backend's wakeup after it validated the poke's generation
/// (alongside the posted-text and progress drains). Only
/// `window`'s `on_wake` handlers run: a poke runs the handlers
/// of the window it was made for, not every window's.
pub(crate) fn drain_synchronized(window: crate::sys::NativeId) {
    let queued: Vec<Box<dyn FnOnce() + Send>> = match SYNCHRONIZED.lock() {
        Ok(mut queue) => std::mem::take(&mut *queue),
        Err(_) => return,
    };
    for f in queued {
        f();
    }
    // try_with: message handlers can run while thread locals are
    // tearing down (the stage-39 crash class).
    //
    // Clone the handler list out of the registry first (the
    // SYNCHRONIZED queue above takes itself out the same way):
    // a handler may destroy a window — Core::drop ->
    // forget_window borrows the registry mutably — and that must
    // not panic under an active borrow (gh-15).
    let handlers: Vec<Rc<dyn Fn()>> = WAKE_HANDLERS
        .try_with(|handlers| {
            handlers
                .borrow()
                .get(&window)
                .map(|entry| entry.handlers.clone())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    for handler in handlers {
        handler();
    }
}

/// The window with this native id is gone: drop the portable
/// registries keyed by it. Called from `Core::drop` — the
/// generation tag already stops stale wakes from delivering;
/// this frees the memory (REVIEW: audit removal paths).
pub(crate) fn forget_window(window: crate::sys::NativeId) {
    let _ = WAKE_HANDLERS.try_with(|handlers| {
        handlers.borrow_mut().remove(&window);
    });
    crate::timer::forget_window(window);
    crate::hotkey::forget_window(window);
    crate::menu::forget_window(window);
    crate::sys::forget_posted_text(window);
    crate::sys::forget_native_window(window);
    crate::sys::forget_webview(window);
}

/// A `Send`/`Copy` poke for a window — a background thread keeps
/// one of these (never the window) and calls
/// [`wake`](WakeHandle::wake) to run the window's
/// [`on_wake`](crate::MainWindow::on_wake) handlers on its
/// thread.
#[derive(Clone, Copy, Debug)]
pub struct WakeHandle {
    pub(crate) window: crate::sys::NativeId,
    pub(crate) generation: u32,
}

impl WakeHandle {
    /// Wakes the window: its `on_wake` handlers run next on its
    /// thread (walk's `Synchronize` poke). Safe from any thread;
    /// a destroyed window — or one whose native id the OS has
    /// since reused — just drops the message.
    pub fn wake(&self) {
        sys::post_wake(self.window, self.generation);
    }
}

/// The application: process-wide state, and the counterpart of
/// walk's `Application.Exit` — ending the event loop with an exit
/// code.
#[derive(Clone, Debug, Default)]
pub struct Application;

impl Application {
    /// The process-wide application object.
    pub fn get() -> &'static Application {
        static INSTANCE: OnceLock<Application> = OnceLock::new();
        INSTANCE.get_or_init(Application::default)
    }

    /// Ends the event loop with the given exit code. The message
    /// loop running [`Form::run`] returns that code.
    ///
    /// [`Form::run`]: crate::MainWindow::run
    pub fn exit(&self, exit_code: i32) {
        sys::post_quit(exit_code);
    }

    /// Processes everything currently pending on the event
    /// queue, without blocking: the Win32 message pump drained
    /// once, one GLib main-context iteration, or one AppKit run
    /// loop slice — whatever the platform's loop would do next.
    ///
    /// Useful between synchronous steps that a running loop
    /// would otherwise handle: showing a window so it maps and
    /// realizes (GTK builds a view's rows and selection on the
    /// frame clock, not in `set_visible`), or letting signals
    /// arrive before reading state back. A [`MainWindow::run`]
    /// loop does all of this continuously; this is the
    /// no-loop version for tests and short procedural flows.
    ///
    /// [`MainWindow::run`]: crate::MainWindow::run
    pub fn pump_events(&self) {
        sys::pump_events();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn wake_handlers_are_scoped_and_generation_tagged() {
        let ran: Rc<Cell<u32>> = Rc::new(Cell::new(0));
        // Window 7, generation 1: its own poke runs the handler.
        add_wake_handler(7, 1, {
            let ran = ran.clone();
            Box::new(move || ran.set(ran.get() + 1))
        });
        drain_synchronized(7);
        assert_eq!(ran.get(), 1, "the window's own wake runs it");

        // Another window's wake must not run it.
        drain_synchronized(8);
        assert_eq!(ran.get(), 1, "another window's wake must not run it");

        // The native id is reused: a new generation replaces the
        // dead window's handlers instead of inheriting them.
        let fresh: Rc<Cell<u32>> = Rc::new(Cell::new(0));
        add_wake_handler(7, 2, {
            let fresh = fresh.clone();
            Box::new(move || fresh.set(fresh.get() + 1))
        });
        drain_synchronized(7);
        assert_eq!(fresh.get(), 1, "the new window's handler runs");
        assert_eq!(ran.get(), 1, "the dead window's handler is gone");

        // Forgetting the window drops the entry entirely.
        forget_window(7);
        drain_synchronized(7);
        assert_eq!(fresh.get(), 1, "a forgotten window runs nothing");
    }

    /// gh-15: a handler that destroys a window while the wake is
    /// running — what `Core::drop` -> `forget_window` does —
    /// must not panic under the registry's borrow, and the entry
    /// must stay removed afterwards.
    #[test]
    fn a_handler_may_forget_its_window_while_running() {
        let ran: Rc<Cell<u32>> = Rc::new(Cell::new(0));
        add_wake_handler(9, 1, {
            let ran = ran.clone();
            Box::new(move || {
                forget_window(9);
                ran.set(ran.get() + 1);
            })
        });
        drain_synchronized(9);
        assert_eq!(ran.get(), 1, "the handler ran to completion");

        // forget_window during the run really removed the entry:
        // nothing runs on the next drain.
        drain_synchronized(9);
        assert_eq!(ran.get(), 1, "the forgotten window runs nothing");
    }
}
