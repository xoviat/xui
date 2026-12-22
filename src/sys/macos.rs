//! macOS implementation of the platform layer: AppKit through the
//! `objc2` crates.
//!
//! Following walk's `multiplatform.md`: walk's own layout engine
//! places children by setting AppKit frames (with AppKit's
//! bottom-left origin flipped back to walk's top-left), measurement
//! comes from the controls themselves, and [`dpi`] is 96, so native
//! pixels equal 1/96 inch units — Retina scaling is the system's
//! business.
//!
//! Only the basic widgets exist here for now — `MainWindow`,
//! `Composite`, `Label` and `PushButton`; the rest return
//! [`Error::Unsupported`] from [`create_widget`] until the Windows
//! and Linux sides are complete.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSButton, NSEvent,
    NSEventModifierFlags, NSEventType, NSDatePicker, NSDatePickerElementFlags,
    NSDatePickerStyle, NSTextField, NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_core_foundation::CFRunLoop;
use objc2_foundation::{NSDate, NSPoint, NSRect, NSRunLoop, NSSize, NSString};

use super::{Measure, NativeId, lookup, without_accelerators};
use crate::accessibility::{AccRole, AccState};
use crate::core::{Core, Kind};
use crate::error::{Error, Result};
use crate::geometry::{Alignment2D, Margins, Point, Rectangle, Size};
use crate::Color;
use crate::layout::Orientation;

thread_local! {
    /// Strong references: an AppKit object lives until `destroy`
    /// removes it, mirroring the native-window lifetimes of the other
    /// backends, together with the backend-side state each widget
    /// needs.
    static WIDGETS: RefCell<HashMap<NativeId, Rc<Native>>> = RefCell::new(HashMap::new());

    /// The next widget id. Backends choose their own id scheme.
    static NEXT_ID: Cell<NativeId> = const { Cell::new(1) };

    /// The exit code for the message loop, plus whether an exit was
    /// requested — also before the loop started, like a queued
    /// `WM_QUIT` on Windows.
    static EXIT_REQUESTED: Cell<Option<i32>> = const { Cell::new(None) };
}

/// A native widget and its backend-side state.
enum Native {
    Window {
        window: Retained<NSWindow>,
        /// Keeps the delegate alive: `NSWindow.delegate` is weak.
        /// Never read — dropped when the widget is destroyed.
        #[allow(dead_code)]
        delegate: Retained<ResizeDelegate>,
    },
    View(Retained<NSView>),
    Label(Retained<NSTextField>),
    Button {
        button: Retained<NSButton>,
        /// Keeps the action target alive: controls do not retain
        /// their target. Never read — dropped when the widget is
        /// destroyed.
        #[allow(dead_code)]
        target: Retained<ClickTarget>,
    },
    /// A date or time picker: the control plus its action target
    /// (same retention story as the button).
    DatePicker {
        picker: Retained<NSDatePicker>,
        #[allow(dead_code)]
        target: Retained<ClickTarget>,
    },
}

impl Native {
    /// The widget as a view. Windows have no view of their own;
    /// their children live in the content view, see
    /// [`container_view`].
    fn view(&self) -> Option<&NSView> {
        match self {
            Native::Window { .. } => None,
            Native::View(view) => Some(view),
            Native::Label(label) => Some(label),
            Native::Button { button, .. } => Some(button),
            Native::DatePicker { picker, .. } => Some(picker),
        }
    }
}

fn widget(id: NativeId) -> Result<Rc<Native>> {
    WIDGETS.with(|widgets| widgets.borrow().get(&id).cloned())
        .ok_or_else(|| Error::Invalid(format!("unknown native widget {id}")))
}

/// The view that holds this widget's children: the window's content
/// view, or the widget itself when it is a view.
fn container_view(native: &Native) -> Result<Retained<NSView>> {
    match native {
        Native::Window { window, .. } => window
            .contentView()
            .ok_or_else(|| Error::Platform("window without content view".into())),
        other => other
            .view()
            .map(|view| view.retain())
            .ok_or_else(|| Error::Invalid("not a container".into())),
    }
}

fn next_id() -> NativeId {
    NEXT_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

fn application() -> Result<Retained<NSApplication>> {
    let mtm = MainThreadMarker::new().ok_or_else(|| {
        Error::Platform("macOS requires the application on the main thread".into())
    })?;
    let app = NSApplication::sharedApplication(mtm);
    // A regular application, as every walk program is: it appears
    // in the Dock and can come to the foreground.
    let _ = app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    Ok(app)
}

fn nsstring(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

// ---------------------------------------------------------------------------
// Target and delegate objects. AppKit reaches these through the
// Objective-C runtime; walk gets the same notifications from window
// messages.
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ClickIvars {
    id: Cell<NativeId>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ClickIvars]
    struct ClickTarget;

    impl ClickTarget {
        /// The action of a push button — walk's `BN_CLICKED`.
        #[unsafe(method(xuiClicked:))]
        fn xui_clicked(&self, _sender: Option<&AnyObject>) {
            let id = self.ivars().id.get();
            if let Some(core) = lookup(id) {
                core.raise_clicked();
            }
        }

        /// The action of a date/time picker — walk's
        /// `DTN_DATETIMECHANGE`: read the new value and commit
        /// through the portable half.
        #[unsafe(method(xuiDateChanged:))]
        fn xui_date_changed(&self, _sender: Option<&AnyObject>) {
            let id = self.ivars().id.get();
            let Some(core) = lookup(id) else {
                return;
            };
            match core.kind {
                Kind::DateEdit => {
                    if let Ok(date) = date_edit_date(id) {
                        crate::widgets::DateEdit(core).commit(date);
                    }
                }
                Kind::TimeEdit => {
                    if let Ok(time) = time_edit_time(id) {
                        crate::widgets::TimeEdit(core).commit(time);
                    }
                }
                _ => {}
            }
        }
    }

    unsafe impl NSObjectProtocol for ClickTarget {}
);

impl ClickTarget {
    fn new(id: NativeId, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ClickIvars {
            id: Cell::new(id),
        });
        unsafe { msg_send![super(this), init] }
    }
}

