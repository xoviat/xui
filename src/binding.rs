//! A small typed binding layer — REVIEW's DataBinder decision:
//! typed, explicit and subscription-based, not walk's reflection
//! and expression engine.
//!
//! The pieces:
//!
//! - [`Property<T>`] — a typed observable value for application
//!   models (a getter, a deduplicating setter, a change event).
//!   Values are cloned out before callbacks run, so no `RefCell`
//!   borrow is ever held across user code.
//! - [`Computed<T>`] — a value recomputed from explicitly listed
//!   source events, synchronous on the UI thread (no string
//!   parser, no function registry).
//! - [`Binding<T>`] — connects a model property to a widget
//!   getter/setter/event triple through plain closures; widgets
//!   never learn about bindings and no `sys` code changes. The
//!   binding owns both [`Subscription`]s and **detaches them on
//!   drop** (dropping a bare `Subscription` does not detach —
//!   fire-and-forget attachment is the `on_*` helpers' contract),
//!   an update guard suppresses model→widget→model feedback, and
//!   equal values are deduplicated by the property. Two modes:
//!   [`Binding::two_way`] writes widget edits into the model
//!   immediately (live models), while [`Binding::staged`] holds
//!   them in the widget until [`DataBinder::submit`] — with
//!   [`DataBinder::reset`] restoring the model's last accepted
//!   state, the Accept/Cancel shape walk's `DataBinder` defaults
//!   to.
//! - [`DataBinder`] — a group coordinator: reset (model →
//!   widgets), submit (widgets → model, validation-gated), dirty
//!   tracking, and `changed`/`submitted`/`reset` events, with
//!   per-binding validators and error state.
//!
//! The standard widget pairs — text, checked, numeric value,
//! visibility, enabled, action state — are ready-made
//! constructors on [`Binding`]; anything else is three closures
//! and an [`Event`]. The declarative layer needs nothing: bindings
//! attach to the built tree exactly like events do.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::core::Widget;
use crate::event::{Event, Subscription};
use crate::{Action, CheckBox, LineEdit, NumberEdit};

/// The model side of a binding: a typed value with a change
/// notification.
pub trait Observable<T> {
    /// The current value (cloned out — no borrow crosses into
    /// caller code).
    fn get(&self) -> T;
    /// Published after every accepted change.
    fn changed(&self) -> Event;
}

/// A typed observable value for application models: a getter, a
/// deduplicating setter, and a change event. Cloning a
/// `Property` gives another handle to the *same* value (like
/// [`Event`]), so closures can capture it freely.
pub struct Property<T> {
    inner: Rc<PropertyInner<T>>,
}

struct PropertyInner<T> {
    value: RefCell<T>,
    changed: Event,
}

impl<T: Clone + PartialEq + 'static> Property<T> {
    /// A property holding `value`.
    pub fn new(value: T) -> Self {
        Self {
            inner: Rc::new(PropertyInner {
                value: RefCell::new(value),
                changed: Event::new(),
            }),
        }
    }

    /// The current value.
    pub fn get(&self) -> T {
        self.inner.value.borrow().clone()
    }

    /// Sets the value; an equal value is ignored (REVIEW:
    /// deduplicate), and the change event publishes only after
    /// the borrow is released, so handlers see no live borrow.
    pub fn set(&self, value: T) {
        {
            let mut slot = self.inner.value.borrow_mut();
            if *slot == value {
                return;
            }
            *slot = value;
        }
        self.inner.changed.publish();
    }
}

impl<T: Clone + PartialEq + 'static> Clone for Property<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T: Clone + PartialEq + 'static> Observable<T> for Property<T> {
    fn get(&self) -> T {
        Property::get(self)
    }

    fn changed(&self) -> Event {
        self.inner.changed.clone()
    }
}

/// A value recomputed from explicitly listed source events
/// (REVIEW: a computed property is a closure over explicitly
/// listed source properties — synchronous on the UI thread).
/// Cloning gives another handle to the same computed value.
pub struct Computed<T> {
    inner: Rc<ComputedInner<T>>,
}

struct ComputedInner<T> {
    value: RefCell<T>,
    changed: Event,
    _sources: RefCell<Vec<Subscription>>,
}

