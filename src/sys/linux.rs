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
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Button, Fixed, Label, Window};

use super::{Measure, NativeId, lookup, mnemonic_for_gtk, without_accelerators};
use crate::accessibility::{AccRole, AccState};
use crate::canvas::Canvas;
use crate::core::{Core, Kind};
use crate::error::{Error, Result};
use crate::geometry::{Alignment2D, HAlign, Margins, Point, Rectangle, Size, VAlign};
use crate::layout::Orientation;
use crate::timer::TimerId;
use crate::dialog::{FileDialogKind, FileDialogSpec};
use crate::menu::MenuNode;
use crate::Color;

thread_local! {
    /// Strong references: a native widget lives until `destroy`
    /// removes it, mirroring the lifetime of native windows on
    /// Windows, together with the backend-side state each widget
    /// needs.
    static WIDGETS: RefCell<HashMap<NativeId, Native>> = RefCell::new(HashMap::new());

    /// Ids whose text `set_text` is changing right now. GtkEntry
    /// turns one `set_text` into two `::changed` emissions (delete
    /// the old text, insert the new), so the handler swallows them
    /// and `set_text` publishes the change itself — exactly once,
    /// like the blocked `toggled`/`value_changed` handlers do for
    /// their widgets.
    static SETTING_TEXT: RefCell<HashSet<NativeId>> = RefCell::new(HashSet::new());
    /// A date/time value is being set programmatically (the
    /// SETTING_TEXT pattern): the spinners fire per field and
    /// the calendar fires day-selected, but the portable side
    /// publishes exactly once — and in its own order, matching
    /// Windows, where the control does not notify at all.
    static SETTING_DATE_TIME: RefCell<HashSet<NativeId>> = RefCell::new(HashSet::new());

    /// The next widget id. Backends choose their own id scheme;
    /// Windows uses the HWND itself.
    static NEXT_ID: Cell<NativeId> = const { Cell::new(1) };

    /// Text edit id (its scrolled window, the layout child) → the
    /// text view inside: the view carries the text, the scrolled
    /// window is what the layout places.
    static TEXT_VIEWS: RefCell<HashMap<NativeId, gtk4::TextView>> = RefCell::new(HashMap::new());

    /// Window id → the box that packs its menu bar over the fixed
    /// container, so a rebuild can find the content again.
    static MENU_BOXES: RefCell<HashMap<NativeId, gtk4::Box>> = RefCell::new(HashMap::new());

    /// Ids whose selection `set_items`/`set_current_index` is
    /// changing right now: the native signals are swallowed and
    /// the portable side publishes exactly once (same pattern as
    /// SETTING_TEXT).
    static SETTING_SELECTION: RefCell<HashSet<NativeId>> = RefCell::new(HashSet::new());

    /// List box id (its scrolled window) → the list inside.
    static LIST_BOXES: RefCell<HashMap<NativeId, gtk4::ListBox>> = RefCell::new(HashMap::new());

    /// Table views' built columns (a rebuild removes them first).
    static TABLE_COLUMNS: RefCell<HashMap<NativeId, Vec<TreeViewColumn>>> =
        RefCell::new(HashMap::new());

    /// Table views whose selection is being set programmatically
    /// right now: the tree selection signal is swallowed and the
    /// portable side publishes once (SETTING_TEXT pattern).
    static SETTING_TABLE: RefCell<HashSet<NativeId>> = RefCell::new(HashSet::new());

    /// Tab widgets whose select is programmatic right now: the
    /// notebook's switch-page is swallowed and the portable side
    /// applies the state itself (exactly-once, like SETTING_TEXT).
    static SETTING_TAB: RefCell<HashSet<NativeId>> = RefCell::new(HashSet::new());

    /// Link label id → its parsed (id, href) pairs in order.
    /// Pango's markup has no `id` attribute (set_text offers
    /// `title` instead), so activation recovers the id here —
    /// walk's SysLink carries it natively.
    static LINK_PARSES: RefCell<HashMap<NativeId, Vec<(String, String)>>> =
        RefCell::new(HashMap::new());

    /// The message loop, while `run_message_loop` is active.
    static MAIN_LOOP: RefCell<Option<glib::MainLoop>> = const { RefCell::new(None) };

    /// A running dialog's nested loop (walk's Dialog.Run) — quit
    /// by the dialog's close, never the app loop.
    static MODAL_LOOPS: RefCell<HashMap<NativeId, glib::MainLoop>> =
        RefCell::new(HashMap::new());

    /// Dialog id -> cancel button id (walk's cancelButton; the
    /// Escape handler reads it when the key arrives).
    static DIALOG_CANCEL: RefCell<HashMap<NativeId, NativeId>> = RefCell::new(HashMap::new());

    /// Selection changes we are making ourselves (model loads,
    /// programmatic selects) — the signal would fire per native
    /// mutation; the portable side publishes once (the
    /// SETTING_TABLE pattern).
    static SETTING_TREE: RefCell<HashSet<NativeId>> = RefCell::new(HashSet::new());

    /// The background CSS provider per widget — kept alive with
    /// the widget until the background is cleared or replaced.
    static BACKEND_CSS: RefCell<HashMap<NativeId, gtk4::CssProvider>> =
        RefCell::new(HashMap::new());

    /// The exit code for the message loop, plus whether an exit was
    /// requested — also before the loop started, like a queued
    /// `WM_QUIT` on Windows.
    static EXIT_REQUESTED: Cell<Option<i32>> = const { Cell::new(None) };

    /// Ranges of progress bars: GTK progress bars only know a
    /// fraction, so walk's min/max live here.
    static PROGRESS_RANGE: RefCell<HashMap<NativeId, (i32, i32)>> =
        RefCell::new(HashMap::new());

    /// The active indeterminate pulse timers (gh-5): GTK has no
    /// marquee style, so the timer entry is the state.
    static PULSE_TIMERS: RefCell<HashMap<NativeId, glib::SourceId>> =
        RefCell::new(HashMap::new());

    /// The glib sources behind each window's periodic UI timers
    /// (gh-6) — separate from `PULSE_TIMERS`, which belongs to
    /// progress bars and is keyed by widget id.
    static WINDOW_TIMER_SOURCES: RefCell<HashMap<TimerId, glib::SourceId>> =
        RefCell::new(HashMap::new());

    /// Combos whose last rebuild cleared the selection (walk's
    /// ResetItems). Modern GTK's DropDown cannot be unselected:
    /// its internal GtkSingleSelection runs with `autoselect`,
    /// and `set_selected(INVALID)` is then a documented no-op
    /// ("the old item will stay selected"), so the native read
    /// would report the first item. The portable side remembers
    /// the cleared state until the next real selection (gh-3).
    static COMBO_CLEARED: RefCell<HashSet<NativeId>> = RefCell::new(HashSet::new());
}