#[derive(Default)]
struct ResizeIvars {
    id: Cell<NativeId>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ResizeIvars]
    struct ResizeDelegate;

    impl ResizeDelegate {
        /// The counterpart of walk's `WM_WINDOWPOSCHANGED`: relayout
        /// when the window is resized.
        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &AnyObject) {
            let id = self.ivars().id.get();
            if let Some(core) = lookup(id) {
                crate::layout::start_layout(&core);
            }
        }

        /// Closing the main window ends the message loop, as
        /// `WM_DESTROY -> PostQuitMessage` does on Windows.
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _sender: &NSWindow) -> bool {
            let id = self.ivars().id.get();
            if let Some(core) = lookup(id) {
                if core.kind == Kind::MainWindow {
                    post_quit(0);
                } else {
                    // A dialog's close ends its modal wait, not
                    // the app (the loop watches the widget map).
                    WIDGETS.with(|widgets| widgets.borrow_mut().remove(&id));
                    crate::application::forget_window(id);
                }
            }
            true
        }
    }

    unsafe impl NSObjectProtocol for ResizeDelegate {}
);

unsafe impl NSWindowDelegate for ResizeDelegate {}

impl ResizeDelegate {
    fn new(id: NativeId, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ResizeIvars {
            id: Cell::new(id),
        });
        unsafe { msg_send![super(this), init] }
    }
}

// ---------------------------------------------------------------------------
// The interface used by the portable layer
// ---------------------------------------------------------------------------

pub(crate) fn create_widget(
    kind: Kind,
    parent: Option<NativeId>,
    title: &str,
    _orientation: Orientation,
) -> Result<NativeId> {
    let mtm = MainThreadMarker::new().ok_or_else(|| {
        Error::Platform("macOS requires widgets on the main thread".into())
    })?;
    let id = next_id();

    let native = match kind {
        Kind::MainWindow => {
            let content_rect = NSRect {
                origin: NSPoint { x: 0.0, y: 0.0 },
                size: NSSize {
                    width: 800.0,
                    height: 600.0,
                },
            };
            // TODO: a sensible initial position (AppKit cascades
            // windows when asked).
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    content_rect,
                    NSWindowStyleMask::Titled
                        | NSWindowStyleMask::Closable
                        | NSWindowStyleMask::Miniaturizable
                        | NSWindowStyleMask::Resizable,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            unsafe { window.setReleasedWhenClosed(false) };
            window.setTitle(&nsstring(title));

            // The delegate drives resize relayout and closing; the
            // window's weak delegate reference is backed by ours.
            let delegate = ResizeDelegate::new(id, mtm);
            window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

            Native::Window { window, delegate }
        }
        // walk's dialogWindowClass: a titled, resizable toplevel
        // (its owner is not wired on macOS yet — centering and
        // owner-disable are Windows/Linux behavior for now).
        Kind::Dialog => {
            let content_rect = NSRect {
                origin: NSPoint { x: 0.0, y: 0.0 },
                size: NSSize {
                    width: 800.0,
                    height: 600.0,
                },
            };
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    content_rect,
                    NSWindowStyleMask::Titled
                        | NSWindowStyleMask::Closable
                        | NSWindowStyleMask::Resizable,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            unsafe { window.setReleasedWhenClosed(false) };
            window.setTitle(&nsstring(title));

            let delegate = ResizeDelegate::new(id, mtm);
            window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

            Native::Window { window, delegate }
        }
        // The class name is a Windows concept — a plain view
        // (documented), the same widget API everywhere.
        Kind::External => {
            let view = NSView::initWithFrame(
                NSView::alloc(mtm),
                NSRect {
                    origin: NSPoint { x: 0.0, y: 0.0 },
                    size: NSSize {
                        width: 0.0,
                        height: 0.0,
                    },
                },
            );
            Native::View(view)
        }
        // The browser: WKWebView is a documented slot — the
        // constructor reports Unsupported before reaching here
        // (webview_create), so this arm only keeps the match
        // total, as External's does.
        Kind::WebView => {
            let view = NSView::initWithFrame(
                NSView::alloc(mtm),
                NSRect {
                    origin: NSPoint { x: 0.0, y: 0.0 },
                    size: NSSize {
                        width: 0.0,
                        height: 0.0,
                    },
                },
            );
            Native::View(view)
        }
        // MDI is Windows-only — never created here; the arm
        // keeps the match total.
        Kind::MdiChild => {
            let view = NSView::initWithFrame(
                NSView::alloc(mtm),
                NSRect {
                    origin: NSPoint { x: 0.0, y: 0.0 },
                    size: NSSize {
                        width: 0.0,
                        height: 0.0,
                    },
                },
            );
            Native::View(view)
        }
        Kind::Composite => {
            let view = NSView::initWithFrame(
                NSView::alloc(mtm),
                NSRect {
                    origin: NSPoint { x: 0.0, y: 0.0 },
                    size: NSSize {
                        width: 0.0,
                        height: 0.0,
                    },
                },
            );
            Native::View(view)
        }
        Kind::Label => Native::Label(NSTextField::labelWithString(&nsstring(""), mtm)),
        Kind::PushButton => {
            let target = ClickTarget::new(id, mtm);
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &nsstring(""),
                    Some(&target),
                    Some(objc2::sel!(xuiClicked:)),
                    mtm,
                )
            };
            Native::Button { button, target }
        }
        // walk's DateEdit is the Win32 SysDateTimePick32; macOS
        // gets NSDatePicker — the text-field-and-stepper style
        // (the stepper is the up/down walk never exposes), with
        // the element flags splitting date from time (walk hides
        // that split inside its format string).
        Kind::DateEdit | Kind::TimeEdit => {
            let picker = NSDatePicker::initWithFrame(
                NSDatePicker::alloc(mtm),
                NSRect {
                    origin: NSPoint { x: 0.0, y: 0.0 },
                    size: NSSize {
                        width: 120.0,
                        height: 22.0,
                    },
                },
            );
            picker.setDatePickerStyle(NSDatePickerStyle::TextFieldAndStepper);
            if kind == Kind::DateEdit {
                picker.setDatePickerElements(NSDatePickerElementFlags::YearMonthDay);
                if title == "none" {
                    // The none option: no value at all (walk's
                    // GDT_NONE).
                    unsafe { picker.setObjectValue(None) };
                } else {
                    let today = nsdate(local_today(), jiff::civil::Time::default())?;
                    picker.setDateValue(&today);
                }
            } else {
                picker.setDatePickerElements(NSDatePickerElementFlags::HourMinute);
                // Deterministic start: midnight, as the other
                // two backends give (NSDatePicker would keep
                // "now").
                let start = nsdate(local_today(), jiff::civil::Time::default())?;
                picker.setDateValue(&start);
            }
            let target = ClickTarget::new(id, mtm);
            unsafe {
                picker.setTarget(Some(&target));
                picker.setAction(Some(objc2::sel!(xuiDateChanged:)));
            }
            Native::DatePicker { picker, target }
        }
        _ => {
            return Err(Error::Unsupported(
                "this widget is not implemented on macOS yet",
            ))
        }
    };

    if let Some(parent_id) = parent {
        let parent_native = widget(parent_id)?;
        let container = container_view(&parent_native)?;
        let view = native
            .view()
            .ok_or_else(|| Error::Invalid("child without a view".into()))?;
        container.addSubview(view);
    }

    WIDGETS.with(|widgets| {
        widgets.borrow_mut().insert(id, Rc::new(native));
    });
    Ok(id)
}