impl<T: Clone + 'static> Computed<T> {
    /// Computes the initial value immediately and recomputes
    /// whenever any of `sources` publishes. The closures and
    /// sources must live on the UI thread (like every handler).
    pub fn new(sources: &[Event], compute: impl Fn() -> T + 'static) -> Self {
        let compute = Rc::new(compute);
        let inner = Rc::new(ComputedInner {
            value: RefCell::new(compute()),
            changed: Event::new(),
            _sources: RefCell::new(Vec::new()),
        });
        let mut subscriptions = Vec::new();
        for source in sources {
            let inner = inner.clone();
            let compute = compute.clone();
            subscriptions.push(source.attach(move || {
                let value = compute();
                inner.value.replace(value);
                inner.changed.publish();
            }));
        }
        *inner._sources.borrow_mut() = subscriptions;
        Self { inner }
    }
}

impl<T: Clone + 'static> Clone for Computed<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T: Clone + 'static> Observable<T> for Computed<T> {
    fn get(&self) -> T {
        self.inner.value.borrow().clone()
    }

    fn changed(&self) -> Event {
        self.inner.changed.clone()
    }
}

/// A connection between a model value and a widget slot: it owns
/// both subscriptions, detaches them on drop, and carries an
/// optional validator with its last error (the per-binding error
/// state the review asks for).
pub struct Binding<T> {
    get: Rc<dyn Fn() -> T>,
    /// The widget's current value, when the binding has a widget
    /// side: validation runs against what the user can see (for
    /// a staged binding that is the pending edit, not the
    /// model's last accepted value).
    widget_get: Option<Rc<dyn Fn() -> T>>,
    /// Model → widget (guarded; used for the initial sync and
    /// `DataBinder::reset`).
    push: Rc<dyn Fn()>,
    /// Widget → model (guarded; used for live updates and
    /// `DataBinder::submit`).
    pull: Rc<dyn Fn()>,
    model_sub: Option<Subscription>,
    widget_sub: Option<Subscription>,
    validator: Option<Validator<T>>,
    error: Rc<RefCell<Option<String>>>,
    /// Set by `DataBinder::add`: publishes the binder's
    /// `changed` and marks it dirty on a widget-side update.
    hook: Hook,
}

/// The binder's dirty hook for one binding, installed by
/// [`DataBinder::add`].
type Hook = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// A validator against a binding's typed value.
type Validator<T> = Rc<dyn Fn(&T) -> Result<(), String>>;

/// The erased entry a [`DataBinder`] stores (object-safe: the
/// binder drives any `T`).
trait BinderEntry {
    fn resync(&self);
    fn pull(&self);
    fn check(&self) -> Result<(), String>;
    fn set_hook(&self, hook: Rc<dyn Fn()>);
}

impl<T: Clone + PartialEq + 'static> BinderEntry for Binding<T> {
    fn resync(&self) {
        (self.push)();
    }

    fn pull(&self) {
        (self.pull)();
    }

    fn check(&self) -> Result<(), String> {
        // Validate what the user can see: a staged binding's
        // pending edit lives in the widget, not yet in the model.
        let current = match &self.widget_get {
            Some(get_widget) => get_widget(),
            None => (self.get)(),
        };
        let result = match &self.validator {
            Some(validator) => validator(&current),
            None => Ok(()),
        };
        *self.error.borrow_mut() = result.clone().err();
        result
    }

    fn set_hook(&self, hook: Rc<dyn Fn()>) {
        *self.hook.borrow_mut() = Some(hook);
    }
}

impl<T> Drop for Binding<T> {
    fn drop(&mut self) {
        // REVIEW: the binding owns its subscriptions and
        // detaches both — dropping a binding must stop every
        // direction (dropping a bare Subscription would not).
        if let Some(subscription) = &self.model_sub {
            subscription.detach();
        }
        if let Some(subscription) = &self.widget_sub {
            subscription.detach();
        }
    }
}