thread_local! {
    /// Group box container id → its `GtkFrame`, which is chrome:
    /// sys-internal, resized with the container, and the carrier of
    /// its title (walk's hWndGroupBox).
    static FRAMES: RefCell<HashMap<NativeId, NativeId>> = RefCell::new(HashMap::new());

    /// Group box container id → its layout inset, the area below the
    /// title (walk's compositePos).
    static INSETS: RefCell<HashMap<NativeId, Margins>> = RefCell::new(HashMap::new());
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

pub(crate) fn widget(id: NativeId) -> Result<gtk4::Widget> {
    WIDGETS.with(|widgets| {
        widgets
            .borrow()
            .get(&id)
            .map(|native| native.widget.clone())
    })
    .ok_or_else(|| Error::Invalid(format!("unknown native widget {id}")))
}

// The offscreen bitmaps and the drawing contexts created from
// them (the context's raw pointer is a canvas id — see
// `with_cairo`'s ManuallyDrop wrapping).
thread_local! {
    static BITMAPS: RefCell<HashMap<NativeId, gtk4::cairo::ImageSurface>> =
        RefCell::new(HashMap::new());
    static BITMAP_CONTEXTS: RefCell<HashMap<NativeId, gtk4::cairo::Context>> =
        RefCell::new(HashMap::new());
}

// TreeView & friends are soft-deprecated since GTK 4.10; they
// remain the only flat-list API that does not need a custom GObject
// list model (v1's choice — see src/tableview.rs). Aliasing them
// once under `allow` keeps the table code from re-triggering the
// lint at every use.
#[allow(deprecated)]
type TreeView = gtk4::TreeView;
#[allow(deprecated)]
type TreeViewColumn = gtk4::TreeViewColumn;
#[allow(deprecated)]
type ListStore = gtk4::ListStore;
#[allow(deprecated)]
type CellRendererToggle = gtk4::CellRendererToggle;
#[allow(deprecated)]
type CellRendererText = gtk4::CellRendererText;
#[allow(deprecated)]
type TreeStore = gtk4::TreeStore;

fn next_id() -> NativeId {
    NEXT_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

// The TableView arm builds the soft-deprecated tree view (see
// the aliases at the bottom); nothing else here is deprecated.
#[allow(deprecated)]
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
                crate::application::forget_window(id);
                if let Some(main_loop) = MAIN_LOOP.with(|main| main.borrow().clone()) {
                    main_loop.quit();
                }
                glib::Propagation::Proceed
            });
            (window.upcast(), None, None)
        }
        // walk's dialogWindowClass: a titled, resizable toplevel
        // owned by the form (transient + modal in GTK terms); its
        // close ends a modal wait, never the app loop.
        Kind::Dialog => {
            use gtk4::{EventControllerKey, Window};
            let window = Window::new();
            window.set_title(Some(title));
            window.set_modal(true);
            if let Some(owner) = parent
                && let Ok(owner_widget) = widget(owner)
                && let Some(owner_window) = owner_widget.downcast_ref::<Window>()
            {
                window.set_transient_for(Some(owner_window));
            }

            let fixed = Fixed::new();
            window.set_child(Some(&fixed));
            relayout_on_resize(&fixed, id);

            let _ = window.connect_close_request(move |_| {
                WIDGETS.with(|widgets| widgets.borrow_mut().remove(&id));
                crate::application::forget_window(id);
                MODAL_LOOPS.with(|loops| {
                    if let Some(main_loop) = loops.borrow_mut().remove(&id) {
                        main_loop.quit();
                    }
                });
                glib::Propagation::Proceed
            });

            // Escape presses the cancel button (walk's IDCANCEL
            // through the dialog's WndProc).
            let key = EventControllerKey::new();
            let _ = key.connect_key_pressed(move |_, key, _, _| {
                if key == gtk4::gdk::Key::Escape
                    && let Some(button) = DIALOG_CANCEL
                        .with(|cancel| cancel.borrow().get(&id).copied())
                        .and_then(lookup)
                {
                    button.raise_clicked();
                }
                glib::Propagation::Proceed
            });
            window.add_controller(key);

            (window.upcast(), None, None)
        }
        Kind::Composite => (Fixed::new().upcast(), None, None),
        Kind::Label => (Label::new(Some(title)).upcast(), None, None),
        // walk's LinkLabel: markup text with clickable links.
        // SysLink delivers NM_CLICK on Windows; GTK's markup
        // label has the matching activate-link signal (returning
        // Break keeps the activation with us, as walk's handler
        // owns it too — neither opens the URL).
        Kind::LinkLabel => {
            let label = Label::new(None);
            let _ = label.connect_activate_link(move |_label, uri| {
                let activated = LINK_PARSES.with(|parses| {
                    parses.borrow().get(&id).and_then(|links| {
                        links.iter().position(|(_, url)| url == uri).map(|index| {
                            let (link_id, url) = links[index].clone();
                            (index, link_id, url)
                        })
                    })
                });
                if let Some((index, link_id, url)) = activated
                    && let Some(core) = lookup(id)
                {
                    core.raise_link_activated(crate::widgets::LinkLabelLink {
                        index,
                        id: link_id,
                        url,
                    });
                }
                gtk4::glib::Propagation::Stop
            });
            (label.upcast(), None, None)
        }
        Kind::LineEdit => {
            let entry = gtk4::Entry::new();
            // The `changed` signal fires for user edits and for
            // `set_text`, as `EN_CHANGE` does on Windows. During a
            // programmatic set it is swallowed (see SETTING_TEXT)
            // and set_text publishes the change itself.
            let _ = entry.connect_changed(move |_| {
                if SETTING_TEXT
                    .try_with(|setting| setting.borrow().contains(&id))
                    .unwrap_or(false)
                {
                    return;
                }
                if let Some(core) = lookup(id) {
                    core.raise_text_changed();
                }
            });
            (entry.upcast(), None, None)
        }
        // walk's TextEdit and its LogView cousin share the text
        // view in a scrolled window (LogView is the read-only,
        // greedy variant).
        Kind::TextEdit | Kind::LogView => {
            let scrolled = gtk4::ScrolledWindow::new();
            let view = gtk4::TextView::new();
            scrolled.set_child(Some(&view));
            // The buffer's changed signal plays EN_CHANGE: swallowed
            // during a programmatic set (SETTING_TEXT) and published
            // once by set_text — directly for user edits.
            let buffer = view.buffer();
            let _ = buffer.connect_changed(move |_| {
                if SETTING_TEXT
                    .try_with(|setting| setting.borrow().contains(&id))
                    .unwrap_or(false)
                {
                    return;
                }
                if let Some(core) = lookup(id) {
                    core.raise_text_changed();
                    // A compact edit re-measures after every change
                    // — its height follows the wrapped text (walk's
                    // EN_CHANGE handler).
                    if core.compact_height.get() {
                        crate::layout::request_layout(&core);
                    }
                }
            });
            TEXT_VIEWS.with(|views| views.borrow_mut().insert(id, view));
            (scrolled.upcast(), None, None)
        }
        Kind::ListBox => {
            let scrolled = gtk4::ScrolledWindow::new();
            let list = gtk4::ListBox::new();
            list.set_selection_mode(gtk4::SelectionMode::Single);
            scrolled.set_child(Some(&list));
            // User selection publishes the portable event;
            // programmatic changes (set_items, set_current_index)
            // swallow it through SETTING_SELECTION and publish
            // themselves — the exactly-once pattern.
            let _ = list.connect_row_selected(move |_list, row| {
                if SETTING_SELECTION
                    .try_with(|setting| setting.borrow().contains(&id))
                    .unwrap_or(false)
                {
                    return;
                }
                if row.is_some()
                    && let Some(core) = lookup(id)
                {
                    core.raise_current_index_changed();
                }
            });
            let _ = list.connect_row_activated(move |_list, _row| {
                if let Some(core) = lookup(id) {
                    core.raise_item_activated();
                }
            });
            LIST_BOXES.with(|lists| lists.borrow_mut().insert(id, list));
            (scrolled.upcast(), None, None)
        }
        Kind::ComboBox => {
            // GTK 4.10 deprecated ComboBoxText; DropDown is its
            // replacement (a ListModel of strings).
            let combo = gtk4::DropDown::from_strings(&[]);
            // User changes publish; programmatic ones (set_items,
            // set_current_index) swallow the notify and publish
            // themselves — the exactly-once pattern.
            let _ = combo.connect_notify_local(Some("selected"), move |combo, _| {
                if SETTING_SELECTION
                    .try_with(|setting| setting.borrow().contains(&id))
                    .unwrap_or(false)
                {
                    return;
                }
                // A real selection — the cleared state is over.
                COMBO_CLEARED.with(|cleared| cleared.borrow_mut().remove(&id));
                // GTK_INVALID_LIST_POSITION (u32::MAX) means
                // nothing is selected; the user's pick always
                // has a position.
                if combo.selected() != u32::MAX && let Some(core) = lookup(id) {
                    core.raise_current_index_changed();
                }
            });
            (combo.upcast(), None, None)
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
        Kind::RadioButton => {
            let check = gtk4::CheckButton::new();
            // The toggled handler plays the part of BN_CLICKED: the
            // portable group dance runs from radio_button_clicked.
            let toggled = check.connect_toggled(move |_| {
                if let Some(core) = lookup(id) {
                    crate::widgets::radio_button_clicked(&core);
                }
            });
            (check.upcast(), Some(toggled), None)
        }
        Kind::CustomWidget | Kind::ImageView => {
            let area = gtk4::DrawingArea::new();
            // The draw callback is the portable paint: GTK hands us
            // the cairo context of this frame. PaintMode has no
            // effect here (see canvas::PaintMode) — GTK composites
            // the frame itself, so unpainted pixels show the theme
            // background either way. An ImageView is walk's
            // CustomWidget subclass — same drawing area.
            area.set_draw_func(move |_area, cr, width, height| {
                if let Some(core) = lookup(id) {
                    let canvas = Canvas::from_context(cr.to_raw_none() as isize);
                    core.raise_paint(canvas, Rectangle::new(0, 0, width, height));
                }
            });
            (area.upcast(), None, None)
        }
        // walk's Spacer: an empty child (its size comes from the
        // portable flags; walk registers its own spacer class).
        Kind::Spacer => (Fixed::new().upcast(), None, None),
        // walk's TableView: a tree view showing a flat list (GTK4
        // has no list view widget; TreeView+ListStore is the
        // equivalent — the example's rows behave as walk's do).
        Kind::TableView => {
            let view = TreeView::new();
            let _ = view.selection().connect_changed(move |_| {
                if SETTING_TABLE
                    .try_with(|setting| setting.borrow().contains(&id))
                    .unwrap_or(false)
                {
                    return;
                }
                if let Some(core) = lookup(id) {
                    core.raise_table_selection_changed();
                }
            });
            // walk's ItemActivated: a double-click or Enter on a
            // row (GTK's row-activated), carrying the row index.
            let _ = view.connect_row_activated(move |_, path, _| {
                if let Some(core) = lookup(id)
                    && let Some(index) = path.indices().first().copied()
                {
                    core.raise_table_item_activated(index as usize);
                }
            });
            (view.upcast(), None, None)
        }
        // walk's NewTreeView: the tree with a text column; the
        // selection, the activation and the expansion are the
        // walk events (a programmatic selection publishes too, as
        // walk's TVN_SELCHANGED does).
        Kind::TreeView => {
            let view = TreeView::new();
            let column = TreeViewColumn::new();
            let renderer = CellRendererText::new();
            column.pack_start(&renderer, true);
            column.add_attribute(&renderer, "text", 0);
            view.append_column(&column);

            let _ = view.selection().connect_changed(move |_| {
                if SETTING_TREE
                    .try_with(|setting| setting.borrow().contains(&id))
                    .unwrap_or(false)
                {
                    return;
                }
                if let Some(core) = lookup(id) {
                    core.raise_tree_current_item_changed();
                }
            });
            let _ = view.connect_row_activated(move |_, _, _| {
                if let Some(core) = lookup(id) {
                    core.raise_tree_item_activated();
                }
            });
            // The first expansion populates the row's children
            // (walk's TVN_ITEMEXPANDING -> insertChildren), and
            // both directions publish ExpandedChanged.
            let _ = view.connect_row_expanded(move |view, _iter, path| {
                populate_tree_row(id, view, path);
                if let (Some(core), Some(item)) = (lookup(id), tree_item_at_path(id, path)) {
                    crate::treeview::raise_expanded_changed(&core, item);
                }
            });
            let _ = view.connect_row_collapsed(move |_, _, path| {
                if let (Some(core), Some(item)) = (lookup(id), tree_item_at_path(id, path)) {
                    crate::treeview::raise_expanded_changed(&core, item);
                }
            });
            (view.upcast(), None, None)
        }
        // walk's splitterWindowClass: a plain container that
        // positions its children itself; the resize tick drives
        // the reposition (start_layout routes to the splitter).
        Kind::Splitter => {
            let fixed = Fixed::new();
            relayout_on_resize(&fixed, id);
            (fixed.upcast(), None, None)
        }
        // walk's splitterHandle: a thin child that carries the
        // drag events — motion plus press/release, with the
        // payload read after the publish.
        Kind::Sash => {
            use gtk4::gdk::prelude::*;
            let fixed = Fixed::new();
            let motion = gtk4::EventControllerMotion::new();
            let _ = motion.connect_motion(move |_, x, y| {
                if let Some(core) = lookup(id) {
                    core.raise_mouse(2, x as i32, y as i32, crate::widgets::MouseButton::Left);
                }
            });
            fixed.add_controller(motion);
            let click = gtk4::GestureClick::new();
            let _ = click.connect_pressed(move |_, _, x, y| {
                if let Some(core) = lookup(id) {
                    core.raise_mouse(0, x as i32, y as i32, crate::widgets::MouseButton::Left);
                }
            });
            let _ = click.connect_released(move |gesture, n_press, x, y| {
                if let Some(core) = lookup(id) {
                    let button = if gesture.current_button() == gtk4::gdk::BUTTON_SECONDARY {
                        crate::widgets::MouseButton::Right
                    } else {
                        crate::widgets::MouseButton::Left
                    };
                    let which = if n_press >= 2 { 3 } else { 1 };
                    core.raise_mouse(which, x as i32, y as i32, button);
                }
            });
            fixed.add_controller(click);
            (fixed.upcast(), None, None)
        }
        // An external widget: the class name is a Windows
        // concept — GTK makes a plain container (documented),
        // the same widget API everywhere.
        Kind::External => (Fixed::new().upcast(), None, None),
        // MDI is Windows-only (the multiplatform note: GTK has
        // no child windows inside a window) — never created
        // here; the arm keeps the match total.
        Kind::MdiChild => (Fixed::new().upcast(), None, None),
        // The browser: WebKitGTK's view directly in our Fixed
        // hierarchy (REVIEW: xui keeps controlling allocation).
        // Never reached feature-less — WebView::new fails first.
        #[cfg(feature = "webview")]
        Kind::WebView => (super::webview_linux::new_widget(), None, None),
        #[cfg(not(feature = "webview"))]
        Kind::WebView => (Fixed::new().upcast(), None, None),
        Kind::GroupBox => (Fixed::new().upcast(), None, None),
        // GTK has no status bar control (walk's
        // msctls_statusbar32): a plain box whose children the
        // portable apply builds — labels with separators, as the
        // parts of the Win32 control.
        Kind::StatusBar => (
            gtk4::Box::new(gtk4::Orientation::Horizontal, 0).upcast(),
            None,
            None,
        ),
        // walk's TabWidget hosts an inner tab control; GTK has the
        // notebook itself — pages are appended by tabwidget_add
        // (a widget with a parent cannot join a notebook).
        Kind::TabWidget => {
            let notebook = gtk4::Notebook::new();
            let _ = notebook.connect_switch_page(move |_notebook, _page, page_num| {
                if SETTING_TAB.with(|setting| setting.borrow().contains(&id)) {
                    return;
                }
                if let Some(tab) = lookup(id) {
                    crate::widgets::apply_current(&tab, page_num as usize);
                }
            });
            (notebook.upcast(), None, None)
        }
        // walk's NumberEdit: GTK's native spin button carries the
        // same value/range/increment story (with the arrows walk
        // bolts onto its edit). Digits0 matches walk's default
        // integer formatting; xalign right matches ES_RIGHT.
        Kind::NumberEdit => {
            // Step of 1: walk's default increment. (GTK4 removed
            // entry alignment, so the right-align of walk's
            // ES_RIGHT has no equivalent here.)
            let spin = gtk4::SpinButton::with_range(f64::MIN, f64::MAX, 1.0);
            spin.set_digits(0);
            spin.set_value(0.0);
            let _ = spin.connect_value_changed(move |spin| {
                if SETTING_TEXT
                    .try_with(|setting| setting.borrow().contains(&id))
                    .unwrap_or(false)
                {
                    return;
                }
                if let Some(core) = lookup(id) {
                    crate::widgets::NumberEdit(core.clone()).commit(spin.value());
                }
            });
            (spin.upcast(), None, None)
        }
        // walk's DateEdit is the Win32 SysDateTimePick32; GTK
        // ships no date editor, so an entry with a GtkCalendar
        // popover in a box carries the value — the native
        // calendar for picking, an ISO date for display (walk's
        // Win32 format string has no GTK equivalent).
        Kind::DateEdit => {
            let date_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
            let entry = gtk4::Entry::new();
            entry.set_width_chars(12);
            let button = gtk4::MenuButton::new();
            button.set_icon_name("x-office-calendar-symbolic");
            let popover = gtk4::Popover::new();
            let calendar = gtk4::Calendar::new();
            popover.set_child(Some(&calendar));
            button.set_popover(Some(&popover));
            if title != "none" {
                let today = local_today();
                entry.set_text(&today.to_string());
                if let Some(today) = glib_date(today) {
                    calendar.select_day(&today);
                }
            }
            date_box.append(&entry);
            date_box.append(&button);
            // A calendar pick fills the entry and commits.
            {
                let entry = entry.clone();
                calendar.connect_day_selected(move |cal| {
                    if SETTING_DATE_TIME
                        .try_with(|setting| setting.borrow().contains(&id))
                        .unwrap_or(false)
                    {
                        return;
                    }
                    let Some(date) = calendar_date(cal) else {
                        return;
                    };
                    entry.set_text(&date.to_string());
                    if let Some(core) = lookup(id) {
                        crate::widgets::DateEdit(core).commit(Some(date));
                    }
                });
            }
            // The entry accepts typed dates: Enter commits, a
            // failed parse restores the displayed value (walk's
            // edit refuses invalid input the same way).
            {
                let entry = entry.clone();
                entry.connect_activate(move |entry| date_entry_commit(id, entry));
                let focus = gtk4::EventControllerFocus::new();
                focus.connect_leave({
                    let entry = entry.clone();
                    move |_| date_entry_commit(id, &entry)
                });
                entry.add_controller(focus);
            }
            DATE_EDITS.with(|parts| {
                parts.borrow_mut().insert(
                    id,
                    DateEditParts {
                        entry: entry.clone(),
                        calendar,
                    },
                );
            });
            (date_box.upcast(), None, None)
        }
        // walk shows time inside DateEdit's format string; xui's
        // TimeEdit is hour:minute:second spin buttons — GTK has
        // no native time picker (and walk never exposes the
        // up/down spinner either).
        Kind::TimeEdit => {
            let time_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            let hour = gtk4::SpinButton::with_range(0.0, 23.0, 1.0);
            let minute = gtk4::SpinButton::with_range(0.0, 59.0, 1.0);
            let second = gtk4::SpinButton::with_range(0.0, 59.0, 1.0);
            for spin in [&hour, &minute, &second] {
                spin.set_digits(0);
                spin.set_value(0.0);
            }
            let colon = gtk4::Label::new(Some(":"));
            let second_colon = gtk4::Label::new(Some(":"));
            time_box.append(&hour);
            time_box.append(&colon);
            time_box.append(&minute);
            time_box.append(&second_colon);
            time_box.append(&second);
            for spin in [&hour, &minute, &second] {
                let spin = spin.clone();
                spin.connect_value_changed(move |_| time_commit(id));
            }
            TIME_EDITS.with(|parts| {
                parts.borrow_mut().insert(
                    id,
                    TimeEditParts {
                        hour,
                        minute,
                        second,
                        second_colon,
                    },
                );
            });
            (time_box.upcast(), None, None)
        }
        // walk's toolbar: a flat row; GTK4 has no toolbar widget,
        // so buttons and separators fill a box (like the status
        // bar's parts).
        Kind::ToolBar => (
            gtk4::Box::new(gtk4::Orientation::Horizontal, 2).upcast(),
            None,
            None,
        ),
    };

    if kind == Kind::GroupBox {
        // The frame is chrome: sys-internal, resized with the
        // container in set_bounds, carrying the title (walk's
        // hWndGroupBox). Children are siblings of it inside the
        // container, so walk's layout places them directly.
        let frame = gtk4::Frame::new(None);
        frame.set_size_request(80, 24);
        // walk measures the title as the height of "gM"; a probe
        // label with the same font gives GTK's equivalent.
        let probe = gtk4::Label::new(Some("gM"));
        let (_, title_height, _, _) = probe.measure(gtk4::Orientation::Vertical, -1);

        if let Ok(fixed) = created.clone().downcast::<Fixed>() {
            fixed.put(&frame, 0.0, 0.0);
        }
        let frame_id = next_id();
        WIDGETS.with(|widgets| {
            widgets.borrow_mut().insert(frame_id, Native {
                widget: frame.upcast(),
                toggled: None,
                value_changed: None,
            });
        });
        FRAMES.with(|frames| {
            frames.borrow_mut().insert(id, frame_id);
        });
        INSETS.with(|insets| {
            insets.borrow_mut().insert(
                id,
                Margins {
                    h_near: 1,
                    v_near: title_height.max(0),
                    h_far: 1,
                    v_far: 4,
                },
            );
        });
    }

    // Pages for a tab widget are appended by tabwidget_add (the
    // notebook requires a parentless widget); everything else is
    // put in the parent's fixed container below.
    let under_notebook = parent
        .and_then(lookup)
        .is_some_and(|parent| parent.kind == Kind::TabWidget);
    // Top-level windows are not put in a container: a dialog's
    // `parent` argument is its owner (transient_for on GTK, the
    // owner HWND on Windows), not a parent widget.
    let toplevel = matches!(kind, Kind::MainWindow | Kind::Dialog);
    if let Some(parent_id) = parent
        && !under_notebook
        && !toplevel
    {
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

/// The top-level form id for `id` — layout passes start at the
/// window (`start_layout` debug-asserts a window kind), so a
/// deferred re-layout reached from a nested widget must target
/// the form root.
fn form_root(mut id: NativeId) -> NativeId {
    while let Some(core) = lookup(id) {
        let Some(parent) = core.parent.borrow().upgrade() else {
            break;
        };
        id = parent.id;
    }
    id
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

/// Wakes the UI thread to drain `queue_posted_text` for `id` —
/// a global idle callback (not `_local`: it arrives from other
/// threads), which looks the control up on the UI thread.
/// One non-blocking pass of the GLib main context (see
/// `Application::pump_events`).
/// The root directory — Unix has the one (walk's `DriveNames`
/// returns the drives on Windows).
pub(crate) fn drive_names() -> Vec<String> {
    vec!["/".to_string()]
}

pub(crate) fn pump_events() {
    while gtk4::glib::MainContext::default().iteration(false) {}
}

/// The window with this id is gone: this backend keeps no extra
/// id-keyed maps beyond the portable ones (REVIEW: removal
/// paths), so there is nothing to drop here.
pub(crate) fn forget_native_window(_id: NativeId) {}

/// The window with this id is gone: drop the browser engine
/// keyed by it (REVIEW: removal paths).
pub(crate) fn forget_webview(id: NativeId) {
    #[cfg(feature = "webview")]
    super::webview_linux::forget_engine(id);
    #[cfg(not(feature = "webview"))]
    let _ = id;
}

#[cfg(feature = "webview")]
pub(crate) fn webview_create(host: NativeId) -> Result<()> {
    super::webview_linux::start(host)
}

#[cfg(feature = "webview")]
pub(crate) fn webview_navigate(id: NativeId, uri: &str) -> Result<()> {
    super::webview_linux::navigate(id, uri)
}

#[cfg(feature = "webview")]
pub(crate) fn webview_load_html(id: NativeId, html: &str) -> Result<()> {
    super::webview_linux::load_html(id, html)
}

pub(crate) fn post_wake(id: NativeId, generation: u32) {
    let _ = glib::idle_add(move || {
        // Generation check (REVIEW: a destroyed widget's id can
        // be reused): a poke for the dead widget must not drain
        // the new one.
        if lookup(id).is_some_and(|core| core.generation == generation) {
            crate::widgets::drain_posted_text(id, generation);
            crate::progressindicator::drain(id);
            crate::application::drain_synchronized(id);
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

/// The window's periodic UI timers (gh-6): one GLib timeout per
/// timer, the source stored against its id so `stop_timer` can
/// cancel it. The closure captures only the window, generation
/// and timer id — never the handler, which the portable registry
/// owns.
pub(crate) fn start_timer(
    window: NativeId,
    generation: u32,
    timer: TimerId,
    milliseconds: u32,
) -> Result<()> {
    let source = glib::timeout_add_local(Duration::from_millis(u64::from(milliseconds)), move || {
        if crate::timer::fire(window, generation, timer) {
            glib::ControlFlow::Continue
        } else {
            WINDOW_TIMER_SOURCES.with(|sources| sources.borrow_mut().remove(&timer));
            glib::ControlFlow::Break
        }
    });
    // Installed before any tick can run: `timeout_add_local`
    // never invokes the closure inline.
    WINDOW_TIMER_SOURCES.with(|sources| sources.borrow_mut().insert(timer, source));
    Ok(())
}

pub(crate) fn stop_timer(_window: NativeId, timer: TimerId) {
    if let Some(source) = WINDOW_TIMER_SOURCES.with(|sources| sources.borrow_mut().remove(&timer)) {
        source.remove();
    }
}

pub(crate) fn destroy(id: NativeId) {
    // try_with throughout: a Core can drop while these thread
    // locals are already tearing down (menu action closures keep
    // widget handles alive until their own thread locals die).
    //
    // A group box's frame is destroyed with its container.
    let frame_id = FRAMES
        .try_with(|frames| frames.borrow_mut().remove(&id))
        .unwrap_or(None);
    let frame = frame_id.and_then(|frame_id| {
        WIDGETS
            .try_with(|widgets| widgets.borrow_mut().remove(&frame_id))
            .unwrap_or(None)
    });
    // `root()` guard: a window destroyed earlier already unrooted
    // its subtree, and unparenting a rootless widget trips GTK's
    // `gtk_widget_unroot` assertion (children can outlive the
    // window — a test holds them past the close).
    if let Some(frame) = frame
        && frame.widget.parent().is_some()
        && frame.widget.root().is_some()
    {
        frame.widget.unparent();
    }
    let _ = INSETS.try_with(|insets| {
        insets.borrow_mut().remove(&id);
    });

    // A dialog's nested loop ends here: `gtk_window_destroy` does
    // not emit close-request (that signal is for user closes), so
    // without this the modal wait would never wake. The
    // close-request handler above covers the user-close path.
    let _ = MODAL_LOOPS.try_with(|loops| {
        if let Some(main_loop) = loops.borrow_mut().remove(&id) {
            main_loop.quit();
        }
    });

    let Some(native) = WIDGETS
        .try_with(|widgets| widgets.borrow_mut().remove(&id))
        .unwrap_or(None)
    else {
        return;
    };
    let widget = native.widget;
    if let Ok(window) = widget.clone().downcast::<Window>() {
        // Only a realized window goes through `gtk_window_destroy`:
        // that path unroots the child, and a window that was never
        // shown has a child whose root was never set (the root
        // propagates on realize) — `gtk_widget_unroot` then asserts.
        // An unrealized window needs no destroy call: dropping our
        // reference finalizes it, and GTK's own dispose handles the
        // unrealized subtree.
        if window.is_realized() {
            window.destroy();
        }
    } else if widget.parent().is_some() && widget.root().is_some() {
        // Children are unparented with their container; only while
        // still attached AND rooted — after the window is gone the
        // subtree is already rootless, and `unparent` would assert
        // (gtk_widget_unroot requires a root).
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
    if let Some(view) = TEXT_VIEWS.with(|views| views.borrow().get(&id).cloned()) {
        view.set_editable(!read_only);
        return Ok(());
    }
    let widget = widget(id)?;
    let entry = widget
        .downcast::<gtk4::Entry>()
        .map_err(|_| Error::Unsupported("set_read_only on a non-entry"))?;
    entry.set_editable(!read_only);
    Ok(())
}

pub(crate) fn read_only(id: NativeId) -> bool {
    if let Some(view) = TEXT_VIEWS.with(|views| views.borrow().get(&id).cloned()) {
        return !view.is_editable();
    }
    widget(id)
        .ok()
        .and_then(|widget| widget.downcast::<gtk4::Entry>().ok())
        .is_some_and(|entry| !entry.is_editable())
}

/// Masks or reveals a LineEdit's content: the GTK entry masks
/// with its own invisible-character setting (`visibility`).
pub(crate) fn set_password(id: NativeId, password: bool) -> Result<()> {
    let widget = widget(id)?;
    let entry = widget
        .downcast::<gtk4::Entry>()
        .map_err(|_| Error::Unsupported("set_password on a non-entry"))?;
    entry.set_visibility(!password);
    Ok(())
}

pub(crate) fn password(id: NativeId) -> bool {
    widget(id)
        .ok()
        .and_then(|widget| widget.downcast::<gtk4::Entry>().ok())
        // gtk4 0.11 has no `is_visibility` getter; the flag is
        // the entry's `visibility` property (set_visibility
        // writes it).
        .is_some_and(|entry| !entry.property::<bool>("visibility"))
}

pub(crate) fn invalidate(id: NativeId) {
    if let Ok(widget) = widget(id) {
        widget.queue_draw();
    }
}

/// walk's `textEditLayoutItem.HeightForWidth`: the height the text
/// needs at `width` — the view wrapped at that width plus the
/// scrolled window's chrome, which GTK reports through measure.
pub(crate) fn height_for_width(id: NativeId, width: i32) -> i32 {
    widget(id)
        .map(|widget| widget.measure(gtk4::Orientation::Vertical, width).1)
        .unwrap_or(0)
}

/// Runs `f` with the cairo context a draw callback handed us: the
/// canvas id is the raw `cairo_t` pointer, borrowed from GTK — not
/// owned, hence `ManuallyDrop`.
fn with_cairo<R>(canvas: NativeId, f: impl FnOnce(&gtk4::cairo::Context) -> R) -> R {
    let cr = std::mem::ManuallyDrop::new(unsafe {
        gtk4::cairo::Context::from_raw_full(canvas as *mut gtk4::cairo::ffi::cairo_t)
    });
    f(&cr)
}

fn set_source(cr: &gtk4::cairo::Context, color: Color) {
    cr.set_source_rgb(
        f64::from(color.r) / 255.0,
        f64::from(color.g) / 255.0,
        f64::from(color.b) / 255.0,
    );
}

pub(crate) fn canvas_fill_rect(canvas: NativeId, rect: Rectangle, color: Color) {
    with_cairo(canvas, |cr| {
        cr.rectangle(
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.width),
            f64::from(rect.height),
        );
        set_source(cr, color);
        let _ = cr.fill();
    });
}

/// Straight RGBA → premultiplied BGRA (cairo's `ARgb32` layout),
/// shared by the image view, bitmap and hatch paths.
fn premultiplied_bgra(pixels: &image::RgbaImage) -> Vec<u8> {
    let mut data = Vec::with_capacity(pixels.pixels().len());
    for pixel in pixels.pixels() {
        let alpha = u16::from(pixel[3]);
        data.push((u16::from(pixel[2]) * alpha / 255) as u8);
        data.push((u16::from(pixel[1]) * alpha / 255) as u8);
        data.push((u16::from(pixel[0]) * alpha / 255) as u8);
        data.push(pixel[3]);
    }
    data
}

pub(crate) fn canvas_draw_image(canvas: NativeId, image: &image::RgbaImage, bounds: Rectangle) {
    // cairo's ARgb32 is premultiplied BGRA; our pixels are
    // straight RGBA — reorder and premultiply once per draw.
    let data = premultiplied_bgra(image);
    with_cairo(canvas, |cr| {
        let Ok(surface) = gtk4::cairo::ImageSurface::create_for_data(
            data,
            gtk4::cairo::Format::ARgb32,
            image.width() as i32,
            image.height() as i32,
            (image.width() * 4) as i32,
        ) else {
            return;
        };
        let scale_x = if image.width() > 0 {
            f64::from(bounds.width) / f64::from(image.width())
        } else {
            1.0
        };
        let scale_y = if image.height() > 0 {
            f64::from(bounds.height) / f64::from(image.height())
        } else {
            1.0
        };
        let _ = cr.save();
        cr.translate(f64::from(bounds.x), f64::from(bounds.y));
        cr.scale(scale_x, scale_y);
        let _ = cr.set_source_surface(&surface, 0.0, 0.0);
        let _ = cr.paint();
        let _ = cr.restore();
    });
}

pub(crate) fn canvas_stroke_rect(canvas: NativeId, rect: Rectangle, color: Color) {
    // Half-pixel inset: cairo strokes straddle the path, so an
    // integer-aligned outline would be blurred across two pixels.
    with_cairo(canvas, |cr| {
        cr.rectangle(
            f64::from(rect.x) + 0.5,
            f64::from(rect.y) + 0.5,
            f64::from((rect.width - 1).max(0)),
            f64::from((rect.height - 1).max(0)),
        );
        set_source(cr, color);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    });
}

pub(crate) fn canvas_draw_line(canvas: NativeId, from: Point, to: Point, color: Color) {
    with_cairo(canvas, |cr| {
        cr.move_to(f64::from(from.x), f64::from(from.y));
        cr.line_to(f64::from(to.x), f64::from(to.y));
        set_source(cr, color);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    });
}

pub(crate) fn canvas_draw_text(
    canvas: NativeId,
    rect: Rectangle,
    text: &str,
    color: Color,
    alignment: Alignment2D,
) {
    with_cairo(canvas, |cr| {
        // Clip to the rect, as DrawText does on Windows.
        let _ = cr.save();
        cr.rectangle(
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.width),
            f64::from(rect.height),
        );
        cr.clip();

        // The platform's default face at a fixed size: walk passes a
        // font, xui does not expose font selection yet.
        cr.select_font_face(
            "sans",
            gtk4::cairo::FontSlant::Normal,
            gtk4::cairo::FontWeight::Normal,
        );
        cr.set_font_size(13.0);
        set_source(cr, color);

        let extents = match cr.text_extents(text) {
            Ok(extents) => extents,
            Err(_) => {
                let _ = cr.restore();
                return;
            }
        };
        let width = extents.width();
        let height = extents.height();
        let y_bearing = extents.y_bearing();

        let x = match alignment.h() {
            HAlign::Near => f64::from(rect.x),
            HAlign::Center => f64::from(rect.x) + (f64::from(rect.width) - width) / 2.0,
            HAlign::Far => f64::from(rect.x + rect.width) - width,
        };
        // cairo positions text by its baseline: y_bearing is the
        // (negative) distance from the baseline to the ink top.
        let top = match alignment.v() {
            VAlign::Near => f64::from(rect.y),
            VAlign::Center => f64::from(rect.y) + (f64::from(rect.height) - height) / 2.0,
            VAlign::Far => f64::from(rect.y + rect.height) - height,
        };

        cr.move_to(x, top - y_bearing);
        let _ = cr.show_text(text);
        let _ = cr.restore();
    });
}

pub(crate) fn bitmap_create(
    size: Size,
    pixels: Option<&image::RgbaImage>,
) -> Result<NativeId> {
    let surface = match pixels {
        Some(pixels) => gtk4::cairo::ImageSurface::create_for_data(
            premultiplied_bgra(pixels),
            gtk4::cairo::Format::ARgb32,
            size.width,
            size.height,
            size.width * 4,
        ),
        None => gtk4::cairo::ImageSurface::create(
            gtk4::cairo::Format::ARgb32,
            size.width,
            size.height,
        ),
    }
    .map_err(|error| Error::Platform(format!("bitmap surface: {error}")))?;
    let id = next_id();
    BITMAPS.with(|bitmaps| bitmaps.borrow_mut().insert(id, surface));
    Ok(id)
}

pub(crate) fn bitmap_destroy(id: NativeId) {
    // The context first: it may hold a reference to the surface.
    BITMAP_CONTEXTS.with(|contexts| contexts.borrow_mut().remove(&id));
    BITMAPS.with(|bitmaps| bitmaps.borrow_mut().remove(&id));
}

pub(crate) fn canvas_from_bitmap(bitmap: NativeId) -> NativeId {
    let Some(surface) = BITMAPS.with(|bitmaps| bitmaps.borrow().get(&bitmap).cloned()) else {
        return 0;
    };
    BITMAP_CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        use std::collections::hash_map::Entry;
        let entry = match contexts.entry(bitmap) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => match gtk4::cairo::Context::new(&surface) {
                Ok(context) => entry.insert(context),
                Err(_) => return 0,
            },
        };
        entry.to_raw_none() as isize
    })
}

pub(crate) fn canvas_draw_bitmap(canvas: NativeId, bitmap: NativeId, at: Point) {
    let Some(surface) = BITMAPS.with(|bitmaps| bitmaps.borrow().get(&bitmap).cloned()) else {
        return;
    };
    with_cairo(canvas, |cr| {
        let _ = cr.save();
        let _ = cr.set_source_surface(&surface, f64::from(at.x), f64::from(at.y));
        let _ = cr.paint();
        let _ = cr.restore();
    });
}

pub(crate) fn canvas_fill_rect_pattern(
    canvas: NativeId,
    bitmap: NativeId,
    rect: Rectangle,
) {
    let Some(surface) = BITMAPS.with(|bitmaps| bitmaps.borrow().get(&bitmap).cloned()) else {
        return;
    };
    with_cairo(canvas, |cr| {
        let _ = cr.save();
        // The bitmap sits at the rect's origin and repeats across
        // it (walk's BitmapBrush through FillRectangle).
        let _ = cr.set_source_surface(&surface, f64::from(rect.x), f64::from(rect.y));
        cr.source().set_extend(gtk4::cairo::Extend::Repeat);
        cr.rectangle(
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.width),
            f64::from(rect.height),
        );
        let _ = cr.fill();
        let _ = cr.restore();
    });
}

pub(crate) fn canvas_fill_ellipse(
    canvas: NativeId,
    rect: Rectangle,
    color: Color,
    hatched: bool,
) {
    if rect.width <= 0 || rect.height <= 0 {
        return;
    }
    with_cairo(canvas, |cr| {
        let _ = cr.save();
        let center_x = f64::from(rect.x) + f64::from(rect.width) / 2.0;
        let center_y = f64::from(rect.y) + f64::from(rect.height) / 2.0;
        let radius_x = f64::from(rect.width) / 2.0;
        let radius_y = f64::from(rect.height) / 2.0;
        cr.translate(center_x, center_y);
        cr.scale(radius_x, radius_y);
        cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
        if hatched {
            // GDI's HS_CROSS, approximated with a small tile whose
            // gaps are transparent — like GDI's hatch, what is
            // underneath shows through.
            let mut tile = vec![0u8; 6 * 6 * 4];
            let mut paint = |x: usize, y: usize| {
                let offset = (y * 6 + x) * 4;
                tile[offset] = color.b;
                tile[offset + 1] = color.g;
                tile[offset + 2] = color.r;
                tile[offset + 3] = 0xFF;
            };
            for index in 0..6 {
                paint(0, index);
                paint(index, 0);
            }
            let Ok(pattern) = gtk4::cairo::ImageSurface::create_for_data(
                tile,
                gtk4::cairo::Format::ARgb32,
                6,
                6,
                6 * 4,
            ) else {
                let _ = cr.restore();
                return;
            };
            // The clip is fixed in device coordinates once set, so
            // the pattern can be placed in untransformed space.
            cr.clip();
            cr.identity_matrix();
            let _ = cr.set_source_surface(&pattern, f64::from(rect.x), f64::from(rect.y));
            cr.source().set_extend(gtk4::cairo::Extend::Repeat);
            let _ = cr.paint();
        } else {
            set_source(cr, color);
            let _ = cr.fill();
        }
        let _ = cr.restore();
    });
}

pub(crate) fn canvas_draw_line_styled(
    canvas: NativeId,
    from: Point,
    to: Point,
    color: Color,
    width: i32,
    dash: crate::LineDash,
) {
    with_cairo(canvas, |cr| {
        let _ = cr.save();
        set_source(cr, color);
        cr.set_line_width(f64::from(width.max(1)));
        if matches!(dash, crate::LineDash::Dash) {
            // GDI+ uses a proportional default pattern; a
            // width-scaled dash keeps the look close.
            cr.set_dash(&[f64::from(width.max(1)), f64::from(width.max(1))], 0.0);
        }
        cr.move_to(f64::from(from.x), f64::from(from.y));
        cr.line_to(f64::from(to.x), f64::from(to.y));
        let _ = cr.stroke();
        let _ = cr.restore();
    });
}

pub(crate) fn canvas_draw_polyline(
    canvas: NativeId,
    points: &[Point],
    color: Color,
    width: i32,
    dash: crate::LineDash,
) {
    with_cairo(canvas, |cr| {
        let _ = cr.save();
        set_source(cr, color);
        cr.set_line_width(f64::from(width.max(1)));
        if matches!(dash, crate::LineDash::Dash) {
            cr.set_dash(&[f64::from(width.max(1)), f64::from(width.max(1))], 0.0);
        }
        if let Some((first, rest)) = points.split_first() {
            cr.move_to(f64::from(first.x), f64::from(first.y));
            for point in rest {
                cr.line_to(f64::from(point.x), f64::from(point.y));
            }
            let _ = cr.stroke();
        }
        let _ = cr.restore();
    });
}

/// walk's `Canvas.DrawText(text, font, color, bounds, format)`:
/// cairo's toy font API stands in for walk's `DrawTextEx` font
/// selection (Pango would need the `pangocairo` crate), with a
/// greedy word wrap for the `TextWordbreak` flag.
pub(crate) fn canvas_draw_text_styled(
    canvas: NativeId,
    rect: Rectangle,
    text: &str,
    font: Option<&crate::Font>,
    color: Color,
    alignment: Alignment2D,
    word_break: bool,
) {
    with_cairo(canvas, |cr| {
        // Clip to the rect, as DrawText does on Windows.
        let _ = cr.save();
        cr.rectangle(
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.width),
            f64::from(rect.height),
        );
        cr.clip();

        match font {
            Some(font) => {
                cr.select_font_face(
                    &font.family,
                    if font.italic {
                        gtk4::cairo::FontSlant::Italic
                    } else {
                        gtk4::cairo::FontSlant::Normal
                    },
                    if font.bold {
                        gtk4::cairo::FontWeight::Bold
                    } else {
                        gtk4::cairo::FontWeight::Normal
                    },
                );
                // Points → pixels at GTK's fixed 96 dpi (walk
                // scales by the font's DPI).
                cr.set_font_size(f64::from(font.point_size) * 96.0 / 72.0);
            }
            None => {
                cr.select_font_face(
                    "sans",
                    gtk4::cairo::FontSlant::Normal,
                    gtk4::cairo::FontWeight::Normal,
                );
                cr.set_font_size(13.0);
            }
        }
        set_source(cr, color);

        if word_break {
            draw_wrapped(cr, text, rect, alignment);
        } else {
            let Ok(extents) = cr.text_extents(text) else {
                let _ = cr.restore();
                return;
            };
            let width = extents.width();
            let height = extents.height();
            let y_bearing = extents.y_bearing();
            let x = match alignment.h() {
                HAlign::Near => f64::from(rect.x),
                HAlign::Center => f64::from(rect.x) + (f64::from(rect.width) - width) / 2.0,
                HAlign::Far => f64::from(rect.x + rect.width) - width,
            };
            let top = match alignment.v() {
                VAlign::Near => f64::from(rect.y),
                VAlign::Center => f64::from(rect.y) + (f64::from(rect.height) - height) / 2.0,
                VAlign::Far => f64::from(rect.y + rect.height) - height,
            };
            cr.move_to(x, top - y_bearing);
            let _ = cr.show_text(text);
        }
        let _ = cr.restore();
    });
}

