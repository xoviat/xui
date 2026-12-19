//! NotifyIcon — an icon in the taskbar notification area, port of
//! walk's `notifyicon.go`.
//!
//! walk's tray is a Windows feature (its source is `//go:build
//! windows`); GTK4 removed the tray icon API and macOS has no
//! public tray either, so the backend calls here are documented
//! no-ops there: the object exists, the shell calls do nothing,
//! and the events never fire.
//!
//! The tray callback arrives as a registered message on the owner
//! window (walk's `notifyIconMessageId`); the Windows backend
//! routes it to [`tray_callback`] below, which publishes the
//! portable events — the same publish-then-read shape the payload
//! events use elsewhere in xui.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::core::{Core, Widget};
use crate::error::{Error, Result};
use crate::event::{Event, PayloadEvent};
use crate::icon::Icon;
use crate::menu::Menu;
use crate::sys::{self, NativeId};
use crate::widgets::MainWindow;

/// Which button a tray mouse event refers to (walk's `MouseButton`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
}

/// The flavour of a balloon notification (walk's `ShowMessage`,
/// `ShowInfo`, `ShowWarning`, `ShowError` and `ShowCustom`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BalloonKind {
    None,
    Info,
    Warning,
    Error,
    /// A custom icon in the balloon — [`NotifyIcon::show_custom`]
    /// supplies it alongside the text.
    Custom,
}

// walk's tray callback values (Windows messages and NIN_* codes).
// Only the Windows backend routes them — and the unit tests drive
// the same dispatch everywhere — so the whole path below is
// compiled for Windows and tests only.
#[cfg(any(target_os = "windows", test))]
const WM_CONTEXTMENU: u32 = 0x007B;
#[cfg(any(target_os = "windows", test))]
const WM_LBUTTONDOWN: u32 = 0x0201;
#[cfg(any(target_os = "windows", test))]
const WM_LBUTTONUP: u32 = 0x0202;
#[cfg(any(target_os = "windows", test))]
const WM_LBUTTONDBLCLK: u32 = 0x0203;
#[cfg(any(target_os = "windows", test))]
const WM_RBUTTONDOWN: u32 = 0x0204;
#[cfg(any(target_os = "windows", test))]
const WM_RBUTTONUP: u32 = 0x0205;
#[cfg(any(target_os = "windows", test))]
const WM_RBUTTONDBLCLK: u32 = 0x0206;
#[cfg(any(target_os = "windows", test))]
const NIN_SELECT: u32 = 0x0400;
#[cfg(any(target_os = "windows", test))]
const NIN_KEYSELECT: u32 = 0x0401;
#[cfg(any(target_os = "windows", test))]
const NIN_BALLOONUSERCLICK: u32 = 0x0405;

pub(crate) struct NotifyIconInner {
    window: Rc<Core>,
    icon: RefCell<Option<Icon>>,
    tool_tip: RefCell<String>,
    visible: Cell<bool>,
    disposed: Cell<bool>,
    context_menu: RefCell<Menu>,
    activated: Event,
    message_clicked: Event,
    mouse_down: PayloadEvent<(i32, i32, MouseButton)>,
    mouse_up: PayloadEvent<(i32, i32, MouseButton)>,
    mouse_double_click: PayloadEvent<(i32, i32, MouseButton)>,
}

thread_local! {
    /// One tray icon per owner window (walk stores a single
    /// `*NotifyIcon` per form's message data); the Windows
    /// backend looks the live icon up here on each callback.
    static TRAY: RefCell<HashMap<NativeId, Rc<NotifyIconInner>>> =
        RefCell::new(HashMap::new());
}

/// A weak handle to a [`NotifyIcon`], for use in that icon's own
/// handlers: the events live inside the icon, so a handler holding
/// a strong handle would create an `Rc` cycle (the same rule the
/// widget docs describe — capture [`Weak`] there too).
///
/// [`Weak`]: std::rc::Weak
#[derive(Clone)]
pub struct NotifyIconWeak {
    inner: Weak<NotifyIconInner>,
}