impl<T: Clone + PartialEq + 'static> Binding<T> {
    /// A two-way binding: the model's value is pushed to the
    /// widget on creation and on every model change; the
    /// widget's change event writes back to the model. A shared
    /// guard suppresses the model→widget→model feedback loop
    /// (synchronous events would otherwise recurse), and equal
    /// values are dropped by the property's setter.
    pub fn two_way(
        model: &Property<T>,
        get_widget: impl Fn() -> T + 'static,
        set_widget: impl Fn(&T) + 'static,
        widget_changed: Event,
    ) -> Binding<T> {
        Self::connect(model, get_widget, set_widget, widget_changed, true)
    }

    /// A **staged** two-way binding: the model's value is pushed
    /// to the widget on creation and on every model change, but
    /// widget edits stay *in the widget* — they only mark the
    /// [`DataBinder`] dirty. [`DataBinder::submit`] pulls them
    /// into the model and [`DataBinder::reset`] pushes the
    /// model's last accepted state back, the Accept/Cancel shape
    /// walk's `DataBinder` defaults to (REVIEW: staged submit/
    /// reset semantics — the live [`two_way`](Self::two_way)
    /// writes through immediately, for models that are the
    /// running source of truth).
    pub fn staged(
        model: &Property<T>,
        get_widget: impl Fn() -> T + 'static,
        set_widget: impl Fn(&T) + 'static,
        widget_changed: Event,
    ) -> Binding<T> {
        Self::connect(model, get_widget, set_widget, widget_changed, false)
    }

    /// The shared body of [`two_way`](Self::two_way) and
    /// [`staged`](Self::staged): `live` decides whether the
    /// widget's change event writes to the model immediately or
    /// only notifies the binder's dirty hook.
    fn connect(
        model: &Property<T>,
        get_widget: impl Fn() -> T + 'static,
        set_widget: impl Fn(&T) + 'static,
        widget_changed: Event,
        live: bool,
    ) -> Binding<T> {
        let guard = Rc::new(Cell::new(false));
        let set_widget = Rc::new(set_widget);
        let get_widget = Rc::new(get_widget);
        let hook: Hook = Rc::new(RefCell::new(None));

        // Model → widget (also the reset path).
        let push = {
            let model = model.clone();
            let set_widget = set_widget.clone();
            let guard = guard.clone();
            Rc::new(move || {
                if guard.replace(true) {
                    return;
                }
                set_widget(&model.get());
                guard.set(false);
            })
        };
        let model_sub = {
            let push = push.clone();
            Some(model.changed().attach(move || push()))
        };

        // Widget → model (also the submit path; notifies the
        // binder's dirty hook).
        let pull = {
            let model = model.clone();
            let get_widget = get_widget.clone();
            let guard = guard.clone();
            let hook = hook.clone();
            Rc::new(move || {
                if guard.replace(true) {
                    return;
                }
                model.set(get_widget());
                guard.set(false);
                if let Some(hook) = hook.borrow().as_ref() {
                    hook();
                }
            })
        };
        let widget_sub = if live {
            let pull = pull.clone();
            widget_changed.attach(move || pull())
        } else {
            // Staged: the edit lives in the widget; only the
            // binder learns something changed.
            let hook = hook.clone();
            widget_changed.attach(move || {
                if let Some(hook) = hook.borrow().as_ref() {
                    hook();
                }
            })
        };

        // Initial synchronization, guarded: a setter that
        // publishes synchronously must not read back.
        guard.set(true);
        set_widget(&model.get());
        guard.set(false);

        let model_for_get = model.clone();
        Binding {
            get: Rc::new(move || model_for_get.get()),
            widget_get: Some(get_widget),
            push,
            pull,
            model_sub,
            widget_sub: Some(widget_sub),
            validator: None,
            error: Rc::new(RefCell::new(None)),
            hook,
        }
    }

    /// A one-way binding: the model (a [`Property`] or a
    /// [`Computed`]) drives the widget — visibility, enabled
    /// state and action state, where the widget has no change
    /// event to write back from.
    pub fn to_widget<M: Observable<T> + Clone + 'static>(
        model: &M,
        set_widget: impl Fn(&T) + 'static,
    ) -> Binding<T> {
        let model = model.clone();
        let set_widget = Rc::new(set_widget);
        let hook: Hook = Rc::new(RefCell::new(None));

        let push = {
            let model = model.clone();
            let set_widget = set_widget.clone();
            Rc::new(move || set_widget(&model.get()))
        };
        let model_sub = {
            let push = push.clone();
            Some(model.changed().attach(move || push()))
        };
        set_widget(&model.get());

        let model_for_get = model.clone();
        Binding {
            get: Rc::new(move || model_for_get.get()),
            widget_get: None,
            push,
            // No widget event: `DataBinder::submit` has
            // nothing to pull from a one-way binding.
            pull: Rc::new(|| {}),
            model_sub,
            widget_sub: None,
            validator: None,
            error: Rc::new(RefCell::new(None)),
            hook,
        }
    }

    /// A one-way binding from the widget to the model (the
    /// submit direction only).
    pub fn from_widget(
        model: &Property<T>,
        get_widget: impl Fn() -> T + 'static,
        widget_changed: Event,
    ) -> Binding<T> {
        let guard = Rc::new(Cell::new(false));
        let get_widget = Rc::new(get_widget);
        let hook: Hook = Rc::new(RefCell::new(None));

        // Widget → model only: there is no widget setter here,
        // so the reset path is a no-op by construction.
        let push = Rc::new(|| {});
        let pull = {
            let model = model.clone();
            let get_widget = get_widget.clone();
            let guard = guard.clone();
            let hook = hook.clone();
            Rc::new(move || {
                if guard.replace(true) {
                    return;
                }
                model.set(get_widget());
                guard.set(false);
                if let Some(hook) = hook.borrow().as_ref() {
                    hook();
                }
            })
        };
        let widget_sub = {
            let pull = pull.clone();
            widget_changed.attach(move || pull())
        };

        let model_for_get = model.clone();
        Binding {
            get: Rc::new(move || model_for_get.get()),
            widget_get: Some(get_widget),
            push,
            pull,
            model_sub: None,
            widget_sub: Some(widget_sub),
            validator: None,
            error: Rc::new(RefCell::new(None)),
            hook,
        }
    }

    /// Attaches a validator: `DataBinder::validate` runs it
    /// against the model's current value and records the error
    /// (REVIEW: validation lives in the typed adapters, with
    /// per-binding error state).
    pub fn validated(
        mut self,
        validator: impl Fn(&T) -> Result<(), String> + 'static,
    ) -> Binding<T> {
        self.validator = Some(Rc::new(validator));
        self
    }

    /// The validator's last error for this binding (after
    /// [`DataBinder::validate`] has run).
    pub fn error(&self) -> Option<String> {
        self.error.borrow().clone()
    }
}