/// A greedy word wrap drawn at the rect's top (walk's
/// `TextWordbreak`): the toy API has no wrap of its own, so words
/// are fitted line by line and the rect's clip bounds the result.
fn draw_wrapped(cr: &gtk4::cairo::Context, text: &str, rect: Rectangle, alignment: Alignment2D) {
    let Ok(extents) = cr.font_extents() else {
        return;
    };
    let line_height = extents.height().max(1.0);
    let max_width = f64::from(rect.width);
    let mut baseline = f64::from(rect.y) + extents.ascent();

    let show_line = |cr: &gtk4::cairo::Context, line: &str, baseline: f64| {
        let Ok(extents) = cr.text_extents(line) else {
            return;
        };
        let x = match alignment.h() {
            HAlign::Near => f64::from(rect.x),
            HAlign::Center => f64::from(rect.x) + (f64::from(rect.width) - extents.width()) / 2.0,
            HAlign::Far => f64::from(rect.x + rect.width) - extents.width(),
        };
        cr.move_to(x, baseline);
        let _ = cr.show_text(line);
    };

    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        let width = cr
            .text_extents(&candidate)
            .map(|extents| extents.width())
            .unwrap_or(0.0);
        if !line.is_empty() && width > max_width {
            show_line(cr, &line, baseline);
            baseline += line_height;
            line = word.to_string();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        show_line(cr, &line, baseline);
    }
}