pub(crate) fn destroy(id: NativeId) {
    // try_with: a Core can drop during thread-local teardown (menu
    // action closures keep widget handles alive until their own
    // thread locals die).
    let Some(native) = WIDGETS
        .try_with(|widgets| widgets.borrow_mut().remove(&id))
        .unwrap_or(None)
    else {
        return;
    };
    match &*native {
        Native::Window { window, .. } => window.close(),
        other => {
            if let Some(view) = other.view() {
                view.removeFromSuperview();
            }
        }
    }
}

pub(crate) fn show(id: NativeId, visible: bool) {
    let Ok(native) = widget(id) else {
        return;
    };
    match &*native {
        Native::Window { window, .. } => {
            if visible {
                window.makeKeyAndOrderFront(None);
            } else {
                window.orderOut(None);
            }
        }
        other => {
            if let Some(view) = other.view() {
                view.setHidden(!visible);
            }
        }
    }
}

pub(crate) fn set_enabled(id: NativeId, enabled: bool) {
    let Ok(native) = widget(id) else {
        return;
    };
    // Containers have no enabled state of their own; the portable
    // layer recurses over the children, as on Windows.
    match &*native {
        Native::Label(label) => label.setEnabled(enabled),
        Native::Button { button, .. } => button.setEnabled(enabled),
        _ => {}
    }
}

pub(crate) fn set_text(id: NativeId, text: &str) -> Result<()> {
    // macOS has no accelerator marks: strip them for display.
    let text = without_accelerators(text);
    let native = widget(id)?;
    match &*native {
        Native::Label(label) => label.setStringValue(&nsstring(&text)),
        Native::Button { button, .. } => button.setTitle(&nsstring(&text)),
        Native::Window { window, .. } => window.setTitle(&nsstring(&text)),
        Native::View(_) => return Err(Error::Unsupported("set_text on a view")),
        Native::DatePicker { .. } => {
            return Err(Error::Unsupported("set_text on a date picker"))
        }
    }
    Ok(())
}

pub(crate) fn set_title(id: NativeId, title: &str) -> Result<()> {
    let title = without_accelerators(title);
    let native = widget(id)?;
    match &*native {
        Native::Window { window, .. } => window.setTitle(&nsstring(&title)),
        _ => return Err(Error::Unsupported("set_title on a non-window")),
    }
    Ok(())
}

pub(crate) fn get_text(id: NativeId) -> String {
    let Ok(native) = widget(id) else {
        return String::new();
    };
    match &*native {
        Native::Label(label) => label.stringValue().to_string(),
        Native::Button { button, .. } => button.title().to_string(),
        Native::Window { window, .. } => window.title().to_string(),
        Native::View(_) | Native::DatePicker { .. } => String::new(),
    }
}

