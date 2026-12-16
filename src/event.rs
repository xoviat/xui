//! Events, port of walk's `Event`/`EventPublisher`.

use std::cell::RefCell;
use std::rc::Rc;

/// The handler list behind an [`Event`].
type Handlers = Vec<Rc<dyn Fn()>>;

/// An event with no payload.
///
/// Handlers are invoked in attachment order. Publishing clones the
/// handler list first, so a handler may attach further handlers while the
/// event is being published, without invalidating the iteration.
///
/// Handlers stay attached until the widget (or the event) is dropped,
/// matching walk's `Event.Attach` semantics.
#[derive(Clone, Default)]
pub struct Event {
    handlers: Rc<RefCell<Handlers>>,
}

impl Event {
    pub fn new() -> Self {
        Self::default()
    }

    /// Attaches a handler to the event.
    pub fn attach<F: Fn() + 'static>(&self, handler: F) {
        self.handlers.borrow_mut().push(Rc::new(handler));
    }

    /// Attaches a cloneable handler (e.g. `Rc<...>`) to the event.
    pub fn attach_rc(&self, handler: Rc<dyn Fn()>) {
        self.handlers.borrow_mut().push(handler);
    }

    pub(crate) fn publish(&self) {
        let snapshot = self.handlers.borrow().clone();
        for handler in snapshot {
            handler();
        }
    }
}