/// Builds (or rebuilds) the window's menu bar. GTK4 windows hold
/// a single child, so the menubar and the fixed container share a
/// vertical box; rebuilding is v1's update mechanism (walk updates
/// items in place).
/// walk's `OnDropFiles`: a file-list drop target on the window.
/// GTK4's target receives a `gdk::FileList` for file drops.
pub(crate) fn enable_drops(id: NativeId) {
    let Ok(window) = widget(id).and_then(|widget| {
        widget
            .downcast::<gtk4::Window>()
            .map_err(|_| Error::Invalid("not a window".into()))
    }) else {
        return;
    };
    let target = gtk4::DropTarget::new(
        <gtk4::gdk::FileList as gtk4::glib::types::StaticType>::static_type(),
        gtk4::gdk::DragAction::COPY,
    );
    let _ = target.connect_drop(move |_target, value, _x, _y| {
        let Ok(list) = value.get::<gtk4::gdk::FileList>() else {
            return false;
        };
        let files: Vec<std::path::PathBuf> =
            list.files().iter().filter_map(|file| file.path()).collect();
        if let Some(core) = lookup(id) {
            core.raise_drop_files(files);
        }
        true
    });
    window.add_controller(target);
}

// The tree-view API is soft-deprecated (see the aliases); the
// allow covers its methods too — nothing else here is deprecated.
#[allow(deprecated)]
pub(crate) fn table_set_content(id: NativeId, spec: &crate::sys::TableContentSpec) -> Result<()> {
    use crate::geometry::HAlign;
    use gtk4::glib::prelude::ToValue;
    use gtk4::glib::types::StaticType;
    let Ok(view_widget) = widget(id) else {
        return Err(Error::Invalid("table view is gone".into()));
    };
    let Ok(view) = view_widget.downcast::<TreeView>() else {
        return Err(Error::Invalid("not a table view".into()));
    };

    // Columns from scratch only when they changed (walk's
    // SetModel leaves them alone; user drags survive a refresh).
    if !spec.skip_columns {
        let old_columns = TABLE_COLUMNS.with(|columns| columns.borrow_mut().remove(&id));
        for column in old_columns.into_iter().flatten() {
            view.remove_column(&column);
        }
    }

    // The store's shape is the widget's column count (a refresh
    // with skipped native columns still carries it); one dummy
    // column if the table has none yet, so GTK never sees
    // `n_columns > 0` violated.
    let store_columns = spec.column_count.max(1);
    let mut types: Vec<gtk4::glib::Type> = (0..store_columns)
        .map(|_| String::static_type())
        .collect();
    if spec.check_boxes {
        types.push(bool::static_type());
    }
    let store = ListStore::new(&types);
    let checkbox_column = store_columns as u32;

    for cells in &spec.rows {
        let iter = store.append();
        for (index, cell) in cells.iter().enumerate().take(store_columns) {
            store.set_value(&iter, index as u32, &cell.to_value());
        }
        if spec.check_boxes {
            store.set_value(&iter, checkbox_column, &false.to_value());
        }
    }

    if spec.skip_columns {
        // Rows only: the existing columns and their toggle column
        // stay as the user left them.
    } else {
    if spec.check_boxes {
        // Walk's CheckBoxes are view state (its example reads the
        // model, but the toggle itself lives in the control). The
        // closure reads the view's *current* model, so it survives
        // row refreshes that swap the store underneath.
        let toggle = CellRendererToggle::new();
        let view_for_toggle = view.clone();
        let _ = toggle.connect_toggled(move |_, path| {
            let Some(model) = view_for_toggle.model() else {
                return;
            };
            let Ok(store) = model.clone().downcast::<ListStore>() else {
                return;
            };
            if let Some(iter) = store.iter(&path) {
                let current: bool = store
                    .get_value(&iter, checkbox_column as i32)
                    .get()
                    .unwrap_or(false);
                store.set_value(&iter, checkbox_column, &(!current).to_value());
            }
        });
        let toggle_column = TreeViewColumn::new();
        toggle_column.pack_start(&toggle, true);
        toggle_column.add_attribute(&toggle, "active", checkbox_column as i32);
        view.append_column(&toggle_column);
            TABLE_COLUMNS.with(|columns| {
                columns
                    .borrow_mut()
                    .entry(id)
                    .or_default()
                    .push(toggle_column);
            });
        }

        let mut built = Vec::new();
        for (index, column) in spec.columns.iter().enumerate() {
            let renderer = CellRendererText::new();
            let widget = TreeViewColumn::new();
            widget.set_title(&column.title);
            widget.set_min_width(column.width96);
            widget.set_resizable(true);
            // walk's ColumnsOrderable maps to the tree view's header
            // reordering.
            widget.set_reorderable(spec.columns_orderable);
            widget.set_alignment(match column.halign {
                HAlign::Near => 0.0,
                HAlign::Center => 0.5,
                HAlign::Far => 1.0,
            });
            widget.pack_start(&renderer, true);
            widget.add_attribute(&renderer, "text", index as i32);
            view.insert_column(&widget, -1);
            built.push(widget);
        }
        TABLE_COLUMNS.with(|columns| {
            columns.borrow_mut().insert(id, built);
        });
    }

    // Replacing the model re-emits the selection signal; content
    // changes are not selection changes.
    SETTING_TABLE.with(|setting| setting.borrow_mut().insert(id));
    view.set_model(Some(&store));
    view.set_headers_clickable(true);
    view.selection().set_mode(if spec.multi_selection {
        gtk4::SelectionMode::Multiple
    } else {
        gtk4::SelectionMode::Browse
    });
    SETTING_TABLE.with(|setting| setting.borrow_mut().remove(&id));
    Ok(())
}

#[allow(deprecated)]
pub(crate) fn table_selected(id: NativeId) -> Vec<usize> {
    let Ok(view_widget) = widget(id) else {
        return Vec::new();
    };
    let Ok(view) = view_widget.downcast::<TreeView>() else {
        return Vec::new();
    };
    let (paths, _model) = view.selection().selected_rows();
    let mut indexes: Vec<usize> = paths
        .iter()
        .filter_map(|path| path.indices().first().copied())
        .map(|index| index as usize)
        .collect();
    indexes.sort_unstable();
    indexes
}

/// Walk's SetSelectedIndexes replaces the selection; the tree's
/// changed signal is swallowed while we do (it would fire per
/// call) and the portable side publishes once after.
#[allow(deprecated)]
pub(crate) fn table_set_selection(id: NativeId, indexes: &[usize]) -> Result<()> {
    let Ok(view_widget) = widget(id) else {
        return Err(Error::Invalid("table view is gone".into()));
    };
    let Ok(view) = view_widget.downcast::<TreeView>() else {
        return Err(Error::Invalid("not a table view".into()));
    };
    SETTING_TABLE.with(|setting| setting.borrow_mut().insert(id));
    let selection = view.selection();
    selection.unselect_all();
    for index in indexes {
        selection.select_path(&gtk4::TreePath::from_indices(&[*index as i32]));
    }
    SETTING_TABLE.with(|setting| setting.borrow_mut().remove(&id));
    if let Some(core) = lookup(id) {
        core.raise_table_selection_changed();
    }
    Ok(())
}

/// The live column state in display order: `(insertion index,
/// width in pixels)` per display position — walk's SaveState input.
#[allow(deprecated)]
pub(crate) fn table_live_state(id: NativeId, count: usize) -> Vec<(usize, i32)> {
    let Ok(view_widget) = widget(id) else {
        return Vec::new();
    };
    let Ok(view) = view_widget.downcast::<TreeView>() else {
        return Vec::new();
    };
    let built = TABLE_COLUMNS.with(|columns| columns.borrow().get(&id).cloned());
    let Some(built) = built else {
        return Vec::new();
    };
    // The view lists its columns in display order; match them back
    // to the built (insertion) ones.
    let display_order = view.columns();
    let mut live = vec![(0usize, 0i32); count];
    for (position, column) in display_order.iter().enumerate().take(count) {
        let Some(insertion) = built.iter().position(|candidate| candidate == column) else {
            continue;
        };
        live[position] = (insertion, column.width());
    }
    live
}

/// Applies a saved display order (insertion index per position).
#[allow(deprecated)]
pub(crate) fn table_apply_order(id: NativeId, order: &[usize]) -> Result<()> {
    let Ok(view_widget) = widget(id) else {
        return Ok(());
    };
    let Ok(view) = view_widget.downcast::<TreeView>() else {
        return Ok(());
    };
    let built = TABLE_COLUMNS.with(|columns| columns.borrow().get(&id).cloned());
    let Some(built) = built else {
        return Ok(());
    };
    // Walk the target positions left to right, moving each saved
    // column behind its predecessor (None = first).
    for (position, insertion) in order.iter().enumerate() {
        let Some(column) = built.get(*insertion).cloned() else {
            continue;
        };
        let before = if position == 0 {
            None
        } else {
            order
                .get(position - 1)
                .and_then(|previous| built.get(*previous).cloned())
        };
        view.move_column_after(&column, before.as_ref());
    }
    Ok(())
}

/// The window's outer frame, live — GTK reports no position (the
/// compositor owns it), so x/y stay `-1` in the saved state.
pub(crate) fn window_frame(id: NativeId) -> Option<crate::geometry::Rectangle> {
    let window = widget(id).ok()?;
    Some(crate::geometry::Rectangle::new(
        -1,
        -1,
        window.width(),
        window.height(),
    ))
}

pub(crate) fn set_window_outer_size(id: NativeId, size: crate::geometry::Size) {
    // Outer and client are the same on GTK (see set_bounds).
    set_size_pixels(id, size);
}

pub(crate) fn set_window_position(_id: NativeId, _point: crate::geometry::Point) {
    // No position to set on wayland; on X11 it would still be a
    // request the compositor may refuse. v1 persists size only.
}

/// The spin button shows the value (walk's setTextFromValue);
/// value-changed is swallowed around a programmatic set — the
/// portable side publishes, exactly once as walk does.
pub(crate) fn number_set_value(id: NativeId, value: f64) -> Result<()> {
    let Ok(widget) = widget(id) else {
        return Err(Error::Invalid("number edit is gone".into()));
    };
    let Ok(spin) = widget.downcast::<gtk4::SpinButton>() else {
        return Err(Error::Invalid("not a number edit".into()));
    };
    SETTING_TEXT.with(|setting| setting.borrow_mut().insert(id));
    spin.set_value(value);
    SETTING_TEXT.with(|setting| setting.borrow_mut().remove(&id));
    Ok(())
}

pub(crate) fn number_set_range(id: NativeId, min: f64, max: f64) -> Result<()> {
    let Ok(widget) = widget(id) else {
        return Ok(());
    };
    let Ok(spin) = widget.downcast::<gtk4::SpinButton>() else {
        return Ok(());
    };
    // Setting the range can clamp the value; the portable side
    // republishes that itself.
    SETTING_TEXT.with(|setting| setting.borrow_mut().insert(id));
    spin.set_range(min, max);
    SETTING_TEXT.with(|setting| setting.borrow_mut().remove(&id));
    Ok(())
}

pub(crate) fn number_set_increment(id: NativeId, increment: f64) -> Result<()> {
    let Ok(widget) = widget(id) else {
        return Ok(());
    };
    let Ok(spin) = widget.downcast::<gtk4::SpinButton>() else {
        return Ok(());
    };
    spin.adjustment().set_step_increment(increment);
    Ok(())
}

// ---- DateEdit/TimeEdit: walk's DateEdit, GTK flavor ----

/// The date edit's parts (the native root is a box holding the
/// entry and the calendar button).
struct DateEditParts {
    entry: gtk4::Entry,
    calendar: gtk4::Calendar,
}

/// The time edit's spin buttons.
struct TimeEditParts {
    hour: gtk4::SpinButton,
    minute: gtk4::SpinButton,
    second: gtk4::SpinButton,
    second_colon: gtk4::Label,
}

thread_local! {
    static DATE_EDITS: RefCell<HashMap<NativeId, DateEditParts>> =
        RefCell::new(HashMap::new());
    static TIME_EDITS: RefCell<HashMap<NativeId, TimeEditParts>> =
        RefCell::new(HashMap::new());
}

/// Raises a `SETTING_*` flag for one widget for the duration of
/// a programmatic set (the SETTING_TEXT pattern, RAII so a panic
/// cannot leave it set).
struct SetFlag(NativeId);

impl SetFlag {
    fn new(id: NativeId) -> Self {
        let _ = SETTING_DATE_TIME.try_with(|setting| {
            setting.borrow_mut().insert(id);
        });
        Self(id)
    }
}

impl Drop for SetFlag {
    fn drop(&mut self) {
        let _ = SETTING_DATE_TIME.try_with(|setting| {
            setting.borrow_mut().remove(&self.0);
        });
    }
}

/// The display format of the date entry: ISO, unambiguous on a
/// toolkit with no locale date format API (walk's Win32 control
/// shows the locale short date).
fn parse_date(text: &str) -> Option<jiff::civil::Date> {
    let mut parts = text.split('-');
    let year: i16 = parts.next()?.trim().parse().ok()?;
    let month: i8 = parts.next()?.trim().parse().ok()?;
    let day: i8 = parts.next()?.trim().parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    jiff::civil::Date::new(year, month, day).ok()
}

fn local_today() -> jiff::civil::Date {
    jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .date()
}

fn glib_date(date: jiff::civil::Date) -> Option<glib::DateTime> {
    glib::DateTime::new(
        &glib::TimeZone::local(),
        i32::from(date.year()),
        i32::from(date.month()),
        i32::from(date.day()),
        0,
        0,
        0.0,
    )
    .ok()
}

fn calendar_date(calendar: &gtk4::Calendar) -> Option<jiff::civil::Date> {
    // The probe: selecting 2024-06-15 reads back month=5 —
    // GtkCalendar's month is 0-based, its day 1-based.
    jiff::civil::Date::new(
        calendar.year() as i16,
        calendar.month() as i8 + 1,
        calendar.day() as i8,
    )
    .ok()
}

/// The entry half's commit: parse and commit, or restore the
/// displayed value on invalid input.
fn date_entry_commit(id: NativeId, entry: &gtk4::Entry) {
    match parse_date(&entry.text()) {
        Some(date) => {
            if let Some(core) = lookup(id) {
                crate::widgets::DateEdit(core).commit(Some(date));
            }
        }
        None => {
            let current = lookup(id)
                .map(crate::widgets::DateEdit)
                .and_then(|edit| edit.date());
            entry.set_text(&current.map(|date| date.to_string()).unwrap_or_default());
        }
    }
}

/// The spinners' shared commit path.
fn time_commit(id: NativeId) {
    if SETTING_DATE_TIME
        .try_with(|setting| setting.borrow().contains(&id))
        .unwrap_or(false)
    {
        return;
    }
    let time = TIME_EDITS.with(|parts| {
        let parts = parts.borrow();
        let parts = parts.get(&id)?;
        jiff::civil::Time::new(
            parts.hour.value() as i8,
            parts.minute.value() as i8,
            parts.second.value() as i8,
            0,
        )
        .ok()
    });
    let Some(time) = time else {
        return;
    };
    if let Some(core) = lookup(id) {
        crate::widgets::TimeEdit(core).commit(time);
    }
}