impl NotifyIconWeak {
    /// Re-upgrades to a strong handle while at least one
    /// [`NotifyIcon`] value for it is alive. Returns `None` once
    /// the last one is dropped (dispose stops the icon talking to
    /// the shell; the value itself is what keeps it in memory).
    pub fn upgrade(&self) -> Option<NotifyIcon> {
        self.inner.upgrade().map(|inner| NotifyIcon { inner })
    }
}

/// An icon in the taskbar notification area (walk's `NotifyIcon`).
///
/// Created hidden; `set_visible(true)` shows it. Not a [`Widget`]
/// — walk's tray icon is a standalone object owned by a form, and
/// this mirrors that: it holds no native child window of its own.
///
/// [`Widget`]: crate::Widget
#[derive(Clone)]
pub struct NotifyIcon {
    inner: Rc<NotifyIconInner>,
}

impl NotifyIcon {
    /// Creates a tray icon owned by `window` and adds it to the
    /// notification area, hidden (walk's `NewNotifyIcon`).
    ///
    /// One tray icon per window: a second `new` for the same
    /// window fails, as walk's single-slot message data implies.
    /// The icon lives until [`dispose`](Self::dispose) or the
    /// window is destroyed (the shell drops icons whose owner
    /// window goes away).
    pub fn new(window: &MainWindow) -> Result<NotifyIcon> {
        let id = window.core().id;
        if TRAY.with(|tray| tray.borrow().contains_key(&id)) {
            return Err(Error::Invalid(
                "this window already has a notify icon".into(),
            ));
        }
        sys::tray_add(id)?;
        let inner = Rc::new(NotifyIconInner {
            window: window.core().clone(),
            icon: RefCell::new(None),
            tool_tip: RefCell::new(String::new()),
            visible: Cell::new(false),
            disposed: Cell::new(false),
            context_menu: RefCell::new(Menu::new()),
            activated: Event::new(),
            message_clicked: Event::new(),
            mouse_down: PayloadEvent::new(),
            mouse_up: PayloadEvent::new(),
            mouse_double_click: PayloadEvent::new(),
        });
        TRAY.with(|tray| tray.borrow_mut().insert(id, inner.clone()));
        Ok(NotifyIcon { inner })
    }

    /// A weak handle for handlers attached to this icon's events
    /// (see [`NotifyIconWeak`]).
    pub fn downgrade(&self) -> NotifyIconWeak {
        NotifyIconWeak {
            inner: Rc::downgrade(&self.inner),
        }
    }

    /// The icon shown in the notification area (walk's `Icon`).
    pub fn icon(&self) -> Option<Icon> {
        self.inner.icon.borrow().clone()
    }

    /// Sets the icon — `None` clears it (walk's `SetIcon`).
    pub fn set_icon(&self, icon: Option<&Icon>) -> Result<()> {
        let mut slot = self.inner.icon.borrow_mut();
        if slot.as_ref().map(|icon| &icon.pixels) == icon.map(|icon| &icon.pixels) {
            return Ok(());
        }
        sys::tray_set_icon(self.inner.window.id, icon)?;
        *slot = icon.cloned();
        Ok(())
    }

    /// The tool tip text (walk's `ToolTip`).
    pub fn tool_tip(&self) -> String {
        self.inner.tool_tip.borrow().clone()
    }

    /// Sets the tool tip text shown over the icon (walk's
    /// `SetToolTip`).
    pub fn set_tool_tip(&self, tool_tip: &str) -> Result<()> {
        let mut slot = self.inner.tool_tip.borrow_mut();
        if *slot == tool_tip {
            return Ok(());
        }
        sys::tray_set_tool_tip(self.inner.window.id, tool_tip)?;
        *slot = tool_tip.to_string();
        Ok(())
    }