pub(crate) fn set_bounds(id: NativeId, bounds: Rectangle) {
    let Ok(native) = widget(id) else {
        return;
    };
    let Some(view) = native.view() else {
        return;
    };
    // AppKit's origin is bottom-left; walk's (and our bounds) are
    // top-left relative to the parent.
    let parent_height = unsafe { view.superview() }
        .map(|parent| parent.frame().size.height)
        .unwrap_or(0.0);
    let frame = NSRect {
        origin: NSPoint {
            x: bounds.x as f64,
            y: parent_height - f64::from(bounds.y) - f64::from(bounds.height),
        },
        size: NSSize {
            width: bounds.width as f64,
            height: bounds.height as f64,
        },
    };
    view.setFrame(frame);
}

pub(crate) fn set_size_pixels(id: NativeId, size: Size) {
    let Ok(native) = widget(id) else {
        return;
    };
    match &*native {
        Native::Window { window, .. } => window.setContentSize(NSSize {
            width: size.width as f64,
            height: size.height as f64,
        }),
        other => {
            if let Some(view) = other.view() {
                let mut frame = view.frame();
                frame.size.width = size.width as f64;
                frame.size.height = size.height as f64;
                view.setFrame(frame);
            }
        }
    }
}

pub(crate) fn client_size(id: NativeId) -> Size {
    let Ok(native) = widget(id) else {
        return Size::default();
    };
    let size = match &*native {
        Native::Window { window, .. } => window
            .contentView()
            .map(|view| view.frame().size)
            .unwrap_or(NSSize {
                width: 0.0,
                height: 0.0,
            }),
        other => other
            .view()
            .map(|view| view.frame().size)
            .unwrap_or(NSSize {
                width: 0.0,
                height: 0.0,
            }),
    };
    Size::new(size.width as i32, size.height as i32)
}

pub(crate) fn dpi(_id: NativeId) -> u32 {
    // Logical points; the system handles Retina scaling, so pixels
    // are 1/96 inch units here, as on Linux.
    96
}

/// AppKit decides the window frame itself, so the content size is
/// the best a window can ask for (see `set_size_pixels`).
pub(crate) fn outer_size_from_client(_id: NativeId, client: Size) -> Size {
    client
}

pub(crate) fn measure(core: &Core) -> Measure {
    // An ImageView never exists on macOS (its construction is
    // gated), but the shared measurement compiles on every target —
    // this arm keeps it honest.
    if core.kind == Kind::ImageView {
        return crate::widgets::imageview_measure(core, dpi(core.id));
    }
    let Ok(native) = widget(core.id) else {
        return Measure::default();
    };
    let fitting = match &*native {
        Native::Label(label) => label.sizeThatFits(NSSize {
            width: 10000.0,
            height: 10000.0,
        }),
        Native::Button { button, .. } => button.sizeThatFits(NSSize {
            width: 10000.0,
            height: 10000.0,
        }),
        _ => return Measure::default(),
    };
    let ideal = Size::new(fitting.width as i32, fitting.height as i32);
    Measure { min: ideal, ideal }
}

/// The layout inset of a group box (walk's `compositePos`). Group
/// boxes are gated on macOS, so this is always zero there; every
/// other widget has a zero inset anyway.
pub(crate) fn layout_inset(_id: NativeId) -> Margins {
    Margins::default()
}

pub(crate) fn run_message_loop() -> Result<i32> {
    if let Some(code) = EXIT_REQUESTED.with(|exit| exit.take()) {
        // An exit was requested before the loop started.
        return Ok(code);
    }

    let app = application()?;
    app.run();
    Ok(EXIT_REQUESTED.with(|exit| exit.take()).unwrap_or(0))
}

pub(crate) fn post_quit(exit_code: i32) {
    EXIT_REQUESTED.with(|exit| exit.set(Some(exit_code)));
    if let Ok(app) = application() {
        app.stop(None);
        // `stop` alone leaves NSApplication blocked in nextEvent:
        // post a dummy event so there is something to process — the
        // standard AppKit shutdown pattern — and wake the run loop
        // as well.
        if let Some(event) = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::ApplicationDefined,
            NSPoint { x: 0.0, y: 0.0 },
            NSEventModifierFlags::empty(),
            0.0,
            0,
            None,
            0,
            0,
            0,
        ) {
            app.postEvent_atStart(&event, true);
        }
        if let Some(run_loop) = CFRunLoop::main() {
            run_loop.wake_up();
        }
    }
}

pub(crate) fn set_active_form(_id: NativeId) {
    // Focus handling is AppKit's; there is no IsDialogMessage
    // equivalent to track the active form for.
}

pub(crate) fn focus_first_tabstop(id: NativeId) {
    let Ok(native) = widget(id) else {
        return;
    };
    if let Native::Window { window, .. } = &*native
        && let Some(content) = window.contentView()
    {
        let _ = window.makeFirstResponder(Some(&content));
    }
}

// ---------------------------------------------------------------------------
// The widgets that use these are gated out on macOS for now (see the
// module docs), so these are stubs that keep the interface complete.
// ---------------------------------------------------------------------------

pub(crate) fn checked(_id: NativeId) -> bool {
    false
}

pub(crate) fn set_checked(id: NativeId, _value: bool) {
    // Check boxes are gated on macOS for now, so this only exists
    // to keep the interface's "publishes exactly once" contract
    // visible; no native state is involved.
    if let Some(core) = lookup(id) {
        core.raise_checked_changed();
    }
}

pub(crate) fn set_read_only(_id: NativeId, _read_only: bool) -> Result<()> {
    Err(Error::Unsupported("not implemented on macOS yet"))
}

pub(crate) fn read_only(_id: NativeId) -> bool {
    false
}

pub(crate) fn set_password(_id: NativeId, _password: bool) -> Result<()> {
    Err(Error::Unsupported("not implemented on macOS yet"))
}