/// The entry's current date: `None` while it is empty (the none
/// option) or holding a parse failure the commit path is about
/// to restore.
pub(crate) fn date_edit_date(id: NativeId) -> Result<Option<jiff::civil::Date>> {
    let text = DATE_EDITS
        .with(|parts| {
            parts
                .borrow()
                .get(&id)
                .map(|parts| parts.entry.text().to_string())
        })
        .ok_or_else(|| Error::Invalid("not a date edit".into()))?;
    if text.trim().is_empty() {
        return Ok(None);
    }
    parse_date(&text)
        .map(Some)
        .ok_or_else(|| Error::Invalid(format!("unparsable date: {text}")))
}

pub(crate) fn date_edit_set_date(id: NativeId, date: jiff::civil::Date) -> Result<()> {
    // Validate the key before raising the flag, so no `?` can
    // leave it set.
    DATE_EDITS.with(|parts| {
        if parts.borrow().get(&id).is_none() {
            return Err(Error::Invalid("not a date edit".into()));
        }
        Ok(())
    })?;
    let _guard = SetFlag::new(id);
    DATE_EDITS.with(|parts| {
        let parts = parts.borrow();
        let parts = parts.get(&id).expect("checked above");
        parts.entry.set_text(&date.to_string());
        if let Some(date) = glib_date(date) {
            parts.calendar.select_day(&date);
        }
        Ok(())
    })
}

pub(crate) fn date_edit_clear(id: NativeId) -> Result<()> {
    DATE_EDITS.with(|parts| {
        let parts = parts.borrow();
        let parts = parts
            .get(&id)
            .ok_or_else(|| Error::Invalid("not a date edit".into()))?;
        parts.entry.set_text("");
        Ok(())
    })
}

/// GTK's `GtkCalendar` has no range: the portable half enforces
/// the range on every set and clamps user picks, so there is
/// nothing to configure natively (walk's Win32 control bounds
/// its dropdown visually).
pub(crate) fn date_edit_set_range(
    _id: NativeId,
    _min: Option<jiff::civil::Date>,
    _max: Option<jiff::civil::Date>,
) -> Result<()> {
    Ok(())
}

// Only the Windows (DTN dispatch) and macOS (picker action)
// backends read the value back natively: GTK commits straight
// from its signals.
#[allow(dead_code)]
pub(crate) fn time_edit_time(id: NativeId) -> Result<jiff::civil::Time> {
    TIME_EDITS
        .with(|parts| {
            let parts = parts.borrow();
            let parts = parts.get(&id).ok_or_else(|| {
                Error::Invalid("not a time edit".into())
            })?;
            jiff::civil::Time::new(
                parts.hour.value() as i8,
                parts.minute.value() as i8,
                parts.second.value() as i8,
                0,
            )
            .map_err(|e| Error::Platform(format!("spinners: {e}")))
        })
}

pub(crate) fn time_edit_set_time(id: NativeId, time: jiff::civil::Time) -> Result<()> {
    TIME_EDITS.with(|parts| {
        if parts.borrow().get(&id).is_none() {
            return Err(Error::Invalid("not a time edit".into()));
        }
        Ok(())
    })?;
    // The value-changed signals fire per field; the flag makes
    // time_commit ignore them — the portable side publishes
    // once (SETTING_TEXT pattern).
    let _guard = SetFlag::new(id);
    TIME_EDITS.with(|parts| {
        let parts = parts.borrow();
        let parts = parts.get(&id).expect("checked above");
        parts.hour.set_value(f64::from(time.hour()));
        parts.minute.set_value(f64::from(time.minute()));
        parts.second.set_value(f64::from(time.second()));
        Ok(())
    })
}

pub(crate) fn time_edit_set_show_seconds(id: NativeId, show: bool) -> Result<()> {
    TIME_EDITS.with(|parts| {
        let parts = parts.borrow();
        let parts = parts
            .get(&id)
            .ok_or_else(|| Error::Invalid("not a time edit".into()))?;
        parts.second.set_visible(show);
        parts.second_colon.set_visible(show);
        Ok(())
    })
}

/// GTK4 has no API for setting a window icon from pixels — the
/// desktop derives the window/launcher icon from the startup
/// application ID instead (walk's GTK story has no equivalent of
/// `SetIcon` either). No-op by design.
pub(crate) fn window_set_icon(_window: NativeId, _pixels: &image::RgbaImage) {}

/// Adds a page to a tab widget (walk's TabPage registration):
/// GTK's notebook takes the widget itself plus the title.
pub(crate) fn tabwidget_add(tab: NativeId, page: NativeId, title: &str) -> Result<()> {
    let Ok(notebook) = widget(tab).and_then(|widget| {
        widget
            .downcast::<gtk4::Notebook>()
            .map_err(|_| Error::Invalid("not a tab widget".into()))
    }) else {
        return Err(Error::Invalid("tab widget without a notebook".into()));
    };
    let Ok(page) = widget(page).and_then(|widget| {
        widget
            .downcast::<gtk4::Widget>()
            .map_err(|_| Error::Invalid("page widget gone".into()))
    }) else {
        return Err(Error::Invalid("page widget is gone".into()));
    };
    notebook.append_page(&page, Some(&gtk4::Label::new(Some(title))));
    // gh-1: the form's first layout pass runs before the notebook
    // has allocated the page (its client size is still zero, so
    // the page's children would be laid out at 0x0 and never
    // again — the window size does not change to retrigger the
    // layout tick; `map` fires even earlier than the allocation).
    // The page's allocated width becoming non-zero means the
    // notebook has placed it: re-run the form's layout then.
    // Windows needs no such hook: TCM_ADJUSTRECT runs
    // synchronously inside the pass itself.
    let root = form_root(tab);
    let page_for_map = page.clone();
    let _ = page.connect_map(move |_| {
        let root = root;
        let page = page_for_map.clone();
        let mut attempts = 0;
        // `map` fires before the allocation lands, so poll the
        // page's allocated size on the main loop and re-run the
        // form's layout once it is real (a tick callback would
        // be the natural choice, but the frame clock does not
        // run it in headless test environments; the main-loop
        // timeout always does). Bounded: after ~1s of a page
        // that never allocates, give up — switching tabs
        // requests a layout anyway.
        glib::timeout_add_local(Duration::from_millis(16), move || {
            attempts += 1;
            let width = page.width();
            if width > 0 {
                schedule_layout(root);
                glib::ControlFlow::Break
            } else if attempts >= 60 {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    });
    Ok(())
}

/// The native half of a page switch: select the tab (GTK owns the
/// page visibility; the switch-page signal is suppressed while a
/// programmatic select runs — the portable side applies the state
/// itself, as walk does after `TCM_SETCURSEL`).
pub(crate) fn tabwidget_select(tab: NativeId, index: usize, _pages: &[NativeId]) -> Result<()> {
    let Ok(notebook) = widget(tab).and_then(|widget| {
        widget
            .downcast::<gtk4::Notebook>()
            .map_err(|_| Error::Invalid("not a tab widget".into()))
    }) else {
        return Err(Error::Invalid("tab widget without a notebook".into()));
    };
    SETTING_TAB.with(|setting| setting.borrow_mut().insert(tab));
    notebook.set_current_page(Some(index as u32));
    SETTING_TAB.with(|setting| setting.borrow_mut().remove(&tab));
    Ok(())
}

/// Win32 pages are plain siblings that need ShowWindow; the
/// notebook selects and shows its current page itself.
pub(crate) fn tabwidget_show_pages(_pages: &[NativeId], _current: usize) {}

/// Rebuilds a toolbar's buttons from menu nodes: a row of buttons
/// bound to the shared actions (clicks go through
/// `action_triggered`, the menu's path) with separators between
/// them — walk's toolbar items are menu items too.
pub(crate) fn toolbar_set_items(id: NativeId, items: &[crate::menu::MenuNode]) -> Result<()> {
    use crate::menu::MenuNode;
    let Ok(bar) = widget(id).and_then(|widget| {
        widget
            .downcast::<gtk4::Box>()
            .map_err(|_| Error::Invalid("not a tool bar".into()))
    }) else {
        return Err(Error::Invalid("tool bar widget is gone".into()));
    };
    while let Some(child) = bar.first_child() {
        bar.remove(&child);
    }
    for item in items {
        match item {
            MenuNode::Item {
                id: action_id,
                text,
                enabled,
                ..
            } => {
                let button = gtk4::Button::with_label(&crate::sys::mnemonic_for_gtk(text));
                button.set_sensitive(*enabled);
                let action_id = *action_id;
                button.connect_clicked(move |_| {
                    let _ = crate::menu::action_triggered(action_id);
                });
                bar.append(&button);
            }
            MenuNode::Separator => {
                bar.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
            }
            // Submenus are a menu concept; the toolbar skips them
            // in v1 (walk shows a dropdown button).
            MenuNode::Submenu { .. } => {}
        }
    }
    Ok(())
}

/// The parts of a status bar: GTK has no native equivalent, so
/// the box gets one label per item (alignment, tooltip, click
/// gesture) with separators between them — walk's parts drawn by
/// msctls_statusbar32.
pub(crate) fn statusbar_set_items(
    id: NativeId,
    items: &[crate::sys::StatusItemSpec],
) -> Result<()> {
    let Ok(widget) = widget(id) else {
        return Err(Error::Platform("statusbar widget is gone".into()));
    };
    let Ok(bar) = widget.downcast::<gtk4::Box>() else {
        return Err(Error::Platform("not a status bar".into()));
    };
    while let Some(child) = bar.first_child() {
        bar.remove(&child);
    }
    let single = items.len() == 1;
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            bar.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
        }
        let label = gtk4::Label::new(Some(&item.text));
        label.set_xalign(match item.halign {
            crate::geometry::HAlign::Near => 0.0,
            crate::geometry::HAlign::Center => 0.5,
            crate::geometry::HAlign::Far => 1.0,
        });
        if single {
            // One part stretches over the whole bar, as walk's -1
            // part does on Windows.
            label.set_hexpand(true);
        } else {
            label.set_width_request(item.width96);
        }
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        label.set_margin_top(3);
        label.set_margin_bottom(3);
        label.set_margin_start(6);
        label.set_margin_end(6);
        if !item.tool_tip.is_empty() {
            label.set_tooltip_text(Some(&item.tool_tip));
        }
        // walk delivers clicks through NM_CLICK with the part
        // index; here each label carries its own gesture.
        let gesture = gtk4::GestureClick::new();
        gesture.connect_pressed(move |_, _, _, _| {
            if let Some(core) = lookup(id)
                && let Some(item) = core.status_items.borrow().get(index)
            {
                item.clicked.publish();
            }
        });
        label.add_controller(gesture);
        bar.append(&label);
    }
    Ok(())
}

pub(crate) fn set_menu(id: NativeId, nodes: &[MenuNode]) -> Result<()> {
    let window = widget(id)
        .and_then(|widget| {
            widget
                .downcast::<gtk4::Window>()
                .map_err(|_| Error::Invalid("set_menu on a non-window".into()))
        })?;

    // The content is the fixed container: either the window's
    // direct child (first build) or the last child of our box
    // (a rebuild).
    let content = match window.child() {
        Some(child) if child.is::<gtk4::Box>() => MENU_BOXES
            .with(|boxes| boxes.borrow().get(&id).cloned())
            .and_then(|root| root.last_child())
            .or_else(|| child.last_child()),
        Some(child) => Some(child),
        None => None,
    }
    .ok_or_else(|| Error::Invalid("set_menu before the window has content".into()))?;

    // Take the content out of its current parent (the previous
    // box, or the window itself on the first build) before
    // re-appending: GTK refuses to append a widget that already
    // has a parent — and on a rebuild the old box would otherwise
    // keep it, corrupting every later rebuild.
    if content.parent().is_some() {
        content.unparent();
    }

    let group = gio::SimpleActionGroup::new();
    let menubar = build_menubar(nodes, &group);
    window.insert_action_group("m", Some(&group));
    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    root.append(&menubar);
    root.append(&content);
    window.set_child(Some(&root));
    MENU_BOXES.with(|boxes| boxes.borrow_mut().insert(id, root));
    Ok(())
}

/// GTK4 has no classic menu bar: each top-level menu becomes a
/// `MenuButton` over a `PopoverMenu`, all sharing one action group
/// registered on the window.
fn build_menubar(nodes: &[MenuNode], group: &gio::SimpleActionGroup) -> gtk4::Box {
    let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    for node in nodes {
        if let MenuNode::Submenu { title, children } = node {
            let model = build_menu_model(children, group);
            let button = gtk4::MenuButton::new();
            button.set_label(&mnemonic_for_gtk(title));
            button.set_use_underline(title.contains('&'));
            let popover = gtk4::PopoverMenu::from_model(Some(&model));
            button.set_popover(Some(&popover));
            bar.append(&button);
        }
    }
    bar
}

/// Builds the `gio::Menu` model: one action per item, registered
/// under the window's `m` action group, with separators as
/// section breaks (GMenu's separator mechanism) and hidden items
/// simply left out — the rebuild brings them back.
fn build_menu_model(nodes: &[MenuNode], group: &gio::SimpleActionGroup) -> gio::Menu {
    use gtk4::glib::variant::ToVariant;

    let menu = gio::Menu::new();
    let section = gio::Menu::new();
    let mut count = 0;
    let flush = |menu: &gio::Menu, section: &gio::Menu, count: &mut i32| {
        if *count > 0 {
            menu.append_section(None, section);
            *count = 0;
        }
    };

    for node in nodes {
        match node {
            MenuNode::Item {
                id,
                text,
                enabled,
                checked,
                checkable,
                visible,
            } => {
                if !visible {
                    continue;
                }
                let id = *id;
                let action_name = format!("a{id}");
                let action = if *checkable {
                    gio::SimpleAction::new_stateful(
                        &action_name,
                        None,
                        &checked.to_variant(),
                    )
                } else {
                    gio::SimpleAction::new(&action_name, None)
                };
                action.set_enabled(*enabled);
                action.connect_activate(move |_, _| {
                    crate::menu::action_triggered(id);
                });
                group.add_action(&action);
                section.append(
                    Some(&mnemonic_for_gtk(text)),
                    Some(&format!("m.{action_name}")),
                );
                count += 1;
            }
            MenuNode::Submenu { title, children } => {
                let submenu = build_menu_model(children, group);
                section.append_submenu(Some(&mnemonic_for_gtk(title)), &submenu);
                count += 1;
            }
            MenuNode::Separator => {
                flush(&menu, &section, &mut count);
            }
        }
    }
    flush(&menu, &section, &mut count);
    menu
}

/// Walk's `MsgBox` on GTK: `GtkAlertDialog` (GTK 4.10 replaced
/// MessageDialog with it; it takes no custom title — a platform
/// convention — so `title` is accepted for API parity and ignored
/// here). The dialog answers through `choose` while the main
/// context spins.
pub(crate) fn msg_box(
    owner: Option<NativeId>,
    title: &str,
    message: &str,
    style: u32,
) -> Result<i32> {
    let _ = title;
    let alert = gtk4::AlertDialog::builder()
        .message(message)
        .modal(true)
        .build();
    // The owner is the transient parent (walk's hwndOwner): the
    // alert stacks over it and is modal to it.
    let owner_window = match owner {
        Some(id) => Some(
            widget(id)?
                .downcast::<gtk4::Window>()
                .map_err(|_| Error::Invalid("msg_box owner is not a window".into()))?,
        ),
        None => None,
    };

    // Labels and the ids they answer with, per button set. GTK
    // localizes nothing of our literal labels — a gap walk does
    // not have with its MB_* styles.
    let (labels, ids): (&[&str], &[i32]) = match style & 0xf {
        0x1 => (&["OK", "Cancel"], &[crate::dialog::IDOK, crate::dialog::IDCANCEL]),
        0x3 => (
            &["Yes", "No", "Cancel"],
            &[crate::dialog::IDYES, crate::dialog::IDNO, crate::dialog::IDCANCEL],
        ),
        0x4 => (&["Yes", "No"], &[crate::dialog::IDYES, crate::dialog::IDNO]),
        0x5 => (
            &["Retry", "Cancel"],
            &[crate::dialog::IDRETRY, crate::dialog::IDCANCEL],
        ),
        0x6 => (
            &["Cancel", "Try Again", "Continue"],
            &[
                crate::dialog::IDCANCEL,
                crate::dialog::IDTRY,
                crate::dialog::IDCONTINUE,
            ],
        ),
        _ => (&["OK"], &[crate::dialog::IDOK]),
    };
    alert.set_buttons(labels);

    let response = Rc::new(Cell::new(None));
    alert.choose(
        owner_window.as_ref(),
        None::<&gio::Cancellable>,
        {
            let response = response.clone();
            move |answer| {
                response.set(Some(answer.unwrap_or(crate::dialog::IDCANCEL)));
            }
        },
    );
    let context = glib::MainContext::default();
    while response.get().is_none() {
        context.iteration(true);
    }

    // `choose` answers with the chosen button's index (dismiss
    // maps to the fallback id).
    let index = response.get().unwrap_or(crate::dialog::IDCANCEL);
    Ok(ids
        .get(usize::try_from(index).unwrap_or(usize::MAX))
        .copied()
        .unwrap_or(crate::dialog::IDCANCEL))
}

/// The pending answer of a spinning dialog: the chosen paths, or
/// the error (including dismissal).
type DialogAnswer = std::result::Result<Vec<std::path::PathBuf>, glib::Error>;

/// Walk's `FileDialog.show` on GTK: `GtkFileDialog` (4.10),
/// answered through its callback while the main context spins.
/// The filter index has no GTK counterpart and round-trips
/// unchanged.
pub(crate) fn task_dialog_available() -> bool {
    false
}

pub(crate) fn task_dialog(
    _owner: Option<NativeId>,
    _dialog: &crate::taskdialog::TaskDialog,
) -> Result<crate::taskdialog::TaskDialogResult> {
    Err(Error::Unsupported("TaskDialog"))
}

pub(crate) fn register_hotkey(
    _window: NativeId,
    _id: u32,
    _modifiers: u8,
    _key: u16,
    _repeat: bool,
) -> Result<()> {
    // walk's GlobalHotkey is behind a windows build tag; a
    // global grab needs compositor-specific code X11 and
    // Wayland do not share.
    Err(Error::Unsupported("GlobalHotkey"))
}

pub(crate) fn unregister_hotkey(_window: NativeId, _id: u32) {}

pub(crate) fn set_owner(id: NativeId, owner: Option<NativeId>) -> Result<()> {
    // walk's FormBase::SetOwner: the owner link is GTK's
    // transient parent — what keeps the owned window above its
    // owner and lets it center in it.
    let window = widget(id)?
        .downcast::<gtk4::Window>()
        .map_err(|_| Error::Platform(format!("widget {id} is not a window")))?;
    let owner_window = match owner {
        Some(owner) => Some(
            widget(owner)?
                .downcast::<gtk4::Window>()
                .map_err(|_| Error::Platform(format!("widget {owner} is not a window")))?,
        ),
        None => None,
    };
    window.set_transient_for(owner_window.as_ref());
    Ok(())
}

pub(crate) fn shell_open(_owner: Option<NativeId>, target: &std::ffi::OsStr) -> Result<()> {
    // A target that already carries a scheme (https:, file:) is
    // a URI; anything else is a path for the default handler.
    let lossy = target.to_string_lossy();
    let uri = if lossy.contains("://") {
        lossy.into_owned()
    } else {
        gio::File::for_path(target).uri().to_string()
    };
    gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>)
        .map_err(|e| Error::Platform(format!("open {uri:?}: {e}")))
}

