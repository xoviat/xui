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
}