// ------------------------------------------------------- widget pairs

impl Binding<String> {
    /// Two-way text: `LineEdit::text` / `set_text` /
    /// `text_changed`. A `set_text` failure is ignored — the
    /// backend rejected the string, which the getter will read
    /// back unchanged.
    pub fn text(model: &Property<String>, widget: &LineEdit) -> Binding<String> {
        let reader = widget.clone();
        let writer = widget.clone();
        Binding::two_way(
            model,
            move || reader.text(),
            move |value| {
                let _ = writer.set_text(value);
            },
            widget.text_changed(),
        )
    }
}

impl Binding<bool> {
    /// Two-way checked state: `CheckBox::checked` / `set_checked`
    /// / `checked_changed`.
    pub fn checked(model: &Property<bool>, widget: &CheckBox) -> Binding<bool> {
        let reader = widget.clone();
        let writer = widget.clone();
        Binding::two_way(
            model,
            move || reader.checked(),
            move |value| writer.set_checked(*value),
            widget.checked_changed(),
        )
    }

    /// One-way visibility for any widget (no widget event — the
    /// model drives).
    pub fn visible<M: Observable<bool> + Clone + 'static, W: Widget + Clone + 'static>(
        model: &M,
        widget: &W,
    ) -> Binding<bool> {
        let writer = widget.clone();
        Binding::to_widget(model, move |value| writer.set_visible(*value))
    }

    /// [`checked`](Binding::checked) with staged semantics:
    /// toggles stay in the check box until [`DataBinder::submit`].
    pub fn staged_checked(model: &Property<bool>, widget: &CheckBox) -> Binding<bool> {
        let reader = widget.clone();
        let writer = widget.clone();
        Binding::staged(
            model,
            move || reader.checked(),
            move |value| writer.set_checked(*value),
            widget.checked_changed(),
        )
    }


    /// One-way enabled state for any widget.
    pub fn enabled<M: Observable<bool> + Clone + 'static, W: Widget + Clone + 'static>(
        model: &M,
        widget: &W,
    ) -> Binding<bool> {
        let writer = widget.clone();
        Binding::to_widget(model, move |value| writer.set_enabled(*value))
    }

    /// One-way action state (walk's conditions, typed): the
    /// model drives `Action::set_enabled`.
    pub fn action_enabled<M: Observable<bool> + Clone + 'static>(
        model: &M,
        action: &Action,
    ) -> Binding<bool> {
        let writer = action.clone();
        Binding::to_widget(model, move |value| writer.set_enabled(*value))
    }
}