pub(crate) fn move_to_recycle_bin(
    _owner: Option<NativeId>,
    paths: &[std::path::PathBuf],
) -> Result<()> {
    for path in paths {
        gio::File::for_path(path)
            .trash(None::<&gio::Cancellable>)
            .map_err(|e| Error::Platform(format!("trash {path:?}: {e}")))?;
    }
    Ok(())
}

pub(crate) fn show_file_dialog(
    owner: Option<NativeId>,
    kind: FileDialogKind,
    spec: &FileDialogSpec<'_>,
) -> Result<(Vec<std::path::PathBuf>, i32)> {
    let dialog = gtk4::FileDialog::new();
    // walk passes the owner Form as the dialog's transient
    // parent; the `_in` methods supply it.
    let owner_window = owner
        .and_then(|id| widget(id).ok())
        .and_then(|window| window.downcast::<gtk4::Window>().ok());
    if !spec.title.is_empty() {
        dialog.set_title(spec.title);
    }
    if let Some(name) = spec.file_path.to_str().filter(|name| !name.is_empty()) {
        dialog.set_initial_name(Some(name));
    }
    if !spec.initial_dir_path.as_os_str().is_empty() {
        let dir = gio::File::for_path(spec.initial_dir_path);
        dialog.set_initial_folder(Some(&dir));
    }
    if !spec.filter.is_empty() {
        // walk's "label|pattern|label|pattern" pairs.
        let store = gio::ListStore::new::<gtk4::FileFilter>();
        let parts: Vec<&str> = spec.filter.split('|').collect();
        for pair in parts.chunks(2) {
            let filter = gtk4::FileFilter::new();
            filter.set_name(Some(pair[0]));
            if let Some(pattern) = pair.get(1) {
                filter.add_pattern(pattern);
            }
            store.append(&filter);
        }
        dialog.set_filters(Some(&store));
    }

    let slot: Rc<RefCell<Option<DialogAnswer>>> = Rc::new(RefCell::new(None));
    let done = slot.clone();
    // walk's DefaultExtension (gh-8): copied into the save arm
    // (the closure is 'static) — the extension without its
    // leading dot, and whether the filter spec contains a
    // catch-all pattern, where appending would be wrong.
    let default_extension = spec.default_extension.trim_start_matches('.').to_owned();
    let has_catch_all = spec
        .filter
        .split('|')
        .skip(1)
        .step_by(2)
        .any(|pattern| pattern == "*.*" || pattern == "*");
    match kind {
        FileDialogKind::Open => dialog.open(
            owner_window.as_ref(),
            None::<&gio::Cancellable>,
            move |answer| {
                *done.borrow_mut() =
                    Some(answer.map(|file| file_paths(vec![file])));
            },
        ),
        FileDialogKind::OpenMultiple => dialog.open_multiple(
            owner_window.as_ref(),
            None::<&gio::Cancellable>,
            move |answer| *done.borrow_mut() = Some(answer.map(|model| model_files(&model))),
        ),
        FileDialogKind::Save => dialog.save(
            owner_window.as_ref(),
            None::<&gio::Cancellable>,
            move |answer| {
                let paths = answer.map(|file| file_paths(vec![file])).map(|mut paths| {
                    if !default_extension.is_empty()
                        && !has_catch_all
                        && let Some(first) = paths.first_mut()
                        // The name carries no dot at all — the
                        // same condition Win32's lpstrDefExt
                        // uses (a dotfile counts as dotted).
                        && first
                            .file_name()
                            .is_some_and(|name| !name.to_string_lossy().contains('.'))
                    {
                        let mut name = first.clone().into_os_string();
                        name.push(".");
                        name.push(&default_extension);
                        *first = name.into();
                    }
                    paths
                });
                *done.borrow_mut() = Some(paths);
            },
        ),
        FileDialogKind::BrowseFolder => dialog.select_folder(
            owner_window.as_ref(),
            None::<&gio::Cancellable>,
            move |answer| {
                *done.borrow_mut() =
                    Some(answer.map(|file| file_paths(vec![file])));
            },
        ),
    }

    let context = glib::MainContext::default();
    while slot.borrow().is_none() {
        context.iteration(true);
    }
    let answer = slot.borrow_mut().take().expect("dialog answered");
    match answer {
        Ok(paths) => Ok((paths, spec.filter_index)),
        Err(err) if err.matches(gtk4::DialogError::Dismissed) => {
            Ok((Vec::new(), spec.filter_index))
        }
        Err(err) => Err(Error::Platform(format!("file dialog: {err}"))),
    }
}

fn file_paths(files: Vec<gio::File>) -> Vec<std::path::PathBuf> {
    files.iter().filter_map(|file| file.path()).collect()
}

/// The chosen files of a multiple selection: a `ListModel` of
/// `gio::File`s.
fn model_files(model: &gio::ListModel) -> Vec<std::path::PathBuf> {
    (0..model.n_items())
        .filter_map(|index| model.item(index))
        .filter_map(|object| object.downcast::<gio::File>().ok())
        .filter_map(|file| file.path())
        .collect()
}

/// walk's `Accessibility.SetName` on GTK: the accessible name
/// property (GTK derives names from labels by default; this
/// overrides them explicitly).
pub(crate) fn set_accessible_name(id: NativeId, name: &str) -> Result<()> {
    let widget = widget(id)?;
    widget.update_property(&[gtk4::accessible::Property::Label(name)]);
    Ok(())
}

/// walk's `Accessibility.SetRole` on GTK: the roles that map to
/// a `GtkAccessibleRole`; others keep the widget's native role
/// (GTK derives it from the widget class anyway).
pub(crate) fn set_accessible_role(id: NativeId, role: AccRole) -> Result<()> {
    let widget = widget(id)?;
    if let Some(role) = gtk_role(role) {
        widget.set_accessible_role(role);
    }
    Ok(())
}

fn gtk_role(role: AccRole) -> Option<gtk4::AccessibleRole> {
    use gtk4::AccessibleRole;
    Some(match role {
        AccRole::PUSHBUTTON => AccessibleRole::Button,
        AccRole::CHECKBUTTON => AccessibleRole::Checkbox,
        AccRole::RADIOBUTTON => AccessibleRole::Radio,
        AccRole::STATICTEXT => AccessibleRole::Label,
        AccRole::PROGRESSBAR => AccessibleRole::ProgressBar,
        AccRole::SLIDER => AccessibleRole::Slider,
        AccRole::GROUPING => AccessibleRole::Group,
        AccRole::WINDOW => AccessibleRole::Window,
        AccRole::DIALOG => AccessibleRole::Dialog,
        AccRole::MENUBAR => AccessibleRole::MenuBar,
        AccRole::MENUITEM => AccessibleRole::MenuItem,
        // TEXT is deliberately absent: GtkEntry's native role is
        // already right, and GTK4's role enum has no line-edit
        // variant to map to.
        _ => return None,
    })
}

/// walk's `Accessibility.SetState` on GTK: no push needed —
/// GTK's native widgets report their states (checked, readonly,
/// disabled, ...) themselves; Dynamic-Annotation-style state
/// overrides are a Windows concept.
pub(crate) fn set_accessible_state(_id: NativeId, _state: AccState) -> Result<()> {
    Ok(())
}

/// The list box of an id (its scrolled window is the layout
/// child; the list lives inside it).
fn list_of(id: NativeId) -> Option<gtk4::ListBox> {
    LIST_BOXES.with(|lists| lists.borrow().get(&id).cloned())
}

/// walk's ListBox model operations on GTK: rows hold the strings;
/// rebuilding resets the selection, with the native signal
/// swallowed (the portable side publishes instead).
pub(crate) fn list_set_items(id: NativeId, items: &[String]) {
    let Some(list) = list_of(id) else {
        return;
    };
    SETTING_SELECTION.with(|setting| setting.borrow_mut().insert(id));
    while let Some(row) = list.first_child() {
        list.remove(&row);
    }
    for text in items {
        let row = gtk4::ListBoxRow::new();
        row.set_child(Some(&gtk4::Label::new(Some(text))));
        list.append(&row);
    }
    SETTING_SELECTION.with(|setting| setting.borrow_mut().remove(&id));
}

pub(crate) fn list_items(id: NativeId) -> Vec<String> {
    let Some(list) = list_of(id) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let mut child = list.first_child();
    while let Some(widget) = child {
        // `downcast` consumes the handle, so read the sibling
        // first.
        let next = widget.next_sibling();
        if let Ok(row) = widget.downcast::<gtk4::ListBoxRow>()
            && let Some(row_child) = row.child()
            && let Ok(label) = row_child.downcast::<gtk4::Label>()
        {
            items.push(label.text().to_string());
        }
        child = next;
    }
    items
}

pub(crate) fn list_current_index(id: NativeId) -> i32 {
    list_of(id)
        .and_then(|list| list.selected_row())
        .map(|row| row.index())
        .unwrap_or(-1)
}

pub(crate) fn list_set_current_index(id: NativeId, index: i32) {
    let Some(list) = list_of(id) else {
        return;
    };
    // The native selection signal is swallowed; the portable side
    // publishes the change itself (walk's LB_SETCURSEL behaves the
    // same way).
    SETTING_SELECTION.with(|setting| setting.borrow_mut().insert(id));
    let row = if index < 0 {
        None
    } else {
        list.row_at_index(index)
    };
    list.select_row(row.as_ref());
    SETTING_SELECTION.with(|setting| setting.borrow_mut().remove(&id));
}

/// The combo's items and selection — GTK's `DropDown` (4.10's
/// replacement for the deprecated `ComboBoxText`).
fn combo_of(id: NativeId) -> Option<gtk4::DropDown> {
    widget(id).ok()?.downcast::<gtk4::DropDown>().ok()
}

pub(crate) fn combo_set_items(id: NativeId, items: &[String]) {
    let Some(combo) = combo_of(id) else {
        return;
    };
    // The rebuild may move `selected`; swallow the notify — the
    // portable side publishes the cleared selection itself.
    SETTING_SELECTION.with(|setting| setting.borrow_mut().insert(id));
    let strings: Vec<&str> = items.iter().map(String::as_str).collect();
    combo.set_model(Some(&gtk4::StringList::new(&strings)));
    // Walk's rebuild clears the selection (CB_RESETCONTENT does
    // on Windows). `set_selected(INVALID)` does it on older
    // GTK, but is a no-op with autoselect on newer versions —
    // either way the portable side records the clear.
    combo.set_selected(u32::MAX);
    SETTING_SELECTION.with(|setting| setting.borrow_mut().remove(&id));
    COMBO_CLEARED.with(|cleared| cleared.borrow_mut().insert(id));
}

pub(crate) fn combo_items(id: NativeId) -> Vec<String> {
    (0..combo_item_count(id))
        .map(|index| combo_item_text(id, index))
        .collect()
}

pub(crate) fn combo_item_count(id: NativeId) -> usize {
    combo_of(id)
        .and_then(|combo| combo.model())
        .map(|model| model.n_items() as usize)
        .unwrap_or(0)
}

pub(crate) fn combo_item_text(id: NativeId, index: usize) -> String {
    combo_of(id)
        .and_then(|combo| combo.model())
        .and_then(|model| model.item(index as u32))
        .and_then(|object| object.downcast::<gtk4::StringObject>().ok())
        .map(|item| item.string().to_string())
        .unwrap_or_default()
}

pub(crate) fn combo_current_index(id: NativeId) -> i32 {
    if COMBO_CLEARED.with(|cleared| cleared.borrow().contains(&id)) {
        return -1;
    }
    // `GTK_INVALID_LIST_POSITION` is u32::MAX, which as i32 is
    // -1 — walk's "nothing selected".
    combo_of(id)
        .map(|combo| combo.selected() as i32)
        .unwrap_or(-1)
}

pub(crate) fn combo_set_current_index(id: NativeId, index: i32) {
    let Some(combo) = combo_of(id) else {
        return;
    };
    // The notify is swallowed; the portable side publishes
    // (walk's CB_SETCURSEL behaves the same way).
    SETTING_SELECTION.with(|setting| setting.borrow_mut().insert(id));
    combo.set_selected(if index < 0 { u32::MAX } else { index as u32 });
    SETTING_SELECTION.with(|setting| setting.borrow_mut().remove(&id));
    COMBO_CLEARED.with(|cleared| {
        let mut cleared = cleared.borrow_mut();
        if index < 0 {
            cleared.insert(id);
        } else {
            cleared.remove(&id);
        }
    });
}

pub(crate) fn radio_group(id: NativeId, previous: Option<NativeId>) {
    // GTK radio groups are native: link this button to the previous
    // one; an unlinked button starts its own group.
    if let Some(previous_id) = previous
        && let Ok(this) = widget(id).and_then(|widget| {
            widget
                .downcast::<gtk4::CheckButton>()
                .map_err(|_| Error::Invalid("not a check button".into()))
        })
        && let Ok(previous) = widget(previous_id).and_then(|widget| {
            widget
                .downcast::<gtk4::CheckButton>()
                .map_err(|_| Error::Invalid("not a check button".into()))
        })
    {
        this.set_group(Some(&previous));
    }
}

