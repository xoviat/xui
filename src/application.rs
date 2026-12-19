//! The application object, port of walk's `Application`.

use std::sync::OnceLock;

use crate::sys;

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