    /// Whether the icon is shown in the notification area (walk's
    /// `Visible`).
    pub fn visible(&self) -> bool {
        self.inner.visible.get()
    }

    /// Shows or hides the icon (walk's `SetVisible`).
    pub fn set_visible(&self, visible: bool) -> Result<()> {
        if self.inner.visible.get() == visible {
            return Ok(());
        }
        sys::tray_set_visible(self.inner.window.id, visible)?;
        self.inner.visible.set(visible);
        Ok(())
    }

    /// A neutral balloon over the icon (walk's `ShowMessage`).
    pub fn show_message(&self, title: &str, info: &str) -> Result<()> {
        self.show(title, info, BalloonKind::None, None)
    }

    /// An info balloon over the icon (walk's `ShowInfo`).
    pub fn show_info(&self, title: &str, info: &str) -> Result<()> {
        self.show(title, info, BalloonKind::Info, None)
    }

    /// A warning balloon over the icon (walk's `ShowWarning`).
    pub fn show_warning(&self, title: &str, info: &str) -> Result<()> {
        self.show(title, info, BalloonKind::Warning, None)
    }

    /// An error balloon over the icon (walk's `ShowError`).
    pub fn show_error(&self, title: &str, info: &str) -> Result<()> {
        self.show(title, info, BalloonKind::Error, None)
    }

    /// A balloon with a custom icon (walk's `ShowCustom`); `None`
    /// falls back to the icon's own (walk's rule).
    pub fn show_custom(&self, title: &str, info: &str, icon: Option<&Icon>) -> Result<()> {
        self.show(title, info, BalloonKind::Custom, icon)
    }

    fn show(
        &self,
        title: &str,
        info: &str,
        kind: BalloonKind,
        icon: Option<&Icon>,
    ) -> Result<()> {
        if self.inner.disposed.get() {
            return Err(Error::Invalid("the notify icon is disposed".into()));
        }
        sys::tray_show_message(self.inner.window.id, title, info, kind, icon)
    }

    /// Sets the menu shown on right-click / the keyboard menu key
    /// (walk's `ContextMenu()` plus adding actions to it — xui's
    /// [`Menu`] is a value, so it is set in one piece).
    pub fn set_context_menu(&self, menu: Menu) {
        *self.inner.context_menu.borrow_mut() = menu;
    }

    /// Published when the icon is selected — left click or the
    /// keyboard (walk's `Activated`; prefer it to the mouse events
    /// so keyboard and screen reader users can trigger the main
    /// action too).
    pub fn activated(&self) -> Event {
        self.inner.activated.clone()
    }