pub(crate) fn password(_id: NativeId) -> bool {
    false
}

pub(crate) fn set_indeterminate(_id: NativeId, _indeterminate: bool) -> Result<()> {
    Err(Error::Unsupported("not implemented on macOS yet"))
}

pub(crate) fn indeterminate(_id: NativeId) -> bool {
    false
}

pub(crate) fn invalidate(_id: NativeId) {
    // CustomWidget construction returns Unsupported on macOS, so
    // there is nothing to repaint yet.
}

pub(crate) fn height_for_width(_id: NativeId, _width: i32) -> i32 {
    // TextEdit construction returns Unsupported on macOS, so no
    // layout ever asks a text edit for its height.
    0
}

// The canvas primitives complete the seam; a paint callback never
// runs on macOS (CustomWidget and ImageView are gated), so these
// are never reached.

/// Wakes the UI thread to drain posted text. TextEdit is gated on
/// macOS, so nothing ever queues text there — the wakeup drains
/// directly to complete the seam (the queue is always empty).
/// One non-blocking slice of the AppKit run loop (see
/// `Application::pump_events`).
/// The root directory — Unix has the one (walk's `DriveNames`
/// returns the drives on Windows).
pub(crate) fn drive_names() -> Vec<String> {
    vec!["/".to_string()]
}

pub(crate) fn pump_events() {
    let mode = NSString::from_str("kCFRunLoopDefaultMode");
    let until = NSDate::dateWithTimeIntervalSinceNow(0.0);
    let _ = NSRunLoop::currentRunLoop().runMode_beforeDate(&mode, &until);
}

/// The window with this id is gone: this backend keeps no extra
/// id-keyed maps beyond the portable ones (REVIEW: removal
/// paths), so there is nothing to drop here.
pub(crate) fn forget_native_window(_id: NativeId) {}

/// The window with this id is gone: this backend keeps no
/// browser engine (REVIEW: removal paths).
pub(crate) fn forget_webview(_id: NativeId) {}

/// The browser entry point: WKWebView is a documented slot for
/// later — for now the feature builds everywhere and the
/// constructor reports Unsupported here (multiplatform.md's
/// WebView question answered like MDI: not available).
/// Cfg'd for the build, present in the source: apidump reads
/// files, so the gating row still appears.
#[cfg(feature = "webview")]
pub(crate) fn webview_create(_host: NativeId) -> Result<()> {
    Err(Error::Unsupported("WebView"))
}

#[cfg(feature = "webview")]
pub(crate) fn webview_navigate(_id: NativeId, _uri: &str) -> Result<()> {
    Err(Error::Unsupported("WebView"))
}

#[cfg(feature = "webview")]
pub(crate) fn webview_load_html(_id: NativeId, _html: &str) -> Result<()> {
    Err(Error::Unsupported("WebView"))
}

pub(crate) fn post_wake(id: NativeId, generation: u32) {
    // The macOS backend has no cross-thread post (AppKit runs on
    // the main thread), so the wake drains in place — still
    // generation-checked: a poke for a destroyed widget whose id
    // was reused must not drain the new one.
    if lookup(id).is_some_and(|core| core.generation == generation) {
        crate::widgets::drain_posted_text(id, generation);
        crate::progressindicator::drain(id);
        crate::application::drain_synchronized(id);
    }
}

pub(crate) fn canvas_fill_rect(_canvas: NativeId, _rect: Rectangle, _color: Color) {}

pub(crate) fn canvas_stroke_rect(_canvas: NativeId, _rect: Rectangle, _color: Color) {}

pub(crate) fn canvas_draw_image(
    _canvas: NativeId,
    _image: &image::RgbaImage,
    _bounds: Rectangle,
) {
}

pub(crate) fn bitmap_create(
    _size: Size,
    _pixels: Option<&image::RgbaImage>,
) -> Result<NativeId> {
    // Offscreen bitmaps are gated with CustomWidget on macOS.
    Err(Error::Unsupported("bitmap_create"))
}

pub(crate) fn bitmap_destroy(_id: NativeId) {}

pub(crate) fn canvas_from_bitmap(_bitmap: NativeId) -> NativeId {
    0
}

pub(crate) fn canvas_draw_bitmap(_canvas: NativeId, _bitmap: NativeId, _at: Point) {}

pub(crate) fn canvas_fill_rect_pattern(
    _canvas: NativeId,
    _bitmap: NativeId,
    _rect: Rectangle,
) {
}

pub(crate) fn canvas_fill_ellipse(
    _canvas: NativeId,
    _rect: Rectangle,
    _color: Color,
    _hatched: bool,
) {
}

pub(crate) fn canvas_draw_line_styled(
    _canvas: NativeId,
    _from: Point,
    _to: Point,
    _color: Color,
    _width: i32,
    _dash: crate::LineDash,
) {
}

pub(crate) fn canvas_draw_polyline(
    _canvas: NativeId,
    _points: &[Point],
    _color: Color,
    _width: i32,
    _dash: crate::LineDash,
) {
}

pub(crate) fn canvas_draw_text_styled(
    _canvas: NativeId,
    _rect: Rectangle,
    _text: &str,
    _font: Option<&crate::Font>,
    _color: Color,
    _alignment: Alignment2D,
    _word_break: bool,
) {
}

pub(crate) fn canvas_draw_line(
    _canvas: NativeId,
    _from: Point,
    _to: Point,
    _color: Color,
) {
}

