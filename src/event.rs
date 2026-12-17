//! Events, port of walk's `Event`/`EventPublisher`.

use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

/// One attached handler.
struct Slot {
    id: u64,
    handler: Rc<dyn Fn()>,
}

/// A handle to an attached handler, returned by [`Event::attach`].
///
/// Detaching is explicit: dropping the subscription does nothing, so
/// fire-and-forget attachment (the style walk uses, and what
/// `on_clicked`-style helpers do) keeps working.
#[derive(Clone)]
pub struct Subscription {
    slots: Rc<RefCell<Vec<Slot>>>,
    id: u64,
}

impl Subscription {
    /// Removes the handler from the event. Calling this more than
    /// once, or after the event was dropped, is harmless.
    pub fn detach(&self) {
        self.slots
            .borrow_mut()
            .retain(|slot| slot.id != self.id);
    }
}

/// An event with no payload.
///
/// Handlers are invoked in attachment order. Publishing snapshots the
/// handler list first: a handler may attach or detach handlers while
/// the event is being published — changes take effect from the next
/// publish, and every handler present at publish time runs exactly
/// once.
///
/// # Handler lifetimes
///
/// Handlers live until they are detached or the event is dropped
/// with its widget. **A handler that captures a strong handle to the
/// widget publishing this event creates an `Rc` cycle** (the widget
/// owns the event, the event owns the handler, the handler owns the
/// widget) and leaks the subtree. Capture [`Weak`] handles — via
/// `Rc::downgrade` — for references back into the widget tree. This
/// is the standard pattern for xui handlers.
///
/// # Panics
///
/// Publishing happens inside native callbacks (window procedures,
/// GTK signals, Objective-C targets), where unwinding across the
/// boundary would abort the process. A panicking handler is therefore
/// contained here: the panic is reported to stderr and the remaining
/// handlers still run.
///
/// [`Weak`]: std::rc::Weak
#[derive(Clone, Default)]
pub struct Event {
    slots: Rc<RefCell<Vec<Slot>>>,
    next_id: Rc<Cell<u64>>,
}

impl Event {
    pub fn new() -> Self {
        Self::default()
    }

    /// Attaches a handler to the event and returns a [`Subscription`]
    /// for detaching it later. Dropping the subscription keeps the
    /// handler attached.
    pub fn attach<F: Fn() + 'static>(&self, handler: F) -> Subscription {
        let id = self.next_id.get();
        self.next_id.set(id.wrapping_add(1));
        self.slots.borrow_mut().push(Slot {
            id,
            handler: Rc::new(handler),
        });
        Subscription {
            slots: self.slots.clone(),
            id,
        }
    }

    /// Attaches a cloneable handler (e.g. `Rc<dyn Fn()>`) to the
    /// event.
    pub fn attach_rc(&self, handler: Rc<dyn Fn()>) -> Subscription {
        let id = self.next_id.get();
        self.next_id.set(id.wrapping_add(1));
        self.slots.borrow_mut().push(Slot { id, handler });
        Subscription {
            slots: self.slots.clone(),
            id,
        }
    }

    pub(crate) fn publish(&self) {
        let snapshot: Vec<Rc<dyn Fn()>> = self
            .slots
            .borrow()
            .iter()
            .map(|slot| slot.handler.clone())
            .collect();
        for handler in snapshot {
            if catch_unwind(AssertUnwindSafe(|| handler())).is_err() {
                eprintln!("xui: a panic in an event handler was contained");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn log() -> Rc<RefCell<Vec<&'static str>>> {
        Rc::new(RefCell::new(Vec::new()))
    }

    #[test]
    fn handlers_run_in_attachment_order() {
        let event = Event::new();
        let log = log();
        event.attach({
            let log = log.clone();
            move || log.borrow_mut().push("a")
        });
        event.attach({
            let log = log.clone();
            move || log.borrow_mut().push("b")
        });
        event.publish();
        assert_eq!(*log.borrow(), ["a", "b"]);
    }

    #[test]
    fn detach_takes_effect_from_the_next_publish() {
        let event = Event::new();
        let log = log();
        let subscription = event.attach({
            let log = log.clone();
            move || log.borrow_mut().push("b")
        });
        event.attach({
            let log = log.clone();
            let subscription = subscription.clone();
            move || {
                log.borrow_mut().push("a");
                subscription.detach();
            }
        });

        // The snapshot taken at publish time still contains both;
        // B was attached first, so it runs first.
        event.publish();
        assert_eq!(*log.borrow(), ["b", "a"]);

        // Detached for good.
        event.publish();
        assert_eq!(*log.borrow(), ["b", "a", "a"]);

        // Detaching again is harmless.
        subscription.detach();
    }

    #[test]
    fn a_panicking_handler_is_contained() {
        let event = Event::new();
        let ran = Rc::new(RefCell::new(false));
        event.attach(|| panic!("boom"));
        event.attach({
            let ran = ran.clone();
            move || *ran.borrow_mut() = true
        });
        event.publish();
        assert!(*ran.borrow());
    }
}
