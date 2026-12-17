//! The widget object model, port of walk's `WindowBase`/`WidgetBase`/
//! `ContainerBase` hierarchy.
//!
//! Every widget is a cheap `Rc` handle around a shared [`Core`] that
//! carries the state common to all widgets: the native id, the parent and
//! children links, geometry, visibility, and the event publishers. The
//! public wrapper types (`Label`, `PushButton`, ...) are nominal: their
//! methods only expose what walk exposes for the corresponding Go type.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::error::Result;
use crate::event::Event;
use crate::geometry::{Alignment2D, Margins, Rectangle, Size};
use crate::layout::BoxLayout;
use crate::sys;

/// What a widget is. The platform layer uses it to pick the native
/// class, the layout engine to pick size hints, and dispatch to pick
/// the meaning of native notifications.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Label,
    PushButton,
    CheckBox,
    LineEdit,
    ProgressBar,
    Slider,
    GroupBox,
    Composite,
    MainWindow,
}

impl Kind {
    /// Containers hold children and may carry a [`BoxLayout`].
    pub fn is_container(self) -> bool {
        matches!(
            self,
            Kind::GroupBox | Kind::Composite | Kind::MainWindow
        )
    }
}

/// Geometry of a widget, in native pixels. Port of walk's `Geometry`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Geometry {
    pub alignment: Alignment2D,
    /// User-set minimum outer size, from `set_min_max_size`. Zero means
    /// no minimum.
    pub min_size: Size,
    /// User-set maximum outer size. Zero means no maximum.
    pub max_size: Size,
    /// Current bounds, relative to the parent's client area.
    pub bounds: Rectangle,
    /// Current client size, for containers.
    pub client_size: Size,
}

/// State shared by all widgets. See the module docs.
///
/// The struct is public only so that it can appear in the [`Widget`]
/// trait's signature; its fields and construction are crate-internal.
pub struct Core {
    /// Opaque native reference (HWND, GtkWidget pointer, ...).
    pub(crate) id: sys::NativeId,
    pub(crate) kind: Kind,
    /// Parent link. Weak, so that the tree is owned top-down and the
    /// registry (which holds weak references) cannot form cycles.
    pub(crate) parent: RefCell<Weak<Core>>,
    /// Children, for containers. Owns them: a widget lives as long as
    /// its parent or any user handle.
    pub(crate) children: RefCell<Vec<Rc<Core>>>,
    /// Layout of a container.
    pub(crate) layout: RefCell<Option<Rc<BoxLayout>>>,
    pub(crate) geometry: RefCell<Geometry>,
    pub(crate) visible: Cell<bool>,
    pub(crate) enabled: Cell<bool>,
    pub(crate) always_consume_space: Cell<bool>,
    /// Orientation of orientation-sensitive widgets (the slider);
    /// also decides their layout flags.
    pub(crate) orientation: Cell<crate::layout::Orientation>,
    /// Insets of the layout area inside the widget, in native
    /// pixels: a group box lays its children out below its title
    /// (walk's `compositePos`). Zero for everything else.
    pub(crate) layout_inset: Cell<Margins>,
    /// Re-entrancy guard for the form layout pass: growing the window
    /// from inside a layout pass sends a nested resize message, which
    /// must not start a second pass.
    pub(crate) in_layout: Cell<bool>,
    /// Published when the widget's text changes (labels, and later
    /// edit controls).
    pub(crate) text_changed: Event,
    /// Published when a button is clicked.
    pub(crate) clicked: Event,
    /// Published when a check box's state changes — by the user or
    /// by `set_checked`.
    pub(crate) checked_changed: Event,
    /// Published when a slider's value changes — by the user or by
    /// `set_value`.
    pub(crate) value_changed: Event,
}

impl Core {
    pub(crate) fn new(id: sys::NativeId, kind: Kind, visible: bool) -> Rc<Core> {
        Rc::new(Core {
            id,
            kind,
            parent: RefCell::new(Weak::new()),
            children: RefCell::new(Vec::new()),
            layout: RefCell::new(None),
            geometry: RefCell::new(Geometry::default()),
            visible: Cell::new(visible),
            enabled: Cell::new(true),
            always_consume_space: Cell::new(false),
            orientation: Cell::new(crate::layout::Orientation::Horizontal),
            layout_inset: Cell::new(Margins::default()),
            in_layout: Cell::new(false),
            text_changed: Event::new(),
            clicked: Event::new(),
            checked_changed: Event::new(),
            value_changed: Event::new(),
        })
    }

    /// Whether this core is a container that participates in its
    /// parent's layout. A container without a layout is excluded, as in
    /// walk: its children keep the bounds the program gave them.
    pub(crate) fn has_layout(&self) -> bool {
        self.kind.is_container() && self.layout.borrow().is_some()
    }

    pub(crate) fn raise_clicked(&self) {
        self.clicked.publish();
    }

    pub(crate) fn raise_text_changed(&self) {
        self.text_changed.publish();
    }

    pub(crate) fn raise_checked_changed(&self) {
        self.checked_changed.publish();
    }

    pub(crate) fn raise_value_changed(&self) {
        self.value_changed.publish();
    }

    /// A detached core for layout algorithm tests; never registered.
    #[cfg(test)]
    pub(crate) fn fake() -> Core {
        Core {
            id: 0,
            kind: Kind::Label,
            parent: RefCell::new(Weak::new()),
            children: RefCell::new(Vec::new()),
            layout: RefCell::new(None),
            geometry: RefCell::new(Geometry::default()),
            visible: Cell::new(true),
            enabled: Cell::new(true),
            always_consume_space: Cell::new(false),
            orientation: Cell::new(crate::layout::Orientation::Horizontal),
            layout_inset: Cell::new(Margins::default()),
            in_layout: Cell::new(false),
            text_changed: Event::new(),
            clicked: Event::new(),
            checked_changed: Event::new(),
            value_changed: Event::new(),
        }
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        // Unregister first: the native window may send messages while
        // it is destroyed, and they must fall through to the default
        // handling now that the widget state is gone.
        sys::unregister(self.id);
        sys::destroy(self.id);
    }
}