pub(crate) fn canvas_draw_text(
    _canvas: NativeId,
    _rect: Rectangle,
    _text: &str,
    _color: Color,
    _alignment: Alignment2D,
) {
}

pub(crate) fn msg_box(
    _owner: Option<NativeId>,
    _title: &str,
    _message: &str,
    _style: u32,
) -> Result<i32> {
    // Dialogs are not ported on macOS yet; the dialog gate.
    Err(Error::Unsupported("msg_box"))
}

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
    Err(Error::Unsupported("GlobalHotkey"))
}

pub(crate) fn unregister_hotkey(_window: NativeId, _id: u32) {}

pub(crate) fn set_owner(_id: NativeId, _owner: Option<NativeId>) -> Result<()> {
    Err(Error::Unsupported("set_owner"))
}

pub(crate) fn shell_open(_owner: Option<NativeId>, _target: &std::ffi::OsStr) -> Result<()> {
    Err(Error::Unsupported("shell_open"))
}

pub(crate) fn move_to_recycle_bin(
    _owner: Option<NativeId>,
    _paths: &[std::path::PathBuf],
) -> Result<()> {
    Err(Error::Unsupported("move_to_recycle_bin"))
}

pub(crate) fn show_file_dialog(
    _owner: Option<NativeId>,
    _kind: crate::dialog::FileDialogKind,
    _spec: &crate::dialog::FileDialogSpec<'_>,
) -> Result<(Vec<std::path::PathBuf>, i32)> {
    Err(Error::Unsupported("show_file_dialog"))
}

/// The parts of a status bar. StatusBar is gated on macOS, so
/// nothing applies there; the entry completes the seam (the live
/// backends read the specs' fields).
/// macOS window geometry is not persisted in v1 (the AppKit frame
/// API is not wired into the hooks yet); the frame reports none
/// and restores no-op, which the hooks skip.
pub(crate) fn window_frame(_id: NativeId) -> Option<crate::geometry::Rectangle> {
    None
}

pub(crate) fn set_window_outer_size(_id: NativeId, _size: crate::geometry::Size) {}

pub(crate) fn set_window_position(_id: NativeId, _point: crate::geometry::Point) {}

#[allow(dead_code)]
pub(crate) fn table_live_state(_id: NativeId, _count: usize) -> Vec<(usize, i32)> {
    Vec::new()
}

#[allow(dead_code)]
pub(crate) fn table_apply_order(_id: NativeId, _order: &[usize]) -> Result<()> {
    Err(Error::Unsupported("table_apply_order"))
}

/// TableView is gated with the other widgets on macOS.
pub(crate) fn table_set_content(_id: NativeId, _spec: &crate::sys::TableContentSpec) -> Result<()> {
    Err(Error::Unsupported("table_set_content"))
}

pub(crate) fn table_selected(_id: NativeId) -> Vec<usize> {
    // TableView construction fails first; the getter exists so
    // the portable API completes the seam.
    Vec::new()
}

pub(crate) fn table_set_selection(_id: NativeId, _indexes: &[usize]) -> Result<()> {
    Err(Error::Unsupported("table_set_selection"))
}

/// Tab widgets are gated with the other containers on macOS.
pub(crate) fn tabwidget_add(_tab: NativeId, _page: NativeId, _title: &str) -> Result<()> {
    Err(Error::Unsupported("tabwidget_add"))
}

pub(crate) fn tabwidget_select(
    _tab: NativeId,
    _index: usize,
    _pages: &[NativeId],
) -> Result<()> {
    Err(Error::Unsupported("tabwidget_select"))
}

pub(crate) fn tabwidget_show_pages(_pages: &[NativeId], _current: usize) {}

/// Toolbars are gated with the other widgets on macOS.
pub(crate) fn toolbar_set_items(_id: NativeId, _items: &[crate::menu::MenuNode]) -> Result<()> {
    Err(Error::Unsupported("toolbar_set_items"))
}

/// NumberEdit is gated with the other fields on macOS.
pub(crate) fn number_set_value(_id: NativeId, _value: f64) -> Result<()> {
    Err(Error::Unsupported("number_set_value"))
}

pub(crate) fn number_set_range(_id: NativeId, _min: f64, _max: f64) -> Result<()> {
    Err(Error::Unsupported("number_set_range"))
}

pub(crate) fn number_set_increment(_id: NativeId, _increment: f64) -> Result<()> {
    Err(Error::Unsupported("number_set_increment"))
}

/// Drag and drop onto windows is not ported on macOS yet (AppKit's
/// dragging API differs); forms simply accept nothing, so the
/// `DropFiles` event never fires there.
pub(crate) fn enable_drops(_id: NativeId) {}

/// macOS windows show the application icon (set in the app bundle,
/// not per window) — no per-window icon API to mirror.
pub(crate) fn window_set_icon(_window: NativeId, _pixels: &image::RgbaImage) {}

pub(crate) fn statusbar_set_items(
    _id: NativeId,
    items: &[crate::sys::StatusItemSpec],
) -> Result<()> {
    let _ = items.len();
    Err(Error::Unsupported("statusbar_set_items"))
}

pub(crate) fn set_menu(_id: NativeId, _nodes: &[crate::menu::MenuNode]) -> Result<()> {
    // Menus are not ported on macOS yet; the menu gate.
    Err(Error::Unsupported("set_menu"))
}

pub(crate) fn list_set_items(_id: NativeId, _items: &[String]) {
    // ListBox is gated on macOS; never reached.
}

pub(crate) fn list_items(_id: NativeId) -> Vec<String> {
    Vec::new()
}

pub(crate) fn list_current_index(_id: NativeId) -> i32 {
    -1
}