pub(crate) fn set_tab_stop(_id: NativeId, _enabled: bool) {
    // A GTK radio group already behaves as one focus stop with
    // arrow-key navigation inside it; there is no per-button tab
    // stop to manage (walk's updateTabStops is Win32 style
    // bookkeeping).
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

/// Walk's indeterminate mode: a main-loop timer pulses the bar
/// while the flag is set. Each tick looks the widget up by id,
/// so a destroyed bar ends its own timer instead of being kept
/// alive by it.
pub(crate) fn set_indeterminate(id: NativeId, indeterminate: bool) -> Result<()> {
    if kind_of(id) != Some(Kind::ProgressBar) {
        return Err(Error::Unsupported(
            "set_indeterminate on a non-progressbar",
        ));
    }
    if indeterminate {
        let already = PULSE_TIMERS.with(|timers| timers.borrow().contains_key(&id));
        if already {
            return Ok(());
        }
        let source = glib::timeout_add_local(Duration::from_millis(100), move || {
            if let Ok(widget) = widget(id)
                && let Ok(bar) = widget.downcast::<gtk4::ProgressBar>()
            {
                bar.pulse();
                glib::ControlFlow::Continue
            } else {
                PULSE_TIMERS.with(|timers| timers.borrow_mut().remove(&id));
                glib::ControlFlow::Break
            }
        });
        PULSE_TIMERS.with(|timers| timers.borrow_mut().insert(id, source));
    } else if let Some(source) = PULSE_TIMERS.with(|timers| timers.borrow_mut().remove(&id)) {
        source.remove();
    }
    Ok(())
}

pub(crate) fn indeterminate(id: NativeId) -> bool {
    PULSE_TIMERS.with(|timers| timers.borrow().contains_key(&id))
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
    // A text edit: its view lives inside the scrolled window that
    // carries the id.
    if let Some(view) = TEXT_VIEWS.with(|views| views.borrow().get(&id).cloned()) {
        // Text views have no mnemonic rendering.
        let text = without_accelerators(text);
        let buffer = view.buffer();
        let start = buffer.start_iter();
        let end = buffer.end_iter();
        if buffer.text(&start, &end, true) == text {
            return Ok(());
        }
        SETTING_TEXT.with(|setting| setting.borrow_mut().insert(id));
        buffer.set_text(&text);
        SETTING_TEXT.with(|setting| setting.borrow_mut().remove(&id));
        // The portable set_text publishes (walk's SetText does the
        // same); the swallowed buffer signal would double it.
        return Ok(());
    }
    if lookup(id).is_some_and(|core| core.kind == Kind::LinkLabel)
        && let Ok(label) = widget.clone().downcast::<Label>()
    {
        // A link label's text is markup (walk's SysLink syntax):
        // parse the walk-style links, offer Pango what it
        // understands, and record the pairs for activation.
        let (links, markup) = link_markup_for_pango(text);
        label.set_markup(&markup);
        LINK_PARSES.with(|parses| parses.borrow_mut().insert(id, links));
        return Ok(());
    }
    if let Ok(label) = widget.clone().downcast::<Label>() {
        // Labels render mnemonics; the underline shows only when
        // the portable text carries an accelerator.
        label.set_text(&mnemonic_for_gtk(text));
        label.set_use_underline(text.contains('&'));
        Ok(())
    } else if let Ok(button) = widget.clone().downcast::<Button>() {
        button.set_label(&mnemonic_for_gtk(text));
        button.set_use_underline(text.contains('&'));
        Ok(())
    } else if let Ok(entry) = widget.clone().downcast::<gtk4::Entry>() {
        // Entries have no mnemonic rendering.
        let text = without_accelerators(text);
        if entry.text() == text {
            return Ok(());
        }
        // GtkEntry emits `::changed` twice for one set (the delete
        // and the insert); mark the change so the handler swallows
        // both, then publish exactly once here.
        SETTING_TEXT.with(|setting| setting.borrow_mut().insert(id));
        entry.set_text(&text);
        SETTING_TEXT.with(|setting| setting.borrow_mut().remove(&id));
        if let Some(core) = lookup(id) {
            core.raise_text_changed();
        }
        Ok(())
    } else if let Ok(check) = widget.downcast::<gtk4::CheckButton>() {
        // GtkCheckButton is not a GtkButton in GTK 4; it has its
        // own label property.
        check.set_label(Some(&mnemonic_for_gtk(text)));
        check.set_use_underline(text.contains('&'));
        Ok(())
    } else {
        Err(Error::Unsupported("set_text on this widget"))
    }
}

pub(crate) fn set_title(id: NativeId, title: &str) -> Result<()> {
    // A group box's title lives on its frame.
    if lookup(id).is_some_and(|core| core.kind == Kind::GroupBox) {
        let frame_id = FRAMES
            .with(|frames| frames.borrow().get(&id).copied())
            .ok_or_else(|| Error::Invalid("group box without frame".into()))?;
        let frame = widget(frame_id)?;
        let frame = frame
            .downcast::<gtk4::Frame>()
            .map_err(|_| Error::Invalid("not a frame".into()))?;
        frame.set_label(Some(&without_accelerators(title)));
        return Ok(());
    }

    let widget = widget(id)?;
    let window = widget
        .downcast::<Window>()
        .map_err(|_| Error::Unsupported("set_title on a non-window"))?;
    window.set_title(Some(title));
    Ok(())
}

pub(crate) fn get_text(id: NativeId) -> String {
    // A group box's title lives on its frame.
    if lookup(id).is_some_and(|core| core.kind == Kind::GroupBox)
        && let Some(frame_id) = FRAMES.with(|frames| frames.borrow().get(&id).copied())
        && let Ok(frame) = widget(frame_id).and_then(|widget| {
            widget
                .downcast::<gtk4::Frame>()
                .map_err(|_| Error::Invalid("not a frame".into()))
        })
    {
        return frame.label().map(|label| label.to_string()).unwrap_or_default();
    }

    if let Some(view) = TEXT_VIEWS.with(|views| views.borrow().get(&id).cloned()) {
        let buffer = view.buffer();
        let start = buffer.start_iter();
        let end = buffer.end_iter();
        return buffer.text(&start, &end, true).to_string();
    }

    let Ok(widget) = widget(id) else {
        return String::new();
    };
    if lookup(id).is_some_and(|core| core.kind == Kind::LinkLabel)
        && let Ok(label) = widget.clone().downcast::<Label>()
    {
        // The markup as stored (walk's WM_GETTEXT returns it too);
        // `label.text()` would be the rendered text.
        return label.label().to_string();
    }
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
    // A group box's frame is chrome: it always covers the widget.
    if let Some(frame_id) = FRAMES.with(|frames| frames.borrow().get(&id).copied())
        && let Ok(frame) = widget(frame_id)
    {
        frame.set_size_request(bounds.width, bounds.height);
        if let Some(parent) = frame.parent()
            && let Ok(fixed) = parent.downcast::<Fixed>()
        {
            fixed.move_(&frame, 0.0, 0.0);
        }
    }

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

/// The layout inset of a group box (walk's `compositePos`): the
/// area below the title that children are laid out in. Zero for
/// every other widget.
pub(crate) fn layout_inset(id: NativeId) -> Margins {
    INSETS.with(|insets| insets.borrow().get(&id).copied())
        .unwrap_or_default()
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
    // walk's greedyLayoutItem sizes: min 50x50, ideal 100x100 in
    // 1/96" units (GTK reports DPI 96, so pixels equal units).
    // walk's greedyLayoutItem sizes (min 50x50, ideal 100x100 in
    // 1/96" units, GTK reports DPI 96): the custom widget's box,
    // and walk's `NewGreedyLayoutItem` for its LogView and
    // TableView.
    if matches!(
        core.kind,
        Kind::CustomWidget | Kind::LogView | Kind::TableView | Kind::TreeView | Kind::Splitter | Kind::Sash | Kind::External
    ) {
        if let Ok(widget) = widget(core.id) {
            widget.set_size_request(-1, -1);
        }
        return Measure {
            min: Size::new(50, 50),
            ideal: Size::new(100, 100),
        };
    }
    if core.kind == Kind::TextEdit {
        if let Ok(widget) = widget(core.id) {
            widget.set_size_request(-1, -1);
        }
        return if core.compact_height.get() {
            // walk: min and ideal are the height of the text
            // wrapped at 100 1/96" units wide (GTK reports DPI 96).
            let size = Size::new(100, height_for_width(core.id, 100));
            Measure { min: size, ideal: size }
        } else {
            // walk's non-compact minimum (20x12 dialog units,
            // approximated at GTK's DPI 96) and 100x100 ideal.
            Measure {
                min: Size::new(40, 24),
                ideal: Size::new(100, 100),
            }
        };
    }
    let Ok(widget) = widget(core.id) else {
        return Measure::default();
    };
    // The previous layout pass set an explicit size request; forget
    // it first, or GTK would measure our own last answer instead of
    // the content.
    widget.set_size_request(-1, -1);
    if core.kind == Kind::ImageView {
        // walk's ImageView.CreateLayoutItem: mode-dependent size
        // hints (the helper is shared with Windows).
        return crate::widgets::imageview_measure(core, dpi(core.id));
    }
    if core.kind == Kind::LinkLabel {
        // walk passes the widget's maximum width to
        // LM_GETIDEALSIZE; here a cap becomes a fixed request
        // with wrapping, so the height follows the wrapped text.
        let max_width = core.geometry.borrow().max_size.width;
        if max_width > 0
            && let Ok(label) = widget.clone().downcast::<Label>()
        {
            label.set_wrap(true);
            label.set_size_request(max_width, -1);
        }
    }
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

/// walk's link markup (`<a id="..." href="...">text</a>` — tag and
/// attribute names per SysLink's case tolerance) rewritten for
/// Pango: tags lowercased, `href` kept, `id` offered as `title`
/// (Pango's own attribute), other attributes dropped. The pairs
/// come back in order so activation can recover ids by URL.
///
/// Attribute values are treated as raw (SysLink reads them to the
/// closing quote) and XML-escaped for Pango; the text between tags
/// is the caller's to escape, as it must be for SysLink too.
fn link_markup_for_pango(text: &str) -> (Vec<(String, String)>, String) {
    let mut links = Vec::new();
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < text.len() {
        // An opening link tag: '<' + a/A + whitespace or '>'.
        if bytes[i] == b'<'
            && i + 2 <= text.len()
            && (bytes[i + 1] == b'a' || bytes[i + 1] == b'A')
            && (i + 2 == text.len() || bytes[i + 2].is_ascii_whitespace() || bytes[i + 2] == b'>')
            && let Some(end) = text[i..].find('>').map(|offset| i + offset)
        {
            let tag = &text[i + 2..end];
            let href = html_attr(tag, "href").unwrap_or_default();
            let id = html_attr(tag, "id").unwrap_or_default();
            links.push((id.clone(), href.clone()));
            out.push_str("<a href=\"");
            out.push_str(&xml_escape(&href));
            out.push('"');
            if !id.is_empty() {
                out.push_str(" title=\"");
                out.push_str(&xml_escape(&id));
                out.push('"');
            }
            out.push('>');
            i = end + 1;
            continue;
        }
        // A closing link tag: '</a>'.
        if bytes[i] == b'<'
            && i + 3 <= text.len()
            && bytes[i + 1] == b'/'
            && (bytes[i + 2] == b'a' || bytes[i + 2] == b'A')
            && (i + 3 == text.len() || bytes[i + 3].is_ascii_whitespace() || bytes[i + 3] == b'>')
            && let Some(end) = text[i..].find('>').map(|offset| i + offset)
        {
            out.push_str("</a>");
            i = end + 1;
            continue;
        }
        let ch = text[i..].chars().next().expect("i is on a char boundary");
        i += ch.len_utf8();
        out.push(ch);
    }
    (links, out)
}

/// One quoted attribute from an opening tag, name
/// case-insensitively (`SysLink` reads both spellings).
fn html_attr(tag: &str, name: &str) -> Option<String> {
    let lowered = tag.to_ascii_lowercase();
    let mut search = 0;
    while let Some(found) = lowered[search..].find(name) {
        let at = search + found;
        search = at + name.len();
        let before_ok = at == 0 || lowered.as_bytes()[at - 1].is_ascii_whitespace();
        let mut equals = at + name.len();
        while equals < lowered.len() && lowered.as_bytes()[equals] == b' ' {
            equals += 1;
        }
        if !before_ok || lowered.as_bytes().get(equals) != Some(&b'=') {
            continue;
        }
        let mut quote = equals + 1;
        while quote < lowered.len() && lowered.as_bytes()[quote] == b' ' {
            quote += 1;
        }
        let quote_char = *lowered.as_bytes().get(quote)?;
        if quote_char != b'"' && quote_char != b'\'' {
            continue;
        }
        let rest = &tag[quote + 1..];
        if let Some(end) = rest.find(quote_char as char) {
            return Some(rest[..end].to_string());
        }
    }
    None
}

/// Minimal XML escaping for attribute values going into Pango
/// markup (attribute values are raw, as SysLink reads them).
fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// ---------------------------------------------------------------------------
// NotifyIcon: no tray on this platform (GTK4 removed the tray icon
// API; walk's tray is Windows-only). The calls are no-ops — the
// object exists, the shell calls do nothing, the events never fire.
// ---------------------------------------------------------------------------

pub(crate) fn tray_add(_window: NativeId) -> Result<()> {
    Ok(())
}

pub(crate) fn tray_set_icon(_window: NativeId, _icon: Option<&crate::icon::Icon>) -> Result<()> {
    Ok(())
}

pub(crate) fn tray_set_tool_tip(_window: NativeId, _tool_tip: &str) -> Result<()> {
    Ok(())
}

pub(crate) fn tray_set_visible(_window: NativeId, _visible: bool) -> Result<()> {
    Ok(())
}

pub(crate) fn tray_show_message(
    _window: NativeId,
    _title: &str,
    _info: &str,
    _kind: crate::widgets::BalloonKind,
    _icon: Option<&crate::icon::Icon>,
) -> Result<()> {
    Ok(())
}

pub(crate) fn tray_delete(_window: NativeId) -> Result<()> {
    Ok(())
}

// Only the tray dispatch calls these — a Windows-only path (the
// unit tests keep it alive in test builds).
#[allow(dead_code)]
pub(crate) fn tray_show_context_menu(_window: NativeId, _nodes: &[crate::menu::MenuNode]) -> Result<()> {
    Ok(())
}

#[allow(dead_code)]
pub(crate) fn cursor_position() -> (i32, i32) {
    (0, 0)
}


// ---------------------------------------------------------------------------
// Dialog (walk's Dialog.Run): a nested loop over GLib's — the
// owner is desensitized, and the dialog's close quits it.
// ---------------------------------------------------------------------------

pub(crate) fn run_modal_loop(dialog: NativeId, owner: Option<NativeId>) -> Result<i32> {
    if let Some(owner) = owner
        && let Ok(owner_widget) = widget(owner)
    {
        owner_widget.set_sensitive(false);
    }
    let main_loop = glib::MainLoop::new(None, false);
    MODAL_LOOPS.with(|loops| loops.borrow_mut().insert(dialog, main_loop.clone()));
    main_loop.run();
    MODAL_LOOPS.with(|loops| loops.borrow_mut().remove(&dialog));
    if let Some(owner) = owner
        && let Ok(owner_widget) = widget(owner)
    {
        owner_widget.set_sensitive(true);
        owner_widget.activate();
    }
    Ok(0)
}

/// The default button (walk's `BS_DEFPUSHBUTTON`): GTK's default
/// widget is what Enter presses in the window.
pub(crate) fn set_button_default(id: NativeId, default: bool) -> Result<()> {
    use gtk4::{Button, Window};
    let button_widget = widget(id)?;
    let Some(root) = button_widget.root() else {
        return Ok(());
    };
    let Some(window) = root.downcast_ref::<Window>() else {
        return Ok(());
    };
    if default {
        if let Ok(button) = button_widget.downcast::<Button>() {
            window.set_default_widget(Some(&button));
        }
    } else {
        window.set_default_widget(None::<&gtk4::Widget>);
    }
    Ok(())
}

/// Stages the cancel button for the Escape handler above.
pub(crate) fn dialog_set_cancel(dialog: NativeId, button: Option<NativeId>) {
    DIALOG_CANCEL.with(|cancel| {
        let mut cancel = cancel.borrow_mut();
        match button {
            Some(button) => {
                cancel.insert(dialog, button);
            }
            None => {
                cancel.remove(&dialog);
            }
        }
    });
}

// ---------------------------------------------------------------------------
// ProgressIndicator: no taskbar progress API on this platform —
// the state lives in the portable layer, these are no-ops.
// ---------------------------------------------------------------------------

pub(crate) fn progress_attach(_window: NativeId) -> Result<()> {
    Ok(())
}

pub(crate) fn progress_release(_window: NativeId) {}

pub(crate) fn progress_set_state(
    _window: NativeId,
    _state: crate::progressindicator::ProgressState,
) -> Result<()> {
    Ok(())
}

pub(crate) fn progress_set_value(_window: NativeId, _completed: u64, _total: u64) -> Result<()> {
    Ok(())
}

pub(crate) fn progress_set_overlay(
    _window: NativeId,
    _icon: Option<&crate::icon::Icon>,
    _description: &str,
) -> Result<()> {
    Ok(())
}


// ---------------------------------------------------------------------------
// Backgrounds (walk's SetBackground): a per-widget CSS provider
// with the canonical raster as a stretched background-image —
// GTK4 has no programmatic background paint outside CSS.
// ---------------------------------------------------------------------------

pub(crate) fn set_background_image(id: NativeId, image: Option<&image::RgbaImage>) {
    use gtk4::prelude::*;
    use gtk4::CssProvider;

    let Ok(widget) = widget(id) else {
        return;
    };
    // One provider per widget, keyed by a unique class so the
    // selector matches only this widget; the old provider (if
    // any) is detached from the display first.
    let class_name = format!("xui-bg-{id}");
    widget.remove_css_class(&class_name);
    if let Some(old) = BACKEND_CSS.with(|css| css.borrow_mut().remove(&id)) {
        gtk4::style_context_remove_provider_for_display(&widget.display(), &old);
    }
    let Some(image) = image else {
        return;
    };
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png);
    if image.write_with_encoder(encoder).is_err() {
        return;
    }
    let encoded = base64(&png);
    let css = format!(
        ".{class_name} {{
            background-image: url(data:image/png;base64,{encoded});
            background-size: 100% 100%;
            background-repeat: no-repeat;
        }}"
    );
    let provider = CssProvider::new();
    provider.load_from_string(&css);
    widget.add_css_class(&class_name);
    gtk4::style_context_add_provider_for_display(
        &widget.display(),
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    // Keep the provider alive with the widget's data.
    BACKEND_CSS.with(|css| css.borrow_mut().insert(id, provider));
}

/// Minimal base64 for the CSS data URI (the only user of base64
/// in the crate — the `image` crate encodes the PNG itself).
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}