    /// Convenience for [`NotifyIcon::activated`].
    pub fn on_activated<F: Fn() + 'static>(&self, handler: F) {
        self.inner.activated.attach(handler);
    }

    /// Published when the user clicks a balloon (walk's
    /// `MessageClicked`).
    pub fn message_clicked(&self) -> Event {
        self.inner.message_clicked.clone()
    }

    /// Convenience for [`NotifyIcon::message_clicked`].
    pub fn on_message_clicked<F: Fn() + 'static>(&self, handler: F) {
        self.inner.message_clicked.attach(handler);
    }

    /// Published when a mouse button goes down over the icon
    /// (walk's `MouseDown`); the handler receives the cursor
    /// position and button as its payload.
    pub fn mouse_down(&self) -> PayloadEvent<(i32, i32, MouseButton)> {
        self.inner.mouse_down.clone()
    }

    /// Convenience for [`NotifyIcon::mouse_down`].
    pub fn on_mouse_down<F: Fn(&(i32, i32, MouseButton)) + 'static>(&self, handler: F) {
        self.inner.mouse_down.attach(handler);
    }

    /// Published when a mouse button comes up over the icon
    /// (walk's `MouseUp`), with the same payload as
    /// [`mouse_down`](Self::mouse_down).
    pub fn mouse_up(&self) -> PayloadEvent<(i32, i32, MouseButton)> {
        self.inner.mouse_up.clone()
    }

    /// Convenience for [`NotifyIcon::mouse_up`].
    pub fn on_mouse_up<F: Fn(&(i32, i32, MouseButton)) + 'static>(&self, handler: F) {
        self.inner.mouse_up.attach(handler);
    }

    /// Published when a mouse button is double clicked over the
    /// icon (walk's `MouseDoubleClick`), with the same payload as
    /// [`mouse_down`](Self::mouse_down).
    pub fn mouse_double_click(&self) -> PayloadEvent<(i32, i32, MouseButton)> {
        self.inner.mouse_double_click.clone()
    }

    /// Convenience for [`NotifyIcon::mouse_double_click`].
    pub fn on_mouse_double_click<F: Fn(&(i32, i32, MouseButton)) + 'static>(&self, handler: F) {
        self.inner.mouse_double_click.attach(handler);
    }

    /// Removes the icon from the notification area (walk's
    /// `Dispose`). Idempotent; the owner window's destruction
    /// removes the icon anyway, so an explicit call is only
    /// needed to unhook early.
    pub fn dispose(&self) -> Result<()> {
        if self.inner.disposed.get() {
            return Ok(());
        }
        self.inner.disposed.set(true);
        TRAY.with(|tray| tray.borrow_mut().remove(&self.inner.window.id));
        sys::tray_delete(self.inner.window.id)
    }
}

/// The Windows backend's tray callback (walk's
/// `notifyIconWndProc`): publish what the shell reports. Called
/// with the callback message's `lParam`; a no-op if this window
/// has no live tray icon. Windows routes it; the unit tests drive
/// it on every platform.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn tray_callback(window_id: NativeId, lparam: u32) {
    let inner = TRAY.with(|tray| tray.borrow().get(&window_id).cloned());
    let Some(inner) = inner else {
        return;
    };
    if inner.disposed.get() {
        return;
    }
    match lparam {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP
        | WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK => {
            let button = if lparam == WM_LBUTTONDOWN
                || lparam == WM_LBUTTONUP
                || lparam == WM_LBUTTONDBLCLK
            {
                MouseButton::Left
            } else {
                MouseButton::Right
            };
            let (x, y) = sys::cursor_position();
            let payload = (x, y, button);
            match lparam {
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => inner.mouse_down.publish(payload),
                WM_LBUTTONUP | WM_RBUTTONUP => inner.mouse_up.publish(payload),
                _ => inner.mouse_double_click.publish(payload),
            }
            // walk shows the context menu on the right-button up.
            if lparam == WM_RBUTTONUP {
                show_context_menu(&inner, false);
            }
        }
        // walk's NOTIFYICON_VERSION behavior: the shell sends
        // WM_CONTEXTMENU when the menu is requested from the
        // keyboard (Shift+F10 or the application key).
        WM_CONTEXTMENU => show_context_menu(&inner, true),
        // NIN_SELECT follows a left click; NIN_KEYSELECT (with
        // NINF_KEY) is Enter or Space after Windows+B.
        NIN_SELECT | NIN_KEYSELECT => inner.activated.publish(),
        NIN_BALLOONUSERCLICK => inner.message_clicked.publish(),
        _ => {}
    }
}