impl Binding<String> {
    /// [`text`](Binding::text) with staged semantics: edits stay
    /// in the line edit until [`DataBinder::submit`].
    pub fn staged_text(model: &Property<String>, widget: &LineEdit) -> Binding<String> {
        let reader = widget.clone();
        let writer = widget.clone();
        Binding::staged(
            model,
            move || reader.text(),
            move |value| {
                let _ = writer.set_text(value);
            },
            widget.text_changed(),
        )
    }
}

impl Binding<String> {
}

impl Binding<f64> {
    /// [`number`](Binding::number) with staged semantics: edits
    /// stay in the number edit until [`DataBinder::submit`].
    pub fn staged_number(model: &Property<f64>, widget: &NumberEdit) -> Binding<f64> {
        let reader = widget.clone();
        let writer = widget.clone();
        Binding::staged(
            model,
            move || reader.value(),
            move |value| {
                let _ = writer.set_value(*value);
            },
            widget.value_changed(),
        )
    }


    /// Two-way numeric value: `NumberEdit::value` / `set_value` /
    /// `value_changed`.
    pub fn number(model: &Property<f64>, widget: &NumberEdit) -> Binding<f64> {
        let reader = widget.clone();
        let writer = widget.clone();
        Binding::two_way(
            model,
            move || reader.value(),
            move |value| {
                let _ = writer.set_value(*value);
            },
            widget.value_changed(),
        )
    }
}

// ------------------------------------------------------- the binder

struct BinderState {
    dirty: Cell<bool>,
    valid: Cell<bool>,
    errors: RefCell<Vec<String>>,
    changed: Event,
    submitted: Event,
    reset: Event,
}

/// A group coordinator for a set of [`Binding`]s: explicit
/// reset/submit, dirty tracking, validation, and the events an
/// application wires its actions to (REVIEW: start with explicit
/// reset and submit — no walk-style auto-submit timers).
pub struct DataBinder {
    entries: Vec<Rc<dyn BinderEntry>>,
    state: Rc<BinderState>,
}

impl Default for DataBinder {
    fn default() -> Self {
        Self::new()
    }
}

impl DataBinder {
    /// An empty binder.
    pub fn new() -> DataBinder {
        DataBinder {
            entries: Vec::new(),
            state: Rc::new(BinderState {
                dirty: Cell::new(false),
                valid: Cell::new(true),
                errors: RefCell::new(Vec::new()),
                changed: Event::new(),
                submitted: Event::new(),
                reset: Event::new(),
            }),
        }
    }