/// Applies bounds to a widget: skips unchanged bounds and clamps
/// non-positive sizes. A layout pass over a container that is not
/// allocated yet can transiently produce negative extents, and the
/// backends react differently to them — GTK logs a critical,
/// Win32 silently ignores them — so no invalid size ever crosses
/// the platform seam.
pub(crate) fn apply_bounds(core: &Rc<Core>, bounds: Rectangle) {
    let bounds = Rectangle::new(
        bounds.x,
        bounds.y,
        bounds.width.max(0),
        bounds.height.max(0),
    );
    if core.geometry.borrow().bounds == bounds {
        return;
    }
    sys::set_bounds(core.id, bounds);
    core.geometry.borrow_mut().bounds = bounds;
}

/// Common behavior of all widgets, port of walk's `Widget` interface.
pub trait Widget {
    /// The shared state behind this handle.
    fn core(&self) -> &Rc<Core>;

    /// Shows or hides the widget. Hidden widgets take no space in
    /// their parent's layout.
    fn set_visible(&self, visible: bool) {
        let core = self.core();
        if core.visible.replace(visible) == visible {
            return;
        }
        sys::show(core.id, visible);
        self.request_layout();
    }

    /// Returns whether the widget is visible.
    fn visible(&self) -> bool {
        self.core().visible.get()
    }

    /// Enables or disables the widget, recursively for containers.
    ///
    /// Deliberately infallible: the state is tracked portably and
    /// applied best-effort to the native control.
    fn set_enabled(&self, enabled: bool) {
        fn apply(core: &Rc<Core>, enabled: bool) {
            if core.enabled.replace(enabled) == enabled {
                return;
            }
            sys::set_enabled(core.id, enabled);
            for child in core.children.borrow().iter() {
                apply(child, enabled);
            }
        }
        apply(self.core(), enabled);
    }

    /// Returns whether the widget is enabled.
    fn enabled(&self) -> bool {
        self.core().enabled.get()
    }

    /// Returns the widget's bounds, relative to the parent's client
    /// area, in native pixels.
    fn bounds(&self) -> Rectangle {
        self.core().geometry.borrow().bounds
    }

    /// Positions and sizes the widget directly, in native pixels.
    ///
    /// Deliberately infallible: a stale native id or a rejected
    /// position leaves the widget where it was, which the next
    /// layout pass corrects anyway. Widgets inside a container with
    /// a layout are repositioned by the layout on the next layout
    /// pass; this is intended for manual positioning in layout-less
    /// containers and for top-level windows.
    fn set_bounds(&self, bounds: Rectangle) {
        apply_bounds(self.core(), bounds);
    }

    /// Sets the minimum and maximum outer size of the widget, in native
    /// pixels. Use `Size::default()` to make the respective limit be
    /// ignored. Port of walk's `SetMinMaxSize`.
    fn set_min_max_size(&self, min: Size, max: Size) {
        {
            let mut geometry = self.core().geometry.borrow_mut();
            geometry.min_size = min;
            geometry.max_size = max;
        }
        self.request_layout();
    }

    /// The alignment of the widget inside its layout cell.
    fn alignment(&self) -> Alignment2D {
        self.core().geometry.borrow().alignment
    }

    /// Sets the alignment of the widget inside its layout cell and
    /// relayouts, as walk's `SetAlignment` does.
    fn set_alignment(&self, alignment: Alignment2D) {
        let core = self.core();
        if core.geometry.borrow().alignment == alignment {
            return;
        }
        core.geometry.borrow_mut().alignment = alignment;
        self.request_layout();
    }

    /// Whether the widget consumes space even while invisible.
    fn always_consume_space(&self) -> bool {
        self.core().always_consume_space.get()
    }

    /// Sets whether the widget consumes space even while invisible
    /// and relayouts, as walk's `SetAlwaysConsumeSpace` does.
    fn set_always_consume_space(&self, always: bool) {
        let core = self.core();
        if core.always_consume_space.replace(always) == always {
            return;
        }
        self.request_layout();
    }

    /// Requests a layout pass on the form containing this widget, if
    /// the form is visible. Port of walk's `RequestLayout`.
    fn request_layout(&self) {
        crate::layout::request_layout(self.core());
    }
}

/// Behavior of containers, port of walk's `Container` interface.
pub trait Container: Widget {
    /// Adds a child widget. Called by widget constructors after the
    /// native child window has been created.
    fn add_child(&self, child: &Rc<Core>) -> Result<()> {
        let core = self.core();
        *child.parent.borrow_mut() = Rc::downgrade(core);
        core.children.borrow_mut().push(child.clone());
        self.request_layout();
        Ok(())
    }

    /// Sets the layout of the container, linking it back so that
    /// layout property changes (margins, spacing, alignment, stretch)
    /// relayout on their own. Port of walk's `SetLayout`.
    fn set_layout(&self, layout: BoxLayout) {
        let layout = Rc::new(layout);
        layout.set_container(self.core());
        *self.core().layout.borrow_mut() = Some(layout);
        self.request_layout();
    }

    /// Returns the layout of the container, if any.
    fn layout(&self) -> Option<Rc<BoxLayout>> {
        self.core().layout.borrow().clone()
    }

    /// Returns the child widgets, in creation order.
    fn children(&self) -> Vec<Rc<Core>> {
        self.core().children.borrow().clone()
    }
}