#[cfg(any(target_os = "windows", test))]
fn show_context_menu(inner: &Rc<NotifyIconInner>, _by_keyboard: bool) {
    let menu = inner.context_menu.borrow().clone();
    let nodes = menu.nodes();
    if nodes.is_empty() {
        return;
    }
    // walk opens the menu at the icon when the keyboard asked for
    // it (via Shell_NotifyIconGetRect); v1 opens at the cursor,
    // as walk does for the mouse paths.
    let _ = sys::tray_show_context_menu(inner.window.id, &nodes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Kind;
    use std::cell::Cell;

    /// A registered icon without a shell: the inner state is built
    /// directly and dropped into the tray map, so the dispatch —
    /// the part every platform's tests care about — runs with no
    /// native tray at all.
    fn registered(id: NativeId) -> (Rc<NotifyIconInner>, NotifyIcon) {
        let inner = Rc::new(NotifyIconInner {
            window: Core::new(id, Kind::MainWindow, true),
            icon: RefCell::new(None),
            tool_tip: RefCell::new(String::new()),
            visible: Cell::new(false),
            disposed: Cell::new(false),
            context_menu: RefCell::new(Menu::new()),
            activated: Event::new(),
            message_clicked: Event::new(),
            mouse_down: PayloadEvent::new(),
            mouse_up: PayloadEvent::new(),
            mouse_double_click: PayloadEvent::new(),
        });
        TRAY.with(|tray| tray.borrow_mut().insert(id, inner.clone()));
        let icon = NotifyIcon {
            inner: inner.clone(),
        };
        (inner, icon)
    }

    #[test]
    fn tray_callback_publishes_the_walk_events() {
        const ID: NativeId = 999_001;
        let (inner, icon) = registered(ID);

        let activated = Rc::new(Cell::new(0u32));
        let message_clicked = Rc::new(Cell::new(0u32));
        let mouse_down = Rc::new(Cell::new(0u32));
        let mouse_up = Rc::new(Cell::new(0u32));
        let double_click = Rc::new(Cell::new(0u32));
        let last_payload = Rc::new(std::cell::RefCell::new(None::<(i32, i32, MouseButton)>));
        icon.on_activated({
            let activated = activated.clone();
            move || activated.set(activated.get() + 1)
        });
        icon.on_message_clicked({
            let message_clicked = message_clicked.clone();
            move || message_clicked.set(message_clicked.get() + 1)
        });
        icon.on_mouse_down({
            let mouse_down = mouse_down.clone();
            let last_payload = last_payload.clone();
            move |payload| {
                mouse_down.set(mouse_down.get() + 1);
                *last_payload.borrow_mut() = Some(*payload);
            }
        });
        icon.on_mouse_up({
            let mouse_up = mouse_up.clone();
            move |_| mouse_up.set(mouse_up.get() + 1)
        });
        icon.on_mouse_double_click({
            let double_click = double_click.clone();
            move |_| double_click.set(double_click.get() + 1)
        });

        // Left click and the keyboard selection (walk's
        // NIN_SELECT / NIN_KEYSELECT) both publish activated.
        tray_callback(ID, NIN_SELECT);
        tray_callback(ID, NIN_KEYSELECT);
        assert_eq!(activated.get(), 2, "activated");

        // A balloon click.
        tray_callback(ID, NIN_BALLOONUSERCLICK);
        assert_eq!(message_clicked.get(), 1, "message_clicked");

        // The mouse events carry their payload to the handler.
        tray_callback(ID, WM_LBUTTONDOWN);
        assert_eq!(mouse_down.get(), 1, "mouse_down");
        let (cursor_x, cursor_y) = sys::cursor_position();
        assert_eq!(
            *last_payload.borrow(),
            Some((cursor_x, cursor_y, MouseButton::Left)),
            "the payload carries the cursor position and button"
        );
        tray_callback(ID, WM_LBUTTONUP);
        assert_eq!(mouse_up.get(), 1, "mouse_up");
        tray_callback(ID, WM_LBUTTONDBLCLK);
        assert_eq!(double_click.get(), 1, "mouse_double_click");

        // An unknown code and an unregistered window publish
        // nothing and do not panic.
        tray_callback(ID, 0x1234_5678);
        tray_callback(999_002, NIN_SELECT);
        assert_eq!(activated.get(), 2, "no extra publishes");

        // A disposed icon routes nowhere.
        inner.disposed.set(true);
        tray_callback(ID, NIN_SELECT);
        assert_eq!(activated.get(), 2, "disposed");

        TRAY.with(|tray| tray.borrow_mut().remove(&ID));
    }
}
