//! Linux implementation of the platform layer: GTK 4.
//!
//! Following walk's `multiplatform.md`: walk's own layout engine
//! places children into a `GtkFixed` container (positions and sizes
//! are ours, so forms behave exactly as on Windows), measurement
//! comes from GTK itself (so text uses the platform font), and
//! [`dpi`] is 96, which makes native pixels equal 1/96 inch units.
//!
//! GTK has no resize message, so a tick callback watches the form's
//! fixed container and schedules a layout pass when its allocation
//! changes — the counterpart of `WM_WINDOWPOSCHANGED`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Button, Fixed, Label, Window};

use super::{Measure, NativeId, lookup};
use crate::core::{Core, Kind};
use crate::error::{Error, Result};
use crate::geometry::{Rectangle, Size};
use crate::layout::Orientation;

thread_local! {
    /// Strong references: a native widget lives until `destroy`
    /// removes it, mirroring the lifetime of native windows on
    /// Windows, together with the backend-side state each widget
    /// needs.
    static WIDGETS: RefCell<HashMap<NativeId, Native>> = RefCell::new(HashMap::new());

    /// The next widget id. Backends choose their own id scheme;
    /// Windows uses the HWND itself.
    static NEXT_ID: Cell<NativeId> = const { Cell::new(1) };

    /// The message loop, while `run_message_loop` is active.
    static MAIN_LOOP: RefCell<Option<glib::MainLoop>> = const { RefCell::new(None) };

    /// The exit code for the message loop, plus whether an exit was
    /// requested — also before the loop started, like a queued
    /// `WM_QUIT` on Windows.
    static EXIT_REQUESTED: Cell<Option<i32>> = const { Cell::new(None) };

    /// Ranges of progress bars: GTK progress bars only know a
    /// fraction, so walk's min/max live here.
    static PROGRESS_RANGE: RefCell<HashMap<NativeId, (i32, i32)>> =
        RefCell::new(HashMap::new());
}

fn init() -> Result<()> {
    static DONE: OnceLock<std::result::Result<(), String>> = OnceLock::new();
    DONE.get_or_init(|| gtk4::init().map_err(|e| e.to_string()))
        .clone()
        .map_err(|e| Error::Platform(format!("gtk4::init: {e}")))
}

/// A native widget and its backend-side state.
struct Native {
    widget: gtk4::Widget,
    /// The `toggled` handler of a check box. It models user
    /// interaction — raising `clicked` as well, like `BN_CLICKED` on
    /// Windows — so it is blocked while the program changes the
    /// state through `set_checked`.
    toggled: Option<glib::SignalHandlerId>,
    /// The `value-changed` handler of a slider: user drags raise
    /// `value_changed`, programmatic `set_value` are suppressed and
    /// announced by the portable side instead.
    value_changed: Option<glib::SignalHandlerId>,
}

fn widget(id: NativeId) -> Result<gtk4::Widget> {
    WIDGETS.with(|widgets| {
        widgets
            .borrow()
            .get(&id)
            .map(|native| native.widget.clone())
    })
    .ok_or_else(|| Error::Invalid(format!("unknown native widget {id}")))
}

