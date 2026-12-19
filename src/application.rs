//! The application object, port of walk's `Application`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::sys;

/// Closures waiting for the UI thread (walk's
/// `Synchronize`-style queue): a background thread pushes here
/// and wakes the window; the wake drains on the UI thread.
static SYNCHRONIZED: Mutex<Vec<Box<dyn FnOnce() + Send>>> = Mutex::new(Vec::new());

/// Queues `f` for the UI thread and wakes `window` — walk's
/// `Form.Synchronize`. Safe from any thread; the closure runs
/// when the window's wakeup arrives.
pub(crate) fn synchronize(window: crate::sys::NativeId, f: Box<dyn FnOnce() + Send>) {
    if let Ok(mut queue) = SYNCHRONIZED.lock() {
        queue.push(f);
    }
    sys::post_wake(window);
}

/// One window's wake handlers (UI thread only).
type WakeHandlers = Vec<Box<dyn Fn()>>;

thread_local! {
    /// Per-window handlers that run on every wakeup (UI thread)
    /// — the capture rule is the widget one: they are created
    /// and stored on the UI thread, so `Rc` handles inside are
    /// fine; the background thread only has the [`WakeHandle`].
    static WAKE_HANDLERS: RefCell<HashMap<crate::sys::NativeId, WakeHandlers>> =
        RefCell::new(HashMap::new());
}

/// Registers `handler` to run on `window`'s thread at every
/// wakeup — how the portable side answers a [`WakeHandle::wake`]
/// from a background thread (the LogView's posted-text pattern,
/// generalized).
pub(crate) fn add_wake_handler(window: crate::sys::NativeId, handler: Box<dyn Fn()>) {
    WAKE_HANDLERS.with(|handlers| {
        handlers
            .borrow_mut()
            .entry(window)
            .or_default()
            .push(handler);
    });
}

/// Runs everything queued for the UI thread — called by each
/// backend's wakeup (alongside the posted-text and progress
/// drains).
pub(crate) fn drain_synchronized() {
    let queued: Vec<Box<dyn FnOnce() + Send>> = match SYNCHRONIZED.lock() {
        Ok(mut queue) => std::mem::take(&mut *queue),
        Err(_) => return,
    };
    for f in queued {
        f();
    }
    WAKE_HANDLERS.with(|handlers| {
        for handler in handlers.borrow().values().flatten() {
            handler();
        }
    });
}

/// A `Send`/`Copy` poke for a window — a background thread keeps
/// one of these (never the window) and calls
/// [`wake`](WakeHandle::wake) to run the window's
/// [`on_wake`](crate::MainWindow::on_wake) handlers on its
/// thread.
#[derive(Clone, Copy, Debug)]
pub struct WakeHandle {
    pub(crate) window: crate::sys::NativeId,
}

impl WakeHandle {
    /// Wakes the window: its `on_wake` handlers run next on its
    /// thread (walk's `Synchronize` poke). Safe from any thread;
    /// a destroyed window just drops the message.
    pub fn wake(&self) {
        sys::post_wake(self.window);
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