// ---------------------------------------------------------------------------
// TreeView (walk's treeview.go): GtkTreeView + TreeStore — the
// store keeps one text column and a dummy child per expandable
// row, populated on first expansion (walk's lazy
// insertChildren).
// ---------------------------------------------------------------------------

thread_local! {
    static TREE_MODELS: RefCell<HashMap<NativeId, Rc<dyn crate::treeview::TreeModel>>> =
        RefCell::new(HashMap::new());
    /// Item pointers already populated with their real children.
    static TREE_POPULATED: RefCell<HashMap<NativeId, HashSet<usize>>> =
        RefCell::new(HashMap::new());
}

#[allow(deprecated)]
fn tree_store(id: NativeId) -> Option<TreeStore> {
    let widget = widget(id).ok()?;
    let view = widget.downcast::<TreeView>().ok()?;
    view.model()?.downcast::<TreeStore>().ok()
}

#[allow(deprecated)]
fn tree_view(id: NativeId) -> Option<TreeView> {
    widget(id).ok()?.downcast::<TreeView>().ok()
}

/// Appends `item` under `parent` (or as a root), with a dummy
/// child when the item claims children — the marker the first
/// expansion replaces.
#[allow(deprecated)]
fn insert_tree_item(
    store: &TreeStore,
    parent: Option<&gtk4::TreeIter>,
    item: &Rc<dyn crate::treeview::TreeItem>,
) -> gtk4::TreeIter {
    let iter = store.append(parent);
    store.set_value(&iter, 0, &item.text().to_value());
    if item.has_child() {
        let dummy = store.append(Some(&iter));
        store.set_value(&dummy, 0, &String::new().to_value());
    }
    iter
}

/// The TreePath of `item`: the index of each node among its
/// siblings, from the root down.
#[allow(deprecated)]
fn tree_path_of(
    id: NativeId,
    item: &Rc<dyn crate::treeview::TreeItem>,
) -> Option<gtk4::TreePath> {
    let model = TREE_MODELS.with(|map| map.borrow().get(&id).cloned())?;
    let mut indices = Vec::new();
    let mut current = item.clone();
    loop {
        let parent = current.parent().and_then(|weak| weak.upgrade());
        let index = match &parent {
            None => (0..model.root_count()).find(|i| {
                model
                    .root_at(*i)
                    .map(|root| Rc::ptr_eq(&root, &current))
                    .unwrap_or(false)
            }),
            Some(parent) => (0..parent.child_count()).find(|i| {
                parent
                    .child_at(*i)
                    .map(|child| Rc::ptr_eq(&child, &current))
                    .unwrap_or(false)
            }),
        }?;
        indices.push(index as i32);
        match parent {
            Some(parent) => current = parent,
            None => break,
        }
    }
    indices.reverse();
    Some(gtk4::TreePath::from_indices(&indices))
}

/// The item at a path — down through the model by index.
#[allow(deprecated)]
fn tree_item_at_path(id: NativeId, path: &gtk4::TreePath) -> Option<Rc<dyn crate::treeview::TreeItem>> {
    let model = TREE_MODELS.with(|map| map.borrow().get(&id).cloned())?;
    let indices = path.indices();
    let mut current = model.root_at(*indices.first()? as usize)?;
    for index in indices.iter().skip(1) {
        current = current.child_at(*index as usize)?;
    }
    Some(current)
}

/// The item at a TreeIter (selection reads): the path of the
/// iter, then the model walk.
#[allow(deprecated)]
fn tree_item_at_iter(
    id: NativeId,
    store: &TreeStore,
    iter: &gtk4::TreeIter,
) -> Option<Rc<dyn crate::treeview::TreeItem>> {
    use gtk4::prelude::TreeModelExt;
    let path = store.path(iter);
    tree_item_at_path(id, &path)
}

/// First expansion: replace the dummy with the real children
/// (walk's insertChildren), once per item.
#[allow(deprecated)]
fn populate_tree_row(id: NativeId, view: &TreeView, path: &gtk4::TreePath) {
    use gtk4::prelude::TreeModelExt;
    let Some(store) = tree_store(id) else {
        return;
    };
    let Some(iter) = store.iter(path) else {
        return;
    };
    let Some(item) = tree_item_at_path(id, path) else {
        return;
    };
    let pointer = Rc::as_ptr(&item) as *const () as usize;
    let fresh = TREE_POPULATED.with(|set| {
        let mut set = set.borrow_mut();
        set.entry(id).or_default().insert(pointer)
    });
    if !fresh {
        return;
    }
    // The dummy marker is the first child; the real children go
    // in BEFORE it is removed — a parent left childless collapses
    // (GTK drops the expansion), and its children would never
    // join the view's row tree: unselectable and invisible. With
    // rows present the expansion never wavers, so no second
    // row_expanded fires either.
    let marker = store.iter_children(Some(&iter));
    let count = item.child_count();
    for index in 0..count {
        if let Some(child) = item.child_at(index) {
            insert_tree_item(&store, Some(&iter), &child);
        }
    }
    if let Some(marker) = marker {
        // `remove` returns false when the removed row was the
        // last child — the row is still gone.
        store.remove(&marker);
    }
    if count == 0 {
        // Nothing to expand after all (walk clears cChildren so
        // the expander disappears).
        view.collapse_row(path);
    }
}

#[allow(deprecated)]
pub(crate) fn tree_set_model(
    id: NativeId,
    model: Option<&Rc<dyn crate::treeview::TreeModel>>,
) -> Result<()> {
    let Some(view) = tree_view(id) else {
        return Err(Error::Invalid("tree view is gone".into()));
    };
    TREE_MODELS.with(|map| {
        let mut map = map.borrow_mut();
        match model {
            Some(model) => {
                map.insert(id, model.clone());
            }
            None => {
                map.remove(&id);
            }
        }
    });
    TREE_POPULATED.with(|set| set.borrow_mut().remove(&id));

    match model {
        Some(model) => {
            let store = TreeStore::new(&[String::static_type()]);
            for index in 0..model.root_count() {
                if let Some(root) = model.root_at(index) {
                    insert_tree_item(&store, None, &root);
                }
            }
            SETTING_TREE.with(|setting| setting.borrow_mut().insert(id));
            view.set_model(Some(&store));
            // Browse: the mode walk's single-selection tree wants;
            // the row-based selection calls behave in it (the
            // working TableView path uses it too).
            view.selection().set_mode(gtk4::SelectionMode::Browse);
            SETTING_TREE.with(|setting| setting.borrow_mut().remove(&id));
        }
        None => {
            view.set_model(None::<&TreeStore>);
        }
    }
    Ok(())
}

#[allow(deprecated)]
pub(crate) fn tree_current_item(id: NativeId) -> Option<Rc<dyn crate::treeview::TreeItem>> {
    let view = tree_view(id)?;
    let store = tree_store(id)?;
    let (_, iter) = view.selection().selected()?;
    tree_item_at_iter(id, &store, &iter)
}

#[allow(deprecated)]
pub(crate) fn tree_select_item(
    id: NativeId,
    item: &Rc<dyn crate::treeview::TreeItem>,
) -> Result<()> {
    let view = tree_view(id).ok_or_else(|| Error::Invalid("tree view is gone".into()))?;
    let path = tree_path_of(id, item)
        .ok_or_else(|| Error::Invalid("item is not in the model".into()))?;
    // Expand FIRST: on a lazily populated tree the path may
    // resolve to the dummy child, and the first expansion
    // replaces the dummy — selecting before that would land the
    // selection on the row that is about to be removed.
    SETTING_TREE.with(|setting| setting.borrow_mut().insert(id));
    view.expand_to_path(&path);
    view.selection().select_path(&path);
    SETTING_TREE.with(|setting| setting.borrow_mut().remove(&id));
    // One publish per programmatic selection (walk's
    // TVN_SELCHANGED behavior on Windows).
    if let Some(core) = lookup(id) {
        core.raise_tree_current_item_changed();
    }
    Ok(())
}

#[allow(deprecated)]
pub(crate) fn tree_ensure_visible(
    id: NativeId,
    item: &Rc<dyn crate::treeview::TreeItem>,
) -> Result<()> {
    let view = tree_view(id).ok_or_else(|| Error::Invalid("tree view is gone".into()))?;
    let path = tree_path_of(id, item)
        .ok_or_else(|| Error::Invalid("item is not in the model".into()))?;
    view.expand_to_path(&path);
    view.scroll_to_cell(Some(&path), None, false, 0.0, 0.0);
    Ok(())
}

#[allow(deprecated)]
pub(crate) fn tree_expanded(id: NativeId, item: &Rc<dyn crate::treeview::TreeItem>) -> bool {
    let (Some(view), Some(path)) = (tree_view(id), tree_path_of(id, item)) else {
        return false;
    };
    view.row_expanded(&path)
}

#[allow(deprecated)]
pub(crate) fn tree_set_expanded(
    id: NativeId,
    item: &Rc<dyn crate::treeview::TreeItem>,
    expanded: bool,
) -> Result<()> {
    let view = tree_view(id).ok_or_else(|| Error::Invalid("tree view is gone".into()))?;
    let path = tree_path_of(id, item)
        .ok_or_else(|| Error::Invalid("item is not in the model".into()))?;
    if expanded {
        view.expand_row(&path, false);
    } else {
        view.collapse_row(&path);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// ListBox (walk's listbox.go): heights flow through the styler
// into row size requests; the owner-draw canvas is Windows-only
// in v1 (GTK keeps native row rendering — documented).
// ---------------------------------------------------------------------------

/// Window classes are a Windows concept — registering is a
/// no-op here (the widget API is the same everywhere).
pub(crate) fn register_window_class(_name: &str) -> Result<()> {
    Ok(())
}

// MDI (walk's mdi.go) is Windows-only: GTK has no child
// windows inside a window (walk's multiplatform note) — the
// whole seam reports Unsupported, so MdiMainWindow::new fails
// cleanly on this platform.

pub(crate) fn mdi_supported() -> bool {
    false
}

pub(crate) fn mdi_create_client(_frame: NativeId) -> Result<NativeId> {
    Err(Error::Unsupported("MdiMainWindow"))
}

pub(crate) fn mdi_set_window_menu(
    _frame: NativeId,
    _client: NativeId,
    _nodes: &[crate::menu::MenuNode],
) -> Result<()> {
    Err(Error::Unsupported("mdi_set_window_menu"))
}

pub(crate) fn mdi_arrange(_client: NativeId, _command: u8) -> Result<()> {
    Err(Error::Unsupported("mdi_arrange"))
}

pub(crate) fn mdi_create_child(_frame: NativeId, _title: &str) -> Result<NativeId> {
    Err(Error::Unsupported("mdi_create_child"))
}

pub(crate) fn mdi_child_added(_frame: NativeId, _child: NativeId) {}

pub(crate) fn mdi_set_child_title(
    _frame: NativeId,
    _client: NativeId,
    _child: NativeId,
    _title: &str,
) -> Result<()> {
    Err(Error::Unsupported("mdi_set_child_title"))
}

pub(crate) fn mdi_destroy_child(_client: NativeId, _child: NativeId) {}

pub(crate) fn mdi_activate_child(_client: NativeId, _child: NativeId) {}

pub(crate) fn mdi_active_child(_client: NativeId) -> NativeId {
    0
}

pub(crate) fn mdi_activate_sibling(_client: NativeId, _previous: bool) {}

pub(crate) fn mdi_maximize(_client: NativeId, _child: NativeId) {}

pub(crate) fn mdi_restore(_client: NativeId, _child: NativeId) {}

pub(crate) fn mdi_minimize(_child: NativeId) {}

pub(crate) fn mdi_is_maximized(_child: NativeId) -> bool {
    false
}

pub(crate) fn mdi_is_minimized(_child: NativeId) -> bool {
    false
}

/// Creates with the given class — ignored on GTK (the widget
/// becomes a plain container, see `Kind::External`).
pub(crate) fn create_with_class(kind: Kind, parent: NativeId, _class: &str) -> Result<NativeId> {
    create_widget(kind, Some(parent), "", Orientation::Horizontal)
}

pub(crate) fn measure_text(core: &Core, text: &str, max_width: i32, word_break: bool) -> Size {
    let label = gtk4::Label::new(Some(text));
    if word_break {
        label.set_wrap(true);
    }
    let width = max_width.max(1);
    let _ = core;
    // (min_w, min_h, natural_w, natural_h) — the natural height
    // at this width is the wrapped height.
    let measured = label.measure(gtk4::Orientation::Vertical, width);
    Size::new(width, measured.3.max(0))
}

pub(crate) fn list_item_count(id: NativeId) -> usize {
    let Some(list) = list_of(id) else {
        return 0;
    };
    let mut count: i32 = 0;
    while list.row_at_index(count).is_some() {
        count += 1;
    }
    count.max(0) as usize
}

pub(crate) fn list_item_text(id: NativeId, index: usize) -> String {
    use gtk4::prelude::*;
    let Some(list) = list_of(id) else {
        return String::new();
    };
    let Some(row) = list.row_at_index(index as i32) else {
        return String::new();
    };
    row.child()
        .and_then(|child| child.downcast::<gtk4::Label>().ok())
        .map(|label| label.label().to_string())
        .unwrap_or_default()
}

pub(crate) fn list_append_item(id: NativeId, text: &str) {
    let Some(list) = list_of(id) else {
        return;
    };
    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&gtk4::Label::new(Some(text))));
    list.append(&row);
}

pub(crate) fn list_item_visible(id: NativeId, index: usize) -> bool {
    let Some(list) = list_of(id) else {
        return false;
    };
    // GtkListBox does not virtualize: a row exists whenever the
    // list is shown (walk reads the scroll position — see
    // `list_ensure_visible` for the gap).
    list.row_at_index(index as i32)
        .map(|row| row.is_visible() && list.is_mapped())
        .unwrap_or(false)
}

pub(crate) fn list_ensure_visible(id: NativeId, index: usize) {
    // GTK4 has no `scroll_to_row` (the GTK3 call is gone) and
    // focus-stealing is worse than the gap — documented: the
    // filebrowser's log-follow does not scroll on GTK yet.
    let _ = (id, index);
}

pub(crate) fn list_set_owner_draw(_id: NativeId, _on: bool) -> Result<()> {
    // GTK rows are already custom-built; there is no style bit
    // to flip (walk's LBS_OWNERDRAWVARIABLE is Windows).
    Ok(())
}

pub(crate) fn list_set_item_height(id: NativeId, index: usize, height: i32) {
    let Some(list) = list_of(id) else {
        return;
    };
    if let Some(row) = list.row_at_index(index as i32) {
        row.set_size_request(-1, height.max(1));
    }
}

#[cfg(test)]
mod link_markup_tests {
    use super::{html_attr, link_markup_for_pango};

    #[test]
    fn walk_links_become_pango_links_with_title_ids() {
        let (links, markup) = link_markup_for_pango(
            "I can contain links like <a id=\"this\" href=\"https://golang.org\">this</a>.",
        );
        assert_eq!(
            links,
            vec![("this".to_string(), "https://golang.org".to_string())]
        );
        assert_eq!(
            markup,
            "I can contain links like <a href=\"https://golang.org\" title=\"this\">this</a>."
        );
    }

    #[test]
    fn uppercase_tags_and_a_link_without_an_id() {
        let (links, markup) =
            link_markup_for_pango("<A ID=\"first\" HREF=\"u1\">one</A> then <A HREF=\"u2\">two</A>");
        assert_eq!(
            links,
            vec![
                ("first".to_string(), "u1".to_string()),
                (String::new(), "u2".to_string()),
            ]
        );
        assert!(markup.contains("<a href=\"u1\" title=\"first\">one</a>"));
        assert!(markup.contains("<a href=\"u2\">two</a>"));
        assert!(markup.contains("</a>"));
    }

    #[test]
    fn attribute_values_are_raw_and_escaped_for_pango() {
        let (links, markup) = link_markup_for_pango("<a id=\"x\" href=\"a&b\">go</a>");
        // Raw in what the caller gave us...
        assert_eq!(links[0].1, "a&b");
        // ...escaped for Pango.
        assert!(markup.contains("href=\"a&amp;b\""));
    }

    #[test]
    fn plain_text_passes_through_unchanged() {
        let (links, markup) = link_markup_for_pango("no links, just < text");
        assert!(links.is_empty());
        assert_eq!(markup, "no links, just < text");
    }

    #[test]
    fn attributes_are_found_case_insensitively_and_between_words() {
        assert_eq!(
            html_attr(" id=\"x\" href=\"y\"", "id").as_deref(),
            Some("x")
        );
        // 'id' inside another word is not the attribute.
        assert_eq!(html_attr(" valid=\"x\"", "id"), None);
    }
}