pub(crate) fn list_set_current_index(_id: NativeId, _index: i32) {}

pub(crate) fn combo_set_items(_id: NativeId, _items: &[String]) {
    // ComboBox is gated on macOS; never reached.
}

pub(crate) fn combo_items(_id: NativeId) -> Vec<String> {
    Vec::new()
}

pub(crate) fn combo_item_count(_id: NativeId) -> usize {
    0
}

pub(crate) fn combo_item_text(_id: NativeId, _index: usize) -> String {
    String::new()
}

pub(crate) fn combo_current_index(_id: NativeId) -> i32 {
    -1
}

pub(crate) fn combo_set_current_index(_id: NativeId, _index: i32) {}

pub(crate) fn start_timer(
    _window: NativeId,
    _generation: u32,
    _timer: crate::timer::TimerId,
    _milliseconds: u32,
) -> Result<()> {
    // Timers are not ported on macOS yet; the gate.
    Err(Error::Unsupported("MainWindow::start_timer"))
}

pub(crate) fn stop_timer(_window: NativeId, _timer: crate::timer::TimerId) {}

pub(crate) fn set_accessible_name(_id: NativeId, _name: &str) -> Result<()> {
    // Accessibility is not ported on macOS yet; the gate.
    Err(Error::Unsupported("set_accessible_name"))
}

pub(crate) fn set_accessible_role(_id: NativeId, _role: AccRole) -> Result<()> {
    Err(Error::Unsupported("set_accessible_role"))
}

pub(crate) fn set_accessible_state(_id: NativeId, _state: AccState) -> Result<()> {
    Err(Error::Unsupported("set_accessible_state"))
}

pub(crate) fn radio_group(_id: NativeId, _previous: Option<NativeId>) {
    // Radio buttons are gated on macOS; this runs only for widgets
    // that exist there.
}

pub(crate) fn set_tab_stop(_id: NativeId, _enabled: bool) {
    // See radio_group: no radio buttons on macOS yet.
}

pub(crate) fn set_range(_id: NativeId, _min: i32, _max: i32) {}

pub(crate) fn range(_id: NativeId) -> (i32, i32) {
    (0, 0)
}

pub(crate) fn set_value(_id: NativeId, _value: i32) {}

