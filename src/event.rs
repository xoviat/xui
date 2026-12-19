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


/// One attached handler for a payload event.
struct PayloadSlot<T> {
    id: u64,
    handler: PayloadHandler<T>,
}

/// A shared payload handler.
type PayloadHandler<T> = Rc<dyn Fn(&T)>;

/// A handle to an attached payload handler, the counterpart of
/// [`Subscription`] for [`PayloadEvent`]. Detaching is explicit,
/// exactly as for unit events: dropping the subscription keeps
/// the handler attached.
pub struct PayloadSubscription<T> {
    slots: Rc<RefCell<Vec<PayloadSlot<T>>>>,
    id: u64,
}

impl<T> PayloadSubscription<T> {
    /// Removes the handler from the event. Calling this more
    /// than once, or after the event was dropped, is harmless.
    pub fn detach(&self) {
        self.slots
            .borrow_mut()
            .retain(|slot| slot.id != self.id);
    }
}

/// An event carrying a **typed payload** — for
/// occurrence-specific data (REVIEW: rich events hand handlers
/// their data directly instead of publish-then-read
/// `current_*` state, which a nested event or another handler
/// could overwrite before the first one reads it). The unit
/// [`Event`] remains for signals whose meaning is "the value
/// changed, read it yourself".
///
/// Handlers run in attachment order with the same panic
/// containment as [`Event`]: publishing happens inside native
/// callbacks, so a panicking handler is reported and the rest
/// still run.
pub struct PayloadEvent<T> {
    slots: Rc<RefCell<Vec<PayloadSlot<T>>>>,
    next_id: Rc<Cell<u64>>,
}

impl<T> PayloadEvent<T> {
    pub fn new() -> Self {
        Self {
            slots: Rc::new(RefCell::new(Vec::new())),
            next_id: Rc::new(Cell::new(0)),
        }
    }

    /// Attaches a handler that receives the payload by
    /// reference and returns a [`PayloadSubscription`] for
    /// detaching it later. Dropping the subscription keeps the
    /// handler attached.
    pub fn attach<F: Fn(&T) + 'static>(&self, handler: F) -> PayloadSubscription<T> {
        let id = self.next_id.get();
        self.next_id.set(id.wrapping_add(1));
        self.slots.borrow_mut().push(PayloadSlot {
            id,
            handler: Rc::new(handler),
        });
        PayloadSubscription {
            slots: self.slots.clone(),
            id,
        }
    }

    /// Publishes `payload` to every attached handler. The value
    /// outlives the publish call, so every handler sees the
    /// same data regardless of what earlier handlers do.
    pub(crate) fn publish(&self, payload: T) {
        let snapshot: Vec<PayloadHandler<T>> = self
            .slots
            .borrow()
            .iter()
            .map(|slot| slot.handler.clone())
            .collect();
        for handler in snapshot {
            if catch_unwind(AssertUnwindSafe(|| handler(&payload))).is_err() {
                eprintln!("xui: a panic in an event handler was contained");
            }
        }
    }
}

impl<T> Clone for PayloadEvent<T> {
    fn clone(&self) -> Self {
        Self {
            slots: self.slots.clone(),
            next_id: self.next_id.clone(),
        }
    }
}

impl<T> Default for PayloadEvent<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod payload_tests {
    use super::*;

    #[test]
    fn every_handler_sees_the_same_payload() {
        let event: PayloadEvent<String> = PayloadEvent::new();
        let seen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        for _ in 0..2 {
            let seen = seen.clone();
            event.attach(move |payload| seen.borrow_mut().push(payload.clone()));
        }
        event.publish("one".to_string());
        event.publish("two".to_string());
        assert_eq!(*seen.borrow(), ["one", "one", "two", "two"]);
    }

    #[test]
    fn detach_stops_the_handler() {
        let event: PayloadEvent<u32> = PayloadEvent::new();
        let count = Rc::new(Cell::new(0));
        let subscription = {
            let count = count.clone();
            event.attach(move |value| count.set(count.get() + *value))
        };
        event.publish(1);
        subscription.detach();
        event.publish(10);
        assert_eq!(count.get(), 1, "detached handlers do not run");
        subscription.detach(); // harmless again
    }

    #[test]
    fn a_panicking_handler_is_contained() {
        let event: PayloadEvent<()> = PayloadEvent::new();
        let ran = Rc::new(Cell::new(false));
        event.attach(|_| panic!("boom"));
        event.attach({
            let ran = ran.clone();
            move |_| ran.set(true)
        });
        event.publish(());
        assert!(ran.get());
    }
}
