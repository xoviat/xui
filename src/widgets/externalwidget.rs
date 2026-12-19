//! ExternalWidget — a child window of a class the application
//! registers, port of walk's `InitWidget`/`InitWrapperWindow`
//! usage in `examples/externalwidgets`.
//!
//! walk subclasses every window of a system class to route it
//! through its own `WndProc`; xui does not need that for the
//! example's shape: a class registered through
//! [`register_window_class`] already uses our window procedure,
//! so mouse events, backgrounds and the layout all work on it.
//! Wrapping an existing control with a custom `WndProc`
//! (`InitWrapperWindow`, walk's `MyPushButton`) is not ported —
//! use the widget's events instead (the example does, noted in
//! its header). On Linux and macOS the class name is a Windows
//! concept: the widget becomes a plain container/view with the
//! same API (documented).

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::sys;
use crate::Result;

/// Registers a window class that uses our window procedure —
/// walk's `MustRegisterWindowClass`: create the class first,
/// then pass its name to [`ExternalWidget::new`]. Registering an
/// already-registered name succeeds (walk's
/// `registeredWindowClasses` allows it too). A no-op outside
/// Windows, where class names have no meaning.
pub fn register_window_class(name: &str) -> Result<()> {
    sys::register_window_class(name)
}

/// A child window of an application-registered class (walk's
/// `InitWidget` with an external class).
#[derive(Clone)]
pub struct ExternalWidget(Rc<Core>);

impl ExternalWidget {
    /// Creates a child of `parent` with the registered `class`
    /// (walk's `NewMyWidget` → `InitWidget`): our default child
    /// styles (`WS_CHILD | WS_VISIBLE`), which is all walk's
    /// example asks for.
    pub fn new(parent: &dyn Container, class: &str) -> Result<ExternalWidget> {
        let id = sys::create_with_class(Kind::External, parent.core().id, class)?;
        let core = Core::new(id, Kind::External, true);
        sys::register(id, &core);
        parent.add_child(&core)?;
        Ok(ExternalWidget(core))
    }
}

impl crate::core::sealed::Sealed for ExternalWidget {}

impl Widget for ExternalWidget {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