pub(crate) fn value(_id: NativeId) -> i32 {
    0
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
// Dialog (walk's Dialog.Run): AppKit's runModalForWindow would be
// the full modal; v1 waits in run-loop slices until the dialog's
// window is gone (documented — same observable behavior for the
// example: run blocks, then the result is read).
// ---------------------------------------------------------------------------

pub(crate) fn run_modal_loop(dialog: NativeId, owner: Option<NativeId>) -> Result<i32> {
    let _ = owner;
    while WIDGETS.with(|widgets| widgets.borrow().contains_key(&dialog)) {
        // A slice of the main run loop so the dialog's events
        // (including its close) are processed.
        let mode = NSString::from_str("kCFRunLoopDefaultMode");
        let until = NSDate::dateWithTimeIntervalSinceNow(0.05);
        let _ =
            NSRunLoop::currentRunLoop().runMode_beforeDate(&mode, &until);
    }
    Ok(0)
}

/// The default-button style has no macOS equivalent (Enter in a
/// dialog activates the default button through AppKit's default
/// button cell — not staged yet).
pub(crate) fn set_button_default(_id: NativeId, _default: bool) -> Result<()> {
    Ok(())
}

/// macOS has no dialog command dispatch yet; Escape is handled by
/// AppKit's key equivalents.
pub(crate) fn dialog_set_cancel(_dialog: NativeId, _button: Option<NativeId>) {}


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
// Backgrounds: AppKit has no widget background paint for this —
// documented no-op (walk's gradient code is Windows-only too).
// ---------------------------------------------------------------------------

pub(crate) fn set_background_image(_id: NativeId, _image: Option<&image::RgbaImage>) {}

// ---------------------------------------------------------------------------
// TreeView is gated with the other model widgets on macOS.
// ---------------------------------------------------------------------------

pub(crate) fn tree_set_model(
    _id: NativeId,
    _model: Option<&Rc<dyn crate::treeview::TreeModel>>,
) -> Result<()> {
    Err(Error::Unsupported("tree_set_model"))
}

pub(crate) fn tree_current_item(_id: NativeId) -> Option<Rc<dyn crate::treeview::TreeItem>> {
    // Construction fails first; the getter exists so the
    // portable API completes the seam.
    None
}

pub(crate) fn tree_select_item(
    _id: NativeId,
    _item: &Rc<dyn crate::treeview::TreeItem>,
) -> Result<()> {
    Err(Error::Unsupported("tree_select_item"))
}

pub(crate) fn tree_ensure_visible(
    _id: NativeId,
    _item: &Rc<dyn crate::treeview::TreeItem>,
) -> Result<()> {
    Err(Error::Unsupported("tree_ensure_visible"))
}

pub(crate) fn tree_expanded(_id: NativeId, _item: &Rc<dyn crate::treeview::TreeItem>) -> bool {
    false
}

pub(crate) fn tree_set_expanded(
    _id: NativeId,
    _item: &Rc<dyn crate::treeview::TreeItem>,
    _expanded: bool,
) -> Result<()> {
    Err(Error::Unsupported("tree_set_expanded"))
}


// ---------------------------------------------------------------------------
// ListBox is gated with the other widgets on macOS; the getters
// exist so the portable API completes the seam (the table_* and
// list_* stubs above behave the same way).
// ---------------------------------------------------------------------------

/// Window classes are a Windows concept — no-op here.
pub(crate) fn register_window_class(_name: &str) -> Result<()> {
    Ok(())
}

// MDI is Windows-only (see the Linux stubs' note).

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

/// Creates with the given class — ignored on macOS (a plain
/// view, see `Kind::External`).
pub(crate) fn create_with_class(kind: Kind, parent: NativeId, _class: &str) -> Result<NativeId> {
    create_widget(kind, Some(parent), "", Orientation::Horizontal)
}

pub(crate) fn measure_text(_core: &Core, _text: &str, _max_width: i32, _word_break: bool) -> Size {
    Size::default()
}

pub(crate) fn list_item_count(_id: NativeId) -> usize {
    0
}

pub(crate) fn list_item_text(_id: NativeId, _index: usize) -> String {
    String::new()
}

pub(crate) fn list_append_item(_id: NativeId, _text: &str) {}

pub(crate) fn list_item_visible(_id: NativeId, _index: usize) -> bool {
    false
}

pub(crate) fn list_ensure_visible(_id: NativeId, _index: usize) {}

pub(crate) fn list_set_owner_draw(_id: NativeId, _on: bool) -> Result<()> {
    Ok(())
}

pub(crate) fn list_set_item_height(_id: NativeId, _index: usize, _height: i32) {}

// ---- DateEdit/TimeEdit: NSDatePicker ----

/// The picker behind a date/time widget id.
fn date_picker(id: NativeId) -> Result<Retained<NSDatePicker>> {
    match &*widget(id)? {
        Native::DatePicker { picker, .. } => Ok(picker.clone()),
        _ => Err(Error::Invalid("not a date edit".into())),
    }
}

/// The local calendar date every new edit starts on (the other
/// backends read the same value from their controls).
fn local_today() -> jiff::civil::Date {
    jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .date()
}

/// A jiff date and time of day as an NSDate in the local zone
/// (whole seconds — the picker never displays more).
fn nsdate(date: jiff::civil::Date, time: jiff::civil::Time) -> Result<Retained<NSDate>> {
    let dt = jiff::civil::DateTime::new(
        date.year(),
        date.month(),
        date.day(),
        time.hour(),
        time.minute(),
        time.second(),
        time.subsec_nanosecond(),
    )
    .map_err(|e| Error::Platform(format!("date and time: {e}")))?;
    let zdt = dt
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .map_err(|e| Error::Platform(format!("local zone: {e}")))?;
    Ok(NSDate::dateWithTimeIntervalSince1970(
        zdt.timestamp().as_second() as f64,
    ))
}

/// An NSDate as the local calendar date and time of day.
fn jiff_of(ns: &NSDate) -> Result<(jiff::civil::Date, jiff::civil::Time)> {
    let ts = jiff::Timestamp::from_second(ns.timeIntervalSince1970() as i64)
        .map_err(|e| Error::Platform(format!("timestamp: {e}")))?;
    let dt = ts.to_zoned_datetime(jiff::tz::TimeZone::system()).datetime();
    Ok((dt.date(), dt.time()))
}

/// The control's date: `None` while it holds no value (the
/// none option).
pub(crate) fn date_edit_date(id: NativeId) -> Result<Option<jiff::civil::Date>> {
    let picker = date_picker(id)?;
    if picker.objectValue().is_none() {
        return Ok(None);
    }
    let (date, _) = jiff_of(&picker.dateValue())?;
    Ok(Some(date))
}

pub(crate) fn date_edit_set_date(id: NativeId, date: jiff::civil::Date) -> Result<()> {
    let picker = date_picker(id)?;
    let ns = nsdate(date, jiff::civil::Time::default())?;
    picker.setDateValue(&ns);
    Ok(())
}

pub(crate) fn date_edit_clear(id: NativeId) -> Result<()> {
    let picker = date_picker(id)?;
    unsafe { picker.setObjectValue(None) };
    Ok(())
}

pub(crate) fn date_edit_set_range(
    id: NativeId,
    min: Option<jiff::civil::Date>,
    max: Option<jiff::civil::Date>,
) -> Result<()> {
    let picker = date_picker(id)?;
    // The bounds are dates: the minimum starts its day, the
    // maximum ends its, so the whole day stays pickable.
    match min {
        Some(min) => {
            let ns = nsdate(min, jiff::civil::Time::default())?;
            picker.setMinDate(Some(&ns));
        }
        None => picker.setMinDate(None),
    }
    let end_of_day = jiff::civil::Time::new(23, 59, 59, 0).expect("a valid time");
    match max {
        Some(max) => {
            let ns = nsdate(max, end_of_day)?;
            picker.setMaxDate(Some(&ns));
        }
        None => picker.setMaxDate(None),
    }
    Ok(())
}

pub(crate) fn time_edit_time(id: NativeId) -> Result<jiff::civil::Time> {
    let picker = date_picker(id)?;
    let (_, time) = jiff_of(&picker.dateValue())?;
    Ok(time)
}

pub(crate) fn time_edit_set_time(id: NativeId, time: jiff::civil::Time) -> Result<()> {
    let picker = date_picker(id)?;
    let ns = nsdate(local_today(), time)?;
    picker.setDateValue(&ns);
    Ok(())
}

pub(crate) fn time_edit_set_show_seconds(id: NativeId, show: bool) -> Result<()> {
    let picker = date_picker(id)?;
    picker.setDatePickerElements(if show {
        NSDatePickerElementFlags::HourMinuteSecond
    } else {
        NSDatePickerElementFlags::HourMinute
    });
    Ok(())
}
