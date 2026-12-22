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
use crate::accessibility::{AccRole, AccState};
use crate::event::{Event, PayloadEvent};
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
    RadioButton,
    LineEdit,
    TextEdit,
    LogView,
    LinkLabel,
    ListBox,
    ComboBox,
    TableView,
    ProgressBar,
    Slider,
    NumberEdit,
    DateEdit,
    TimeEdit,
    CustomWidget,
    ImageView,
    StatusBar,
    TabWidget,
    ToolBar,
    GroupBox,
    Composite,
    Spacer,
    MainWindow,
    Dialog,
    TreeView,
    Splitter,
    Sash,
    External,
    MdiChild,
    /// The browser widget — only constructed with the `webview`
    /// feature (the portable module is gated with it).
    #[cfg_attr(not(feature = "webview"), allow(dead_code))]
    WebView,
}

impl Kind {
    /// Containers hold children and may carry a [`BoxLayout`].
    pub fn is_container(self) -> bool {
        matches!(
            self,
            Kind::GroupBox
                | Kind::Composite
                | Kind::MainWindow
                | Kind::Dialog
                | Kind::Splitter
                | Kind::MdiChild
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
    /// The window's last-known outer frame in screen coordinates
    /// (settings persistence): recorded on WM_WINDOWPOSCHANGED and
    /// read after the loop exits — walk reads its placement in
    /// close(), before the window is disposed.
    pub window_frame: Rectangle,
}

/// Sealing for the public traits: `Widget` and `Container` are
/// implemented by xui's widgets only. Downstream code *uses*
/// the traits (calling them on handles); it cannot implement
/// them, so the object model can evolve without a semver break
/// (REVIEW: a small, implementation-free public trait surface).
pub(crate) mod sealed {
    pub trait Sealed {}
}

/// State shared by all widgets. See the module docs.
///
/// The struct is public only so that it can appear in the [`Widget`]
/// trait's signature; its fields and construction are crate-internal.
pub struct Core {
    /// Opaque native reference (HWND, GtkWidget pointer, ...).
    pub(crate) id: sys::NativeId,
    /// The generation this core was created in: a monotonic stamp
    /// the cross-thread handles ([`crate::WakeHandle`],
    /// `LogOutput`, `ProgressHandle`) carry, so a native id the
    /// OS reuses after destruction can never receive another
    /// window's wake (REVIEW: generation-tag id-keyed delivery).
    pub(crate) generation: u32,
    pub(crate) kind: Kind,
    /// The browser widget's grouped state (REVIEW: grouped
    /// per-kind state instead of scattered fields). Only with
    /// the `webview` feature; the events live here so the/// backend publishes through the same portable surface as
    /// every other widget.
    #[cfg(feature = "webview")]
    pub(crate) webview: RefCell<crate::webview::WebViewState>,
    /// Parent link. Weak, so that the tree is owned top-down and the
    /// registry (which holds weak references) cannot form cycles.
    pub(crate) parent: RefCell<Weak<Core>>,
    /// Children, for containers. Owns them: a widget lives as long as
    /// its parent or any user handle.
    pub(crate) children: RefCell<Vec<Rc<Core>>>,
    /// Layout of a container.
    pub(crate) layout: RefCell<Option<Rc<BoxLayout>>>,
    /// The grid layout of a container, when it uses one instead of
    /// a box layout (walk keeps `Layout` polymorphic; xui's two
    /// kinds sit side by side, mutually exclusive).
    pub(crate) grid: RefCell<Option<Rc<crate::GridLayout>>>,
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
    /// Published when a date edit's date changes — by the user or
    /// by `set_date`/`clear` (walk's `DateChanged`).
    pub(crate) date_changed: Event,
    /// Published when a time edit's time changes — by the user or
    /// by `set_time`.
    pub(crate) time_changed: Event,
    /// The radio group this button belongs to, if any (walk's
    /// `RadioButton.group`): consecutive radio buttons in the same
    /// parent form one group.
    pub(crate) radio_group: RefCell<Option<RadioButtonGroup>>,
    /// The paint callback of a CustomWidget (walk's `PaintFunc`);
    /// only `Kind::CustomWidget` carries one.
    pub(crate) paint: RefCell<Option<crate::canvas::PaintFunc>>,
    /// How the background is handled around the paint callback
    /// (walk's `PaintMode`).
    pub(crate) paint_mode: Cell<crate::canvas::PaintMode>,
    /// Whether resizing triggers a repaint (walk's
    /// `InvalidatesOnResize`).
    pub(crate) invalidates_on_resize: Cell<bool>,
    /// Whether a TextEdit sizes its height from the wrapped text
    /// (walk's `CompactHeight`); only it carries a height-for-
    /// width function into the layout.
    pub(crate) compact_height: Cell<bool>,
    /// The accessible name/role/state pushed to screen readers
    /// (walk's `Accessibility`); stored portably so the getters
    /// round-trip on every platform.
    pub(crate) accessible_name: RefCell<String>,
    pub(crate) accessible_role: Cell<Option<AccRole>>,
    /// A dialog's default button (walk's `Dialog.SetDefaultButton`):
    /// IDOK presses it; the weak handle avoids a cycle (the button
    /// does not own the dialog).
    /// What this widget paints behind its children (walk's
    /// `Background` property); rendered through the seam on set.
    pub(crate) background: RefCell<Option<crate::brush::Background>>,
    pub(crate) dialog_default: RefCell<Weak<Core>>,
    /// A dialog's cancel button (walk's `Dialog.SetCancelButton`):
    /// IDCANCEL / Escape presses it.
    pub(crate) dialog_cancel: RefCell<Weak<Core>>,
    pub(crate) accessible_state: Cell<AccState>,
    /// The list box's item styler (walk's `ListBox.styler`) —
    /// set through `ListBox::set_item_styler`, read by the
    /// backends when they draw or measure an item.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) item_styler: RefCell<Option<Box<dyn crate::widgets::ItemStyler>>>,
    /// The width the item heights were last measured for (walk's
    /// `ListBox.lastWidth`) — a width-dependent styler is
    /// re-applied when the control is resized.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) list_last_width: Cell<i32>,
    /// A layout request arrived while the form was hidden
    /// (gh-13); the show-time pass must run even if nothing else
    /// asks for it.
    pub(crate) layout_pending: Cell<bool>,
    /// The mouse went down/up/moved/double-clicked on this
    /// widget (walk's `MouseDown`/`MouseUp`/`MouseMove`/
    /// `MouseDoubleClick` — only widgets with our own window
    /// class receive them; the splitter's sashes are).
    pub(crate) mouse_down: PayloadEvent<(i32, i32, crate::widgets::MouseButton)>,
    pub(crate) mouse_up: PayloadEvent<(i32, i32, crate::widgets::MouseButton)>,
    pub(crate) mouse_move: PayloadEvent<(i32, i32, crate::widgets::MouseButton)>,
    pub(crate) mouse_double_click: PayloadEvent<(i32, i32, crate::widgets::MouseButton)>,
    /// The list box selection changed (walk's ListBox
    /// `CurrentIndexChanged`).
    pub(crate) current_index_changed: Event,
    /// A list box item was activated by the user (walk's
    /// `ItemActivated` / `LBN_DBLCLK`).
    pub(crate) item_activated: Event,
    /// The ImageView's mode, margin, loaded image and background
    /// (walk's `ImageView` fields behind its properties).
    pub(crate) imageview: RefCell<crate::widgets::ImageViewState>,
    /// The ImageView's image changed (walk's `ImageChanged`).
    pub(crate) image_changed: Event,
    /// The ImageView's margin changed (walk's `MarginChanged`).
    pub(crate) margin_changed: Event,
    /// The items a status bar shows (walk's
    /// `StatusBarItemList` on the widget).
    pub(crate) status_items: RefCell<Vec<Rc<crate::widgets::ItemInner>>>,
    /// The LinkLabel's text as set (walk's `Text`): stored
    /// portably because the GTK port rewrites the markup for
    /// Pango at the widget, while SysLink stores it verbatim.
    pub(crate) link_text: RefCell<String>,
    /// A link label link was activated (walk's `LinkActivated`).
    pub(crate) link_activated: PayloadEvent<crate::widgets::LinkLabelLink>,
    /// The buttons a tool bar shows (walk's toolbar items are menu
    /// items; they carry the shared actions).
    pub(crate) tool_items: RefCell<Vec<crate::menu::MenuNode>>,
    /// The tab widget's current page changed (walk's
    /// `CurrentIndexChanged` on TabWidget).
    pub(crate) current_page_changed: Event,
    /// The columns, model and style flags a table view shows
    /// (walk keeps them on the view itself).
    pub(crate) table: RefCell<crate::tableview::TableState>,
    /// The table selection changed (walk's
    /// `SelectedIndexesChanged`).
    pub(crate) table_selection_changed: Event,
    /// The row the user activated (walk's `ItemActivated`),
    /// carrying the row index (gh-7).
    pub(crate) table_item_activated: PayloadEvent<usize>,
    /// The tree selection changed (walk's TreeView
    /// `CurrentItemChanged`).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) tree_current_item_changed: Event,
    /// A tree item was activated (walk's `ItemActivated`).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) tree_item_activated: Event,
    /// A tree item was expanded or collapsed (walk's
    /// `ExpandedChanged`).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) tree_expanded_changed: PayloadEvent<crate::treeview::TreeExpansion>,
    /// The widget's persistent name — the key its state is saved
    /// under (walk's `Name`, needed for settings persistence).
    pub(crate) name: RefCell<String>,
    /// Files were dropped on the window (walk's `DropFiles`).
    pub(crate) drop_files: PayloadEvent<Vec<std::path::PathBuf>>,
    /// The number edit's value and range (walk's
    /// `numberLineEdit.value/minValue/maxValue`): stored
    /// portably so `value()` never reports half-typed text.
    pub(crate) number_value: Cell<f64>,
    pub(crate) number_min: Cell<f64>,
    pub(crate) number_max: Cell<f64>,
    pub(crate) number_increment: Cell<f64>,
    /// The date edit's value, range and none-option state, and the
    /// time edit's value and seconds display (walk's DateEdit
    /// keeps all of this in the native control; xui keeps it
    /// portably so the getters are the single source and native
    /// changes commit through the same path).
    pub(crate) date_value: Cell<Option<jiff::civil::Date>>,
    pub(crate) date_min: Cell<Option<jiff::civil::Date>>,
    pub(crate) date_max: Cell<Option<jiff::civil::Date>>,
    pub(crate) date_none: Cell<bool>,
    pub(crate) time_value: Cell<jiff::civil::Time>,
    pub(crate) time_show_seconds: Cell<bool>,
}

/// The next widget generation — one per `Core`, so a destroyed
/// native id the OS hands out again gets a different stamp.
static NEXT_GENERATION: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(1);

fn next_generation() -> u32 {
    NEXT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Core {
    pub(crate) fn new(id: sys::NativeId, kind: Kind, visible: bool) -> Rc<Core> {
        Rc::new(Core {
            id,
            generation: next_generation(),
            kind,
            #[cfg(feature = "webview")]
            webview: RefCell::new(crate::webview::WebViewState::new()),
            parent: RefCell::new(Weak::new()),
            children: RefCell::new(Vec::new()),
            layout: RefCell::new(None),
            grid: RefCell::new(None),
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
            date_changed: Event::new(),
            time_changed: Event::new(),
            radio_group: RefCell::new(None),
            paint: RefCell::new(None),
            paint_mode: Cell::new(crate::canvas::PaintMode::Normal),
            invalidates_on_resize: Cell::new(false),
            compact_height: Cell::new(false),
            accessible_name: RefCell::new(String::new()),
            accessible_role: Cell::new(None),
            background: RefCell::new(None),
            dialog_default: RefCell::new(Weak::new()),
            dialog_cancel: RefCell::new(Weak::new()),
            accessible_state: Cell::new(AccState::NORMAL),
            current_index_changed: Event::new(),
            item_activated: Event::new(),
            imageview: RefCell::new(crate::widgets::ImageViewState::default()),
            image_changed: Event::new(),
            margin_changed: Event::new(),
            status_items: RefCell::new(Vec::new()),
            link_text: RefCell::new(String::new()),
            link_activated: PayloadEvent::<crate::widgets::LinkLabelLink>::new(),
            tool_items: RefCell::new(Vec::new()),
            current_page_changed: Event::new(),
            table: RefCell::new(crate::tableview::TableState::default()),
            table_selection_changed: Event::new(),
            table_item_activated: PayloadEvent::new(),
            mouse_down: PayloadEvent::new(),
            mouse_up: PayloadEvent::new(),
            mouse_move: PayloadEvent::new(),
            mouse_double_click: PayloadEvent::new(),
            tree_current_item_changed: Event::new(),
            tree_item_activated: Event::new(),
            tree_expanded_changed: PayloadEvent::<crate::treeview::TreeExpansion>::new(),
            name: RefCell::new(String::new()),
            drop_files: PayloadEvent::<Vec<std::path::PathBuf>>::new(),
            number_value: Cell::new(0.0),
            number_min: Cell::new(f64::MIN),
            number_max: Cell::new(f64::MAX),
            number_increment: Cell::new(1.0),
            date_value: Cell::new(None),
            date_min: Cell::new(None),
            date_max: Cell::new(None),
            date_none: Cell::new(false),
            time_value: Cell::new(jiff::civil::Time::default()),
            time_show_seconds: Cell::new(false),
            item_styler: RefCell::new(None),
            list_last_width: Cell::new(0),
            layout_pending: Cell::new(false),
        })
    }

    /// Whether this core is a container that participates in its
    /// parent's layout. A container without any layout is excluded,
    /// as in walk: its children keep the bounds the program gave
    /// them.
    pub(crate) fn has_layout(&self) -> bool {
        self.kind.is_container()
            && (self.layout.borrow().is_some() || self.grid.borrow().is_some())
    }

    /// Whether this container lays its children out as a grid.
    pub(crate) fn has_grid(&self) -> bool {
        self.kind.is_container() && self.grid.borrow().is_some()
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

    pub(crate) fn raise_date_changed(&self) {
        self.date_changed.publish();
    }

    pub(crate) fn raise_time_changed(&self) {
        self.time_changed.publish();
    }

    pub(crate) fn raise_current_index_changed(&self) {
        self.current_index_changed.publish();
    }

    /// Only the backends with list boxes (Windows, Linux) raise
    /// this one; macOS gates ListBox.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub(crate) fn raise_item_activated(&self) {
        self.item_activated.publish();
    }

    pub(crate) fn raise_image_changed(&self) {
        self.image_changed.publish();
    }

    pub(crate) fn raise_margin_changed(&self) {
        self.margin_changed.publish();
    }

    /// Only the backends with link labels (Windows, Linux) raise
    /// this one; macOS gates LinkLabel.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub(crate) fn raise_link_activated(&self, link: crate::widgets::LinkLabelLink) {
        self.link_activated.publish(link);
    }

    /// Raised by the portable tab switch (both live backends call
    /// into it, as does `set_current_index`).
    pub(crate) fn raise_current_page_changed(&self) {
        self.current_page_changed.publish();
    }

    /// Only the backends with a table view raise this one; macOS
    /// gates TableView.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    /// Records the event's position and button, then publishes
    /// one of the four mouse events (the backends' window
    /// procedures call this; `which` is 0 down, 1 up, 2 move, 3
    /// double).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn raise_mouse(
        &self,
        which: u8,
        x: i32,
        y: i32,
        button: crate::widgets::MouseButton,
    ) {
        let payload = (x, y, button);
        match which {
            0 => self.mouse_down.publish(payload),
            1 => self.mouse_up.publish(payload),
            2 => self.mouse_move.publish(payload),
            _ => self.mouse_double_click.publish(payload),
        }
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn raise_tree_current_item_changed(&self) {
        self.tree_current_item_changed.publish();
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn raise_tree_item_activated(&self) {
        self.tree_item_activated.publish();
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn raise_tree_expanded_changed(
        &self,
        expansion: crate::treeview::TreeExpansion,
    ) {
        self.tree_expanded_changed.publish(expansion);
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn raise_table_selection_changed(&self) {
        self.table_selection_changed.publish();
    }

    // macOS has no TableView (creation is gated), so nothing
    // raises it there — the platform-honest allow, as elsewhere.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn raise_table_item_activated(&self, index: usize) {
        self.table_item_activated.publish(index);
    }

    /// Only the backends with drop support raise this one; macOS
    /// gates drops (see `sys::enable_drops`).
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub(crate) fn raise_drop_files(&self, files: Vec<std::path::PathBuf>) {
        self.drop_files.publish(files);
    }

    /// Runs a CustomWidget's paint callback with `canvas` over
    /// `bounds`. A panic in the callback is contained at the native
    /// callback boundary, like an event handler panic. Only the
    /// backends with CustomWidget (Windows, Linux) call it; macOS
    /// gates the widget.
    #[allow(dead_code)]
    pub(crate) fn raise_paint(&self, mut canvas: crate::canvas::Canvas, bounds: crate::geometry::Rectangle) {
        let paint = self.paint.borrow();
        let Some(paint) = paint.as_ref() else {
            return;
        };
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            paint(&mut canvas, bounds);
        }))
        .is_err()
        {
            eprintln!("xui: a panic in a paint callback was contained");
        }
    }

    /// A detached core for layout algorithm tests; never registered.
    #[cfg(test)]
    pub(crate) fn fake() -> Core {
        Core {
            id: 0,
            generation: next_generation(),
            kind: Kind::Label,
            #[cfg(feature = "webview")]
            webview: RefCell::new(crate::webview::WebViewState::new()),
            parent: RefCell::new(Weak::new()),
            children: RefCell::new(Vec::new()),
            layout: RefCell::new(None),
            grid: RefCell::new(None),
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
            date_changed: Event::new(),
            time_changed: Event::new(),
            radio_group: RefCell::new(None),
            paint: RefCell::new(None),
            paint_mode: Cell::new(crate::canvas::PaintMode::Normal),
            invalidates_on_resize: Cell::new(false),
            compact_height: Cell::new(false),
            accessible_name: RefCell::new(String::new()),
            accessible_role: Cell::new(None),
            accessible_state: Cell::new(AccState::NORMAL),
            current_index_changed: Event::new(),
            item_activated: Event::new(),
            imageview: RefCell::new(crate::widgets::ImageViewState::default()),
            image_changed: Event::new(),
            margin_changed: Event::new(),
            status_items: RefCell::new(Vec::new()),
            link_text: RefCell::new(String::new()),
            link_activated: PayloadEvent::<crate::widgets::LinkLabelLink>::new(),
            tool_items: RefCell::new(Vec::new()),
            current_page_changed: Event::new(),
            table: RefCell::new(crate::tableview::TableState::default()),
            table_selection_changed: Event::new(),
            table_item_activated: PayloadEvent::new(),
            name: RefCell::new(String::new()),
            drop_files: PayloadEvent::<Vec<std::path::PathBuf>>::new(),
            number_value: Cell::new(0.0),
            number_min: Cell::new(f64::MIN),
            number_max: Cell::new(f64::MAX),
            number_increment: Cell::new(1.0),
            date_value: Cell::new(None),
            date_min: Cell::new(None),
            date_max: Cell::new(None),
            date_none: Cell::new(false),
            time_value: Cell::new(jiff::civil::Time::default()),
            time_show_seconds: Cell::new(false),
            background: RefCell::new(None),
            dialog_default: RefCell::new(Weak::new()),
            dialog_cancel: RefCell::new(Weak::new()),
            tree_current_item_changed: Event::new(),
            tree_item_activated: Event::new(),
            tree_expanded_changed: PayloadEvent::<crate::treeview::TreeExpansion>::new(),
            mouse_down: PayloadEvent::new(),
            mouse_up: PayloadEvent::new(),
            mouse_move: PayloadEvent::new(),
            mouse_double_click: PayloadEvent::new(),
            item_styler: RefCell::new(None),
            list_last_width: Cell::new(0),
            layout_pending: Cell::new(false),
        }
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        // Unregister first: the native window may send messages while
        // it is destroyed, and they must fall through to the default
        // handling now that the widget state is gone.
        sys::unregister(self.id);
        // The native id leaves with this core: drop every
        // portable registry keyed by it (REVIEW: removal paths
        // for id-keyed maps — the generation tag already stops
        // stale wakes, this frees the memory).
        crate::application::forget_window(self.id);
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

/// A group of radio buttons that behave as one choice, port of
/// walk's `RadioButtonGroup`: checking one unchecks the others, and
/// the group carries a single tab stop (walk's `updateTabStops`).
/// Cloning shares the group, like walk's pointer semantics.
#[derive(Clone, Default)]
pub struct RadioButtonGroup(Rc<GroupInner>);

#[derive(Default)]
struct GroupInner {
    buttons: RefCell<Vec<Weak<Core>>>,
    checked: RefCell<Option<Weak<Core>>>,
}

impl RadioButtonGroup {
    /// The buttons of the group, in creation order.
    pub fn buttons(&self) -> Vec<crate::widgets::RadioButton> {
        self.0
            .buttons
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .map(crate::widgets::RadioButton::from_core)
            .collect()
    }

    /// The checked button of the group, if any.
    pub fn checked_button(&self) -> Option<crate::widgets::RadioButton> {
        let core = self.checked_core()?;
        Some(crate::widgets::RadioButton::from_core(core))
    }

    fn checked_core(&self) -> Option<Rc<Core>> {
        self.0.checked.borrow().as_ref()?.upgrade()
    }

    /// Whether the given core is the group's checked button (walk's
    /// `group.checkedButton == rb`). Only the backends with radio
    /// buttons (Windows, Linux) call it.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub(crate) fn is_checked_button(&self, core: &Rc<Core>) -> bool {
        self.checked_core()
            .as_ref()
            .is_some_and(|checked| Rc::ptr_eq(checked, core))
    }

    /// Adds a button; called by `RadioButton::new`.
    pub(crate) fn add(&self, core: &Rc<Core>) {
        self.0.buttons.borrow_mut().push(Rc::downgrade(core));
    }

    /// The group dance from walk's `RadioButton.setChecked`:
    /// checking one button unchecks the previous and any other
    /// checked button (each of those publishes its own
    /// `checked_changed`), unchecking clears the group state; then
    /// the tab stops are refreshed.
    pub(crate) fn set_checked(&self, core: &Rc<Core>, checked: bool) {
        if checked {
            let previous = self.checked_core();
            self.0.checked.replace(Some(Rc::downgrade(core)));
            for button in self.0.buttons.borrow().iter().filter_map(Weak::upgrade) {
                if !Rc::ptr_eq(&button, core)
                    && (previous
                        .as_ref()
                        .is_some_and(|previous| Rc::ptr_eq(previous, &button))
                        || sys::checked(button.id))
                {
                    sys::set_checked(button.id, false);
                }
            }
        } else if self
            .checked_core()
            .as_ref()
            .is_some_and(|checked| Rc::ptr_eq(checked, core))
        {
            *self.0.checked.borrow_mut() = None;
        }
        sys::set_checked(core.id, checked);
        self.update_tab_stops();
    }

    /// walk's `updateTabStops`: the checked button gets the group's
    /// single tab stop, or the first button when none is checked.
    pub(crate) fn update_tab_stops(&self) {
        let buttons: Vec<Rc<Core>> = self
            .0
            .buttons
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        let stop = buttons
            .iter()
            .find(|button| sys::checked(button.id))
            .or(buttons.first());
        for button in &buttons {
            sys::set_tab_stop(button.id, stop.is_some_and(|stop| Rc::ptr_eq(stop, button)));
        }
    }
}

/// Common behavior of all widgets, port of walk's `Widget` interface.
pub trait Widget: sealed::Sealed {
    /// The shared state behind this handle.
    ///
    /// An implementation detail: `Core` is not part of the
    /// promised API (REVIEW: hide implementation transport).
    #[doc(hidden)]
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

    /// The widget's persistent name (walk's `Name`), used as its
    /// settings key; empty means no state is kept for it.
    fn name(&self) -> String {
        self.core().name.borrow().clone()
    }

    /// Sets the persistent name (walk's `SetName`).
    fn set_name(&self, name: &str) {
        let core = self.core();
        if core.name.borrow().as_str() == name {
            return;
        }
        *core.name.borrow_mut() = name.to_string();
    }

    /// Whether the widget consumes space even while invisible.
    fn always_consume_space(&self) -> bool {
        self.core().always_consume_space.get()
    }

    /// Sets the accessible name screen readers announce, pushing
    /// it to the platform (walk's `Accessibility.SetName`).
    /// Published when a mouse button goes down on this widget
    /// (walk's `MouseDown`); the handler receives `(x, y,
    /// button)` in client coordinates as its payload.
    /// Only widgets with our own window class receive mouse
    /// messages — system-class controls (buttons, edits) do not.
    fn mouse_down(&self) -> PayloadEvent<(i32, i32, crate::widgets::MouseButton)> {
        self.core().mouse_down.clone()
    }

    /// Published when a mouse button goes up on this widget
    /// (walk's `MouseUp`), with the same payload as
    /// [`mouse_down`](Self::mouse_down).
    fn mouse_up(&self) -> PayloadEvent<(i32, i32, crate::widgets::MouseButton)> {
        self.core().mouse_up.clone()
    }

    /// Published when the mouse moves over this widget (walk's
    /// `MouseMove`) — during a sash drag the platform keeps the
    /// events coming (capture on Windows, the gesture on GTK).
    fn mouse_move(&self) -> PayloadEvent<(i32, i32, crate::widgets::MouseButton)> {
        self.core().mouse_move.clone()
    }

    /// Published when a mouse button is double clicked on this
    /// widget (walk's `MouseDoubleClick`), with the same payload
    /// as [`mouse_down`](Self::mouse_down).
    fn mouse_double_click(&self) -> PayloadEvent<(i32, i32, crate::widgets::MouseButton)> {
        self.core().mouse_double_click.clone()
    }

    /// Measures `text` with this widget's font inside
    /// `max_width` pixels, wrapping on `word_break` (walk's
    /// `Canvas.MeasureTextPixels` — xui measures through the
    /// widget instead of a canvas: the same numbers without a
    /// surface to own). The item styler's height calculations
    /// use it.
    fn measure_text(&self, text: &str, max_width: i32, word_break: bool) -> crate::geometry::Size {
        sys::measure_text(self.core(), text, max_width, word_break)
    }

    /// Sets what this widget paints behind its children (walk's
    /// `SetBackground` — the `Background` property): a solid or a
    /// gradient. `None` restores the platform default. Rendered
    /// at a canonical size and stretched by the backend, as walk
    /// stretches its one-pixel gradient strip.
    ///
    /// Platform note: the background is painted on Windows and
    /// Linux; macOS has no widget background API in AppKit for
    /// this (documented no-op — walk's gradient code is
    /// `//go:build windows` too).
    fn set_background(&self, background: Option<crate::brush::Background>) {
        let core = self.core();
        let changed = {
            let current = core.background.borrow();
            match (&*current, &background) {
                (None, None) => false,
                (Some(a), Some(b)) => std::mem::discriminant(a) != std::mem::discriminant(b)
                    || format!("{a:?}") != format!("{b:?}"),
                _ => true,
            }
        };
        if !changed {
            return;
        }
        let image = background.as_ref().map(|background| background.render());
        *core.background.borrow_mut() = background;
        sys::set_background_image(core.id, image.as_ref());
        self.request_layout();
        sys::invalidate(core.id);
    }

    /// The background set with [`set_background`](Widget::set_background).
    fn background(&self) -> Option<crate::brush::Background> {
        self.core().background.borrow().clone()
    }

    fn set_accessible_name(&self, name: &str) -> Result<()> {
        let core = self.core();
        if core.accessible_name.borrow().as_str() == name {
            return Ok(());
        }
        *core.accessible_name.borrow_mut() = name.to_owned();
        sys::set_accessible_name(core.id, name)
    }

    /// The accessible name set with
    /// [`set_accessible_name`](Widget::set_accessible_name).
    fn accessible_name(&self) -> String {
        self.core().accessible_name.borrow().clone()
    }

    /// Sets the accessible role, pushing it to the platform
    /// (walk's `Accessibility.SetRole`; set it when the widget is
    /// created — roles are not meant to change later).
    fn set_accessible_role(&self, role: AccRole) -> Result<()> {
        let core = self.core();
        if core.accessible_role.get() == Some(role) {
            return Ok(());
        }
        core.accessible_role.set(Some(role));
        sys::set_accessible_role(core.id, role)
    }

    /// The accessible role set with
    /// [`set_accessible_role`](Widget::set_accessible_role).
    fn accessible_role(&self) -> Option<AccRole> {
        self.core().accessible_role.get()
    }

    /// Sets the accessible state, pushing it to the platform
    /// (walk's `Accessibility.SetState`; states can be OR-ed
    /// combinations).
    fn set_accessible_state(&self, state: AccState) -> Result<()> {
        let core = self.core();
        if core.accessible_state.replace(state) == state {
            return Ok(());
        }
        sys::set_accessible_state(core.id, state)
    }

    /// The accessible state set with
    /// [`set_accessible_state`](Widget::set_accessible_state).
    fn accessible_state(&self) -> AccState {
        self.core().accessible_state.get()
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
    ///
    /// An implementation operation, not application API
    /// (REVIEW): the constructors and the declarative builder
    /// are the intended callers.
    #[doc(hidden)]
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

    /// Attaches a grid layout to this container (walk's
    /// `SetLayout` with a `GridLayout`): configure the grid first,
    /// then read it back with [`grid_layout`](Container::grid_layout)
    /// to place children. The two layout kinds are exclusive, as
    /// walk's single `Layout` slot makes them.
    fn set_grid_layout(&self, grid: crate::GridLayout) {
        let grid = Rc::new(grid);
        grid.attach(self.core());
        *self.core().grid.borrow_mut() = Some(grid);
        *self.core().layout.borrow_mut() = None;
        self.request_layout();
    }

    /// The grid layout of the container, if it uses one.
    fn grid_layout(&self) -> Option<Rc<crate::GridLayout>> {
        self.core().grid.borrow().clone()
    }

    /// Returns the layout of the container, if any.
    fn layout(&self) -> Option<Rc<BoxLayout>> {
        self.core().layout.borrow().clone()
    }

    /// Removes a child from this container (walk's
    /// `Children().Remove` — used when walk re-parents or disposes
    /// pages): the child's native resources are released when the
    /// caller drops its handle.
    fn remove_child(&self, child: &dyn Widget) {
        let child_core = child.core();
        self.core()
            .children
            .borrow_mut()
            .retain(|core| !Rc::ptr_eq(core, child_core));
        *child_core.parent.borrow_mut() = Weak::new();
        self.request_layout();
    }

    /// Returns the child widgets, in creation order.
    ///
    /// An implementation detail returning `Rc<Core>` (REVIEW:
    /// hide the Core-returning enumeration).
    #[doc(hidden)]
    fn children(&self) -> Vec<Rc<Core>> {
        self.core().children.borrow().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_core_gets_a_fresh_generation() {
        let a = Core::fake();
        let b = Core::fake();
        assert_ne!(
            a.generation, b.generation,
            "a reused native id always meets a new generation"
        );
        assert!(a.generation > 0, "the stamp is real");
    }
}