    /// Adds a binding: the binder owns it from here (its
    /// subscriptions detach when the binder drops), and every
    /// widget-side update marks the binder dirty and publishes
    /// [`changed`](Self::changed).
    pub fn add<T: Clone + PartialEq + 'static>(&mut self, binding: Binding<T>) {
        let state = self.state.clone();
        let hook: Rc<dyn Fn()> = Rc::new(move || {
            state.dirty.set(true);
            state.changed.publish();
        });
        binding.set_hook(hook);
        self.entries.push(Rc::new(binding));
    }

    /// Re-pushes the model into every widget (walk's
    /// `DataBinder.Reset`): for a [`staged`](Binding::staged)
    /// binding this discards the pending edit and restores the
    /// model's last accepted state; a live
    /// [`two_way`](Binding::two_way) binding already matches,
    /// so it just clears the dirty flag.
    pub fn reset(&self) {
        for entry in &self.entries {
            entry.resync();
        }
        self.state.dirty.set(false);
        self.state.reset.publish();
    }

    /// Pulls every widget into the model and revalidates
    /// (walk's `DataBinder.Submit`): for a
    /// [`staged`](Binding::staged) binding this is where the
    /// user's edits arrive — but only when every validator
    /// passes: a rejected submit leaves the model at its last
    /// accepted values. On success the form is clean and
    /// [`submitted`](Self::submitted) publishes; with validation
    /// errors the dirty flag stays set and the errors come back.
    pub fn submit(&self) -> Result<(), Vec<String>> {
        // Validate first, against what the user can see: a
        // rejected submit must leave the model at its last
        // accepted values (REVIEW: staged Accept semantics).
        let errors = self.validate_inner();
        if !errors.is_empty() {
            return Err(errors);
        }
        for entry in &self.entries {
            entry.pull();
        }
        self.state.dirty.set(false);
        self.state.submitted.publish();
        Ok(())
    }

    /// Runs every validator against the current model values.
    /// Returns whether the whole form is valid and refreshes
    /// [`errors`](Self::errors).
    pub fn validate(&self) -> bool {
        self.validate_inner().is_empty()
    }

    fn validate_inner(&self) -> Vec<String> {
        let mut errors = Vec::new();
        for entry in &self.entries {
            if let Err(error) = entry.check() {
                errors.push(error);
            }
        }
        let valid = errors.is_empty();
        if self.state.valid.replace(valid) != valid {
            // Validity is part of "something changed" for the
            // consumer (an action gated on `validate`).
            self.state.changed.publish();
        }
        *self.state.errors.borrow_mut() = errors.clone();
        errors
    }

    /// The current validator errors (runs validation first).
    pub fn errors(&self) -> Vec<String> {
        self.validate_inner()
    }

    /// Whether every validator passes (runs validation first).
    pub fn is_valid(&self) -> bool {
        self.validate_inner().is_empty()
    }

    /// Whether any widget-side change happened since the last
    /// successful submit or reset.
    pub fn dirty(&self) -> bool {
        self.state.dirty.get()
    }

    /// Published on any widget-side change and on validity
    /// flips — wire it to re-run [`validate`](Self::validate)
    /// and gate an action (REVIEW: computed action state).
    pub fn changed(&self) -> Event {
        self.state.changed.clone()
    }

    /// Convenience for [`changed`](Self::changed).
    pub fn on_changed<F: Fn() + 'static>(&self, handler: F) {
        self.state.changed.attach(handler);
    }

    /// Published after a successful [`submit`](Self::submit).
    pub fn submitted(&self) -> Event {
        self.state.submitted.clone()
    }

    /// Convenience for [`submitted`](Self::submitted).
    pub fn on_submitted<F: Fn() + 'static>(&self, handler: F) {
        self.state.submitted.attach(handler);
    }

    /// Published after [`reset`](Self::reset).
    pub fn reset_event(&self) -> Event {
        self.state.reset.clone()
    }

    /// Convenience for [`reset_event`](Self::reset_event).
    pub fn on_reset<F: Fn() + 'static>(&self, handler: F) {
        self.state.reset.attach(handler);
    }
}