fn next_id() -> NativeId {
    NEXT_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

pub(crate) fn create_widget(
    kind: Kind,
    parent: Option<NativeId>,
    title: &str,
    orientation: Orientation,
) -> Result<NativeId> {
    init()?;
    let id = next_id();

    let (created, toggled, value_changed): (
        gtk4::Widget,
        Option<glib::SignalHandlerId>,
        Option<glib::SignalHandlerId>,
    ) = match kind {
        Kind::MainWindow => {
            let window = Window::new();
            window.set_title(Some(title));

            // A GTK window has a single child; walk's layout engine
            // places the form's children in this fixed container.
            let fixed = Fixed::new();
            window.set_child(Some(&fixed));
            relayout_on_resize(&fixed, id);

            // Closing the window ends the message loop, as
            // `WM_DESTROY -> PostQuitMessage` does on Windows. The
            // widget reference is dropped here so that the later
            // `destroy` from `Core::drop` is a no-op.
            let _ = window.connect_close_request(move |_| {
                WIDGETS.with(|widgets| widgets.borrow_mut().remove(&id));
                if let Some(main_loop) = MAIN_LOOP.with(|main| main.borrow().clone()) {
                    main_loop.quit();
                }
                glib::Propagation::Proceed
            });
            (window.upcast(), None, None)
        }
        Kind::Composite => (Fixed::new().upcast(), None, None),
        Kind::Label => (Label::new(Some(title)).upcast(), None, None),
        Kind::LineEdit => {
            let entry = gtk4::Entry::new();
            // The `changed` signal fires for user edits and for
            // `set_text`, as `EN_CHANGE` does on Windows.
            let _ = entry.connect_changed(move |_| {
                if let Some(core) = lookup(id) {
                    core.raise_text_changed();
                }
            });
            (entry.upcast(), None, None)
        }
        Kind::ProgressBar => (gtk4::ProgressBar::new().upcast(), None, None),
        Kind::Slider => {
            let gtk_orientation = match orientation {
                Orientation::Horizontal => gtk4::Orientation::Horizontal,
                Orientation::Vertical => gtk4::Orientation::Vertical,
            };
            let scale = gtk4::Scale::with_range(gtk_orientation, 0.0, 100.0, 1.0);
            // User drags raise the portable event; set_value blocks
            // this handler and publishes itself, like walk.
            let value_changed = scale.connect_value_changed(move |_| {
                if let Some(core) = lookup(id) {
                    core.raise_value_changed();
                }
            });
            (scale.upcast(), None, Some(value_changed))
        }
        Kind::PushButton => {
            let button = Button::with_label(title);
            // The handler resolves the widget's core through the
            // registry when it fires; the core exists by then.
            let _ = button.connect_clicked(move |_| {
                if let Some(core) = lookup(id) {
                    core.raise_clicked();
                }
            });
            (button.upcast(), None, None)
        }
        Kind::CheckBox => {
            let check = gtk4::CheckButton::new();
            // Like `BN_CLICKED` on Windows, a user change raises the
            // state event first, then the click. The handler is
            // blocked during `set_checked`, so programmatic changes
            // raise neither.
            let toggled = check.connect_toggled(move |_| {
                if let Some(core) = lookup(id) {
                    core.raise_checked_changed();
                    core.raise_clicked();
                }
            });
            (check.upcast(), Some(toggled), None)
        }
    };

    if let Some(parent_id) = parent {
        let parent_widget = widget(parent_id)?;
        // A form's children live in the form's fixed container.
        let container: gtk4::Widget = match parent_widget.clone().downcast::<Window>() {
            Ok(window) => window
                .child()
                .ok_or_else(|| Error::Invalid("window without child".into()))?,
            Err(other) => other,
        };
        let fixed = container
            .downcast::<Fixed>()
            .map_err(|_| Error::Invalid("parent is not a fixed container".into()))?;
        fixed.put(&created, 0.0, 0.0);
    }

    WIDGETS.with(|widgets| {
        widgets.borrow_mut().insert(id, Native {
            widget: created,
            toggled,
            value_changed,
        });
    });
    Ok(id)
}

/// Schedules a layout pass for the form: deferred on the main loop,
/// so nothing is laid out from inside GTK's own frame clock.
fn schedule_layout(id: NativeId) {
    glib::idle_add_local(move || {
        if let Some(core) = lookup(id) {
            crate::layout::start_layout(&core);
        }
        glib::ControlFlow::Break
    });
}

/// Lays the form out when it appears and whenever it is resized.
///
/// The map counterpart is walk's `WM_WINDOWPOSCHANGED` handling of
/// `SWP_SHOWWINDOW`; GTK has no resize message, so a tick callback
/// watches the fixed container's allocation.
fn relayout_on_resize(fixed: &Fixed, id: NativeId) {
    let _ = fixed.connect_map(move |_| schedule_layout(id));

    let last = Rc::new(Cell::new((0, 0)));
    let pending = Rc::new(Cell::new(false));

    let last_tick = last.clone();
    let pending_tick = pending.clone();
    let tick_id = fixed.add_tick_callback(move |fixed: &Fixed, _| {
        let size = (fixed.width(), fixed.height());
        if size != last_tick.get() {
            last_tick.set(size);
            if !pending_tick.replace(true) {
                let pending_idle = pending_tick.clone();
                glib::idle_add_local(move || {
                    pending_idle.set(false);
                    if let Some(core) = lookup(id) {
                        crate::layout::start_layout(&core);
                    }
                    glib::ControlFlow::Break
                });
            }
        }
        glib::ControlFlow::Continue
    });
    // Keep the callback registered for the lifetime of the widget;
    // dropping the id would remove it.
    std::mem::forget(tick_id);
}

pub(crate) fn destroy(id: NativeId) {
    let Some(native) = WIDGETS.with(|widgets| widgets.borrow_mut().remove(&id)) else {
        return;
    };
    let widget = native.widget;
    if let Ok(window) = widget.clone().downcast::<Window>() {
        window.destroy();
    } else if widget.parent().is_some() {
        // Children are unparented with their container; only do it
        // when still attached.
        widget.unparent();
    }
}

pub(crate) fn show(id: NativeId, visible: bool) {
    if let Ok(widget) = widget(id) {
        widget.set_visible(visible);
    }
}

pub(crate) fn set_enabled(id: NativeId, enabled: bool) {
    if let Ok(widget) = widget(id) {
        widget.set_sensitive(enabled);
    }
}

pub(crate) fn checked(id: NativeId) -> bool {
    widget(id)
        .ok()
        .and_then(|widget| widget.downcast::<gtk4::CheckButton>().ok())
        .is_some_and(|check| check.is_active())
}

pub(crate) fn set_checked(id: NativeId, value: bool) {
    let changed = WIDGETS.with(|widgets| {
        let map = widgets.borrow();
        let Some(native) = map.get(&id) else {
            return false;
        };
        let Ok(check) = native.widget.clone().downcast::<gtk4::CheckButton>() else {
            return false;
        };
        if check.is_active() == value {
            return false;
        }
        // The toggled handler models user interaction; block it while
        // the program changes the state, and announce the change once
        // below, like walk's SetChecked.
        if let Some(toggled) = &native.toggled {
            check.block_signal(toggled);
        }
        check.set_active(value);
        if let Some(toggled) = &native.toggled {
            check.unblock_signal(toggled);
        }
        true
    });
    if changed
        && let Some(core) = lookup(id)
    {
        core.raise_checked_changed();
    }
}

pub(crate) fn set_read_only(id: NativeId, read_only: bool) -> Result<()> {
    let widget = widget(id)?;
    let entry = widget
        .downcast::<gtk4::Entry>()
        .map_err(|_| Error::Unsupported("set_read_only on a non-entry"))?;
    entry.set_editable(!read_only);
    Ok(())
}

pub(crate) fn read_only(id: NativeId) -> bool {
    widget(id)
        .ok()
        .and_then(|widget| widget.downcast::<gtk4::Entry>().ok())
        .is_some_and(|entry| !entry.is_editable())
}

/// The kind of a range widget, from the registry.
fn kind_of(id: NativeId) -> Option<Kind> {
    lookup(id).map(|core| core.kind)
}

/// Runs `f` with the slider of `id`, blocking its value-changed
/// handler around the call: programmatic changes are announced by
/// the portable side, not by GTK, exactly once.
fn with_value_changed_blocked(id: NativeId, f: impl FnOnce(&gtk4::Scale)) {
    WIDGETS.with(|widgets| {
        let map = widgets.borrow();
        let Some(native) = map.get(&id) else {
            return;
        };
        let Ok(scale) = native.widget.clone().downcast::<gtk4::Scale>() else {
            return;
        };
        if let Some(handler) = &native.value_changed {
            scale.block_signal(handler);
        }
        f(&scale);
        if let Some(handler) = &native.value_changed {
            scale.unblock_signal(handler);
        }
    });
}

pub(crate) fn set_range(id: NativeId, min: i32, max: i32) {
    match kind_of(id) {
        Some(Kind::Slider) => with_value_changed_blocked(id, |scale| {
            scale.set_range(min as f64, max as f64);
        }),
        Some(Kind::ProgressBar) => {
            PROGRESS_RANGE.with(|ranges| ranges.borrow_mut().insert(id, (min, max)));
        }
        None | Some(_) => {}
    }
}

pub(crate) fn range(id: NativeId) -> (i32, i32) {
    match kind_of(id) {
        Some(Kind::Slider) => widget(id)
            .ok()
            .and_then(|widget| widget.downcast::<gtk4::Scale>().ok())
            .map(|scale| {
                let adjustment = scale.adjustment();
                (
                    adjustment.lower().round() as i32,
                    adjustment.upper().round() as i32,
                )
            })
            .unwrap_or((0, 100)),
        Some(Kind::ProgressBar) => PROGRESS_RANGE
            .with(|ranges| ranges.borrow().get(&id).copied())
            .unwrap_or((0, 100)),
        None | Some(_) => (0, 0),
    }
}

pub(crate) fn set_value(id: NativeId, value: i32) {
    match kind_of(id) {
        Some(Kind::Slider) => with_value_changed_blocked(id, |scale| {
            scale.set_value(value as f64);
        }),
        Some(Kind::ProgressBar) => {
            let (min, max) = range(id);
            let span = max - min;
            let fraction = if span <= 0 {
                0.0
            } else {
                ((value - min) as f64 / f64::from(span)).clamp(0.0, 1.0)
            };
            if let Ok(widget) = widget(id)
                && let Ok(bar) = widget.downcast::<gtk4::ProgressBar>()
            {
                bar.set_fraction(fraction);
            }
        }
        None | Some(_) => {}
    }
}

pub(crate) fn value(id: NativeId) -> i32 {
    match kind_of(id) {
        Some(Kind::Slider) => widget(id)
            .ok()
            .and_then(|widget| widget.downcast::<gtk4::Scale>().ok())
            .map(|scale| scale.value().round() as i32)
            .unwrap_or(0),
        Some(Kind::ProgressBar) => {
            let (min, max) = range(id);
            let span = max - min;
            if span <= 0 {
                return min;
            }
            let fraction = widget(id)
                .ok()
                .and_then(|widget| widget.downcast::<gtk4::ProgressBar>().ok())
                .map(|bar| bar.fraction())
                .unwrap_or(0.0);
            min + (fraction * f64::from(span)).round() as i32
        }
        None | Some(_) => 0,
    }
}

pub(crate) fn set_text(id: NativeId, text: &str) -> Result<()> {
    let widget = widget(id)?;
    if let Ok(label) = widget.clone().downcast::<Label>() {
        label.set_text(text);
        Ok(())
    } else if let Ok(button) = widget.clone().downcast::<Button>() {
        button.set_label(text);
        Ok(())
    } else if let Ok(entry) = widget.clone().downcast::<gtk4::Entry>() {
        entry.set_text(text);
        Ok(())
    } else if let Ok(check) = widget.downcast::<gtk4::CheckButton>() {
        // GtkCheckButton is not a GtkButton in GTK 4; it has its
        // own label property.
        check.set_label(Some(text));
        Ok(())
    } else {
        Err(Error::Unsupported("set_text on this widget"))
    }
}

pub(crate) fn set_title(id: NativeId, title: &str) -> Result<()> {
    let widget = widget(id)?;
    let window = widget
        .downcast::<Window>()
        .map_err(|_| Error::Unsupported("set_title on a non-window"))?;
    window.set_title(Some(title));
    Ok(())
}

pub(crate) fn get_text(id: NativeId) -> String {
    let Ok(widget) = widget(id) else {
        return String::new();
    };
    if let Ok(label) = widget.clone().downcast::<Label>() {
        label.text().to_string()
    } else if let Ok(button) = widget.clone().downcast::<Button>() {
        button.label().map(|label| label.to_string()).unwrap_or_default()
    } else if let Ok(entry) = widget.clone().downcast::<gtk4::Entry>() {
        entry.text().to_string()
    } else if let Ok(check) = widget.clone().downcast::<gtk4::CheckButton>() {
        check.label().map(|label| label.to_string()).unwrap_or_default()
    } else if let Ok(window) = widget.downcast::<Window>() {
        window.title().map(|title| title.to_string()).unwrap_or_default()
    } else {
        String::new()
    }
}

pub(crate) fn set_bounds(id: NativeId, bounds: Rectangle) {
    let Ok(widget) = widget(id) else {
        return;
    };
    widget.set_size_request(bounds.width, bounds.height);
    if let Some(parent) = widget.parent()
        && let Ok(fixed) = parent.downcast::<Fixed>()
    {
        fixed.move_(&widget, bounds.x as f64, bounds.y as f64);
    }
}

pub(crate) fn set_size_pixels(id: NativeId, size: Size) {
    let Ok(widget) = widget(id) else {
        return;
    };
    if let Ok(window) = widget.clone().downcast::<Window>() {
        // GTK sizes are content sizes; the window manager decides on
        // the frame, which walk's outer-size concept cannot express
        // on this platform (see multiplatform.md).
        window.set_default_size(size.width, size.height);
    } else {
        widget.set_size_request(size.width, size.height);
    }
}

pub(crate) fn client_size(id: NativeId) -> Size {
    let Ok(widget) = widget(id) else {
        return Size::default();
    };
    if let Ok(window) = widget.clone().downcast::<Window>() {
        match window.child() {
            Some(child) => Size::new(child.width(), child.height()),
            None => Size::default(),
        }
    } else {
        Size::new(widget.width(), widget.height())
    }
}

pub(crate) fn dpi(_id: NativeId) -> u32 {
    // On Linux the toolkit works in logical pixels; walk's proposal
    // is DPI() == 96 there, which makes Pixel values equal the 1/96"
    // values.
    96
}

/// GTK decides the frame itself, so the content size is the best a
/// window can ask for (see `set_size_pixels`).
pub(crate) fn outer_size_from_client(_id: NativeId, client: Size) -> Size {
    client
}

pub(crate) fn measure(core: &Core) -> Measure {
    let Ok(widget) = widget(core.id) else {
        return Measure::default();
    };
    // The previous layout pass set an explicit size request; forget
    // it first, or GTK would measure our own last answer instead of
    // the content.
    widget.set_size_request(-1, -1);
    let (min_w, ideal_w, _, _) = widget.measure(gtk4::Orientation::Horizontal, -1);
    let (min_h, ideal_h, _, _) = widget.measure(gtk4::Orientation::Vertical, -1);
    Measure {
        min: Size::new(min_w, min_h),
        ideal: Size::new(ideal_w, ideal_h),
    }
}

pub(crate) fn run_message_loop() -> Result<i32> {
    if let Some(code) = EXIT_REQUESTED.with(|exit| exit.take()) {
        // An exit was requested before the loop started.
        return Ok(code);
    }

    let main_loop = glib::MainLoop::new(None, false);
    MAIN_LOOP.with(|main| *main.borrow_mut() = Some(main_loop.clone()));
    main_loop.run();
    MAIN_LOOP.with(|main| *main.borrow_mut() = None);
    Ok(EXIT_REQUESTED.with(|exit| exit.take()).unwrap_or(0))
}

pub(crate) fn post_quit(exit_code: i32) {
    EXIT_REQUESTED.with(|exit| exit.set(Some(exit_code)));
    if let Some(main_loop) = MAIN_LOOP.with(|main| main.borrow().clone()) {
        main_loop.quit();
    }
}

pub(crate) fn set_active_form(_id: NativeId) {
    // Dialog key handling (IsDialogMessage) is a Win32 concept; GTK
    // navigates focus natively.
}

pub(crate) fn focus_first_tabstop(id: NativeId) {
    if let Ok(widget) = widget(id) {
        let _ = widget.child_focus(gtk4::DirectionType::TabForward);
    }
}