impl Drop for DataBinder {
    fn drop(&mut self) {
        // Dropping the entries drops each `Binding`, whose own
        // `Drop` detaches both directions — a dead binding never
        // runs again (REVIEW: destruction/detachment).
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A fake widget slot: a value, a change event that publishes
    /// synchronously from the setter (as real widgets do), and a
    /// count of setter calls — the evidence for suppression and
    /// deduplication. No window is created.
    struct Slot<T> {
        value: RefCell<T>,
        changed: Event,
        sets: Cell<usize>,
    }

    impl<T: Clone + PartialEq> Slot<T> {
        fn new(initial: T) -> Rc<Slot<T>> {
            Rc::new(Slot {
                value: RefCell::new(initial),
                changed: Event::new(),
                sets: Cell::new(0),
            })
        }

        /// The binding's setter: stores and publishes (the
        /// synchronous feedback path).
        fn set(&self, value: &T) {
            self.value.replace(value.clone());
            self.sets.set(self.sets.get() + 1);
            self.changed.publish();
        }

        /// A user edit: changes the value and publishes without
        /// counting as a binding-driven set.
        fn edit(&self, value: T) {
            self.value.replace(value);
            self.changed.publish();
        }

        fn get(&self) -> T {
            self.value.borrow().clone()
        }

        fn changed(&self) -> Event {
            self.changed.clone()
        }
    }

    #[test]
    fn initial_sync_and_feedback_are_suppressed() {
        let model = Property::new("start".to_string());
        let slot = Slot::new(String::new());
        let _binding = Binding::two_way(
            &model,
            {
                let slot = slot.clone();
                move || slot.get()
            },
            {
                let slot = slot.clone();
                move |value| slot.set(value)
            },
            slot.changed(),
        );
        assert_eq!(slot.get(), "start", "the model's value reaches the widget");
        assert_eq!(slot.sets.get(), 1, "one setter call at bind time");

        // Model → widget: one set, and the synchronous publish
        // inside the setter must not loop back (the guard).
        model.set("model".to_string());
        assert_eq!(slot.get(), "model");
        assert_eq!(slot.sets.get(), 2, "one set per change, no feedback loop");

        // Widget → model: the write-back publishes the model
        // change while the guard is still held, so the widget
        // is not set again.
        slot.edit("typed".to_string());
        assert_eq!(model.get(), "typed", "the widget reaches the model");
        assert_eq!(slot.sets.get(), 2, "no write-back set");

        // Equal values are deduplicated by the property.
        model.set("typed".to_string());
        assert_eq!(slot.sets.get(), 2, "an equal model set publishes nothing");
    }

    #[test]
    fn dropping_a_binding_detaches_both_directions() {
        let model = Property::new("one".to_string());
        let slot = Slot::new(String::new());
        let binding = Binding::two_way(
            &model,
            {
                let slot = slot.clone();
                move || slot.get()
            },
            {
                let slot = slot.clone();
                move |value| slot.set(value)
            },
            slot.changed(),
        );
        drop(binding);

        // Neither direction runs any more (REVIEW: destruction
        // and detachment — a dead binding never fires). The
        // initial sync had put "one" in the slot.
        model.set("after model death".to_string());
        assert_eq!(slot.get(), "one", "the model must not reach the widget");
        slot.edit("after widget death".to_string());
        assert_eq!(
            model.get(),
            "after model death",
            "the widget must not reach the model"
        );
    }

    #[test]
    fn binder_reset_submit_and_dirty() {
        let model = Property::new("one".to_string());
        let slot = Slot::new(String::new());
        let mut binder = DataBinder::new();
        binder.add(Binding::two_way(
            &model,
            {
                let slot = slot.clone();
                move || slot.get()
            },
            {
                let slot = slot.clone();
                move |value| slot.set(value)
            },
            slot.changed(),
        ));

        let resets = Rc::new(Cell::new(0));
        let submits = Rc::new(Cell::new(0));
        binder.on_reset({
            let resets = resets.clone();
            move || resets.set(resets.get() + 1)
        });
        binder.on_submitted({
            let submits = submits.clone();
            move || submits.set(submits.get() + 1)
        });

        assert!(!binder.dirty(), "a fresh binder is clean");
        // A live two-way binding keeps the model and the widget
        // together — the widget edit IS a model edit.
        slot.edit("two".to_string());
        assert!(binder.dirty(), "a widget edit marks it dirty");
        assert_eq!(model.get(), "two", "live bindings write back immediately");

        binder.submit().expect("a valid form submits");
        assert_eq!(submits.get(), 1, "submit publishes");
        assert!(!binder.dirty(), "a successful submit clears dirty");

        slot.edit("three".to_string());
        assert!(binder.dirty());
        binder.reset();
        assert_eq!(resets.get(), 1, "reset publishes");
        assert!(!binder.dirty(), "reset clears dirty");
        assert_eq!(slot.get(), model.get(), "after reset the widget shows the model");
    }

    #[test]
    fn validation_gates_an_action() {
        let model = Property::new("42".to_string());
        let slot = Slot::new(String::new());
        let mut binder = DataBinder::new();
        binder.add(
            Binding::two_way(
                &model,
                {
                    let slot = slot.clone();
                    move || slot.get()
                },
                {
                    let slot = slot.clone();
                    move |value| slot.set(value)
                },
                slot.changed(),
            )
            .validated(|text| {
                text.parse::<f64>()
                    .map(|_| ())
                    .map_err(|_| format!("not a number: {text}"))
            }),
        );
        assert!(binder.validate(), "42 parses");
        assert!(binder.errors().is_empty());

        // The review's shape: an action whose enabled state
        // follows the binder's validity through `changed`.
        let action = Action::new();
        action.set_enabled(binder.validate());
        let binder = Rc::new(binder);
        {
            let binder_for_handler = binder.clone();
            binder.on_changed({
                let action = action.clone();
                move || action.set_enabled(binder_for_handler.validate())
            });
        }

        slot.edit("abc".to_string());
        assert!(!action.enabled(), "invalid input disables the action");
        assert_eq!(binder.errors().len(), 1, "the error names the value");
        assert!(binder.errors()[0].contains("abc"));

        slot.edit("7".to_string());
        assert!(action.enabled(), "valid input re-enables it");
        assert!(binder.submit().is_ok(), "submit succeeds on a valid form");
    }

    #[test]
    fn computed_follows_its_sources() {
        let a = Property::new(1);
        let b = Property::new(2);
        let fired = Rc::new(Cell::new(0));
        let sum = Computed::new(&[a.changed(), b.changed()], {
            let a = a.clone();
            let b = b.clone();
            move || a.get() + b.get()
        });
        sum.changed().attach({
            let fired = fired.clone();
            move || fired.set(fired.get() + 1)
        });
        assert_eq!(sum.get(), 3, "the initial compute");

        a.set(10);
        assert_eq!(sum.get(), 12, "a source change recomputes");
        assert_eq!(fired.get(), 1, "and publishes");

        b.set(5);
        assert_eq!(sum.get(), 15);
        assert_eq!(fired.get(), 2);
    }

    #[test]
    fn one_way_bindings_drive_the_widget() {
        let model = Property::new(true);
        let slot = Slot::new(false);
        let _binding = Binding::to_widget(&model, {
            let slot = slot.clone();
            move |value| slot.set(value)
        });
        assert!(slot.get(), "the initial push");
        model.set(false);
        assert!(!slot.get(), "the model keeps driving");
        // No widget event exists for one-way slots: editing the
        // widget is not pulled anywhere (there is no pull).
        slot.edit(true);
        assert!(!model.get(), "one-way bindings do not write back");
    }

    #[test]
    fn from_widget_writes_back_live_and_submit_cleans() {
        let model = Property::new("initial".to_string());
        let slot = Slot::new(String::new());
        let mut binder = DataBinder::new();
        binder.add(Binding::from_widget(
            &model,
            {
                let slot = slot.clone();
                move || slot.get()
            },
            slot.changed(),
        ));
        slot.edit("typed".to_string());
        assert_eq!(model.get(), "typed", "the widget direction is live");
        assert!(binder.dirty(), "the edit marked the binder dirty");
        binder.submit().expect("submit");
        assert!(!binder.dirty(), "submit cleans the form");
    }

    #[test]
    fn staged_edits_wait_for_submit_and_reset_restores() {
        let model = Property::new("original".to_string());
        let slot = Slot::new(String::new());
        let mut binder = DataBinder::new();
        binder.add(Binding::staged(
            &model,
            {
                let slot = slot.clone();
                move || slot.get()
            },
            {
                let slot = slot.clone();
                move |value| slot.set(value)
            },
            slot.changed(),
        ));
        assert_eq!(slot.get(), "original", "the model's state is pushed initially");
        assert!(!binder.dirty());

        // The user edits: the value stays in the widget.
        slot.edit("typed".to_string());
        assert_eq!(slot.get(), "typed");
        assert_eq!(model.get(), "original", "the model is untouched until submit");
        assert!(binder.dirty(), "the edit is tracked");

        // Cancel: reset restores the model's last accepted state.
        binder.reset();
        assert_eq!(slot.get(), "original", "reset discards the pending edit");
        assert!(!binder.dirty());

        // Accept: the edit reaches the model on submit.
        slot.edit("accepted".to_string());
        binder.submit().expect("a valid form submits");
        assert_eq!(model.get(), "accepted", "submit pulls the staged edit");
        assert!(!binder.dirty());
    }

    #[test]
    fn staged_validation_sees_the_pending_widget_value() {
        let model = Property::new("42".to_string());
        let slot = Slot::new(String::new());
        let mut binder = DataBinder::new();
        binder.add(
            Binding::staged(
                &model,
                {
                    let slot = slot.clone();
                    move || slot.get()
                },
                {
                    let slot = slot.clone();
                    move |value| slot.set(value)
                },
                slot.changed(),
            )
            .validated(|text| {
                text.parse::<f64>()
                    .map(|_| ())
                    .map_err(|_| format!("not a number: {text}"))
            }),
        );
        // The pending edit is invalid even though the model
        // still holds the last accepted value — validation reads
        // the widget (REVIEW: gating on what the user sees).
        slot.edit("abc".to_string());
        assert!(!binder.validate(), "the stale model must not mask the bad edit");
        assert_eq!(binder.errors().len(), 1);
        assert!(binder.submit().is_err(), "submit refuses the invalid edit");
        assert_eq!(model.get(), "42", "the model keeps the accepted value");
    }
}
