//! MDI — a multiple-document interface, port of walk's
//! `mdi.go`.
//!
//! **Windows-only**: an `MdiMainWindow` is a [`MainWindow`]
//! whose client area holds the system `MDICLIENT` window, and
//! documents are real MDI child windows inside it — GTK has no
//! child windows inside a window (walk's multiplatform note
//! decides it: unsupported, not tabs), so on Linux and macOS
//! every constructor returns [`Error::Unsupported`] and the
//! example bows out with a message.
//!
//! Windows handles the standard MDI behavior through
//! `DefFrameProc`/`DefMDIChildProc` (the Ctrl+F6/Ctrl+F4
//! keyboard, the window menu's child list, a maximized child's
//! title in the frame) — our window procedures end there for
//! MDI windows, as walk's do. What the portable layer adds is
//! the object model: the frame with its children, the arrange
//! commands, and the active-child event.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::core::{Container, Core, Widget};
use crate::error::Result;
use crate::event::Event;
use crate::geometry::{Rectangle, Size96};
use crate::menu::Menu;
use crate::sys::{self, NativeId};
use crate::widgets::MainWindow;

/// The frame window of an MDI application (walk's
/// `MdiMainWindow`): a MainWindow whose client area is the
/// system MDICLIENT instead of widgets.
/// The frame's state — shared through an `Rc` so the registry
/// clone (the backend's callbacks arrive with ids only) sees the
/// same children and active child as the handle does.
struct MdiInner {
    window: MainWindow,
    client: Cell<NativeId>,
    children: RefCell<Vec<MdiChildWindow>>,
    active: Cell<NativeId>,
    active_changed: Event,
}

#[derive(Clone)]
pub struct MdiMainWindow {
    inner: Rc<MdiInner>,
}

impl MdiMainWindow {
    /// Creates the frame with its MDI client (walk's
    /// `NewMdiMainWindow`). Fails with
    /// [`Error::Unsupported`](crate::Error::Unsupported) outside
    /// Windows.
    pub fn new() -> Result<MdiMainWindow> {
        // Probe before creating anything: off Windows this is
        // Unsupported, and on macOS creating a window off the
        // main thread would fail first (libtest's worker
        // threads) — the error must stay the honest one.
        if !sys::mdi_supported() {
            return Err(crate::error::Error::Unsupported("MdiMainWindow"));
        }
        let window = MainWindow::new()?;
        let client = sys::mdi_create_client(window.core().id)?;
        let frame = MdiMainWindow {
            inner: Rc::new(MdiInner {
                window,
                client: Cell::new(client),
                children: RefCell::new(Vec::new()),
                active: Cell::new(0),
                active_changed: Event::new(),
            }),
        };
        register_frame(&frame);
        Ok(frame)
    }

    /// Sets the frame title (walk's `SetTitle`).
    pub fn set_title(&self, title: &str) -> Result<()> {
        self.inner.window.set_title(title)
    }

    /// Sets the frame size in 1/96 inch units ([`Size96`]).
    pub fn set_size(&self, size: Size96) {
        self.inner.window.set_size(size)
    }

    /// Sets the frame's menu bar (walk's `MenuBar`); pair it
    /// with [`set_window_menu`](Self::set_window_menu) for the
    /// Window menu.
    pub fn set_menu(&self, menu: &crate::menu::MenuBar) -> Result<()> {
        self.inner.window.set_menu(menu)
    }

    /// Runs the frame's message loop (walk's `Run`).
    pub fn run(&self) -> Result<i32> {
        self.inner.window.run()
    }

    /// The Window menu (walk's `SetWindowMenu`): Windows
    /// appends the child list to it and marks the active one.
    pub fn set_window_menu(&self, menu: &Menu) -> Result<()> {
        sys::mdi_set_window_menu(
            self.inner.window.core().id,
            self.inner.client.get(),
            &menu.nodes(),
        )
    }

    /// Arranges the children in a cascade (walk's `Cascade`).
    pub fn cascade(&self) -> Result<()> {
        sys::mdi_arrange(self.inner.client.get(), 0)
    }

    /// Tiles the children one below the other (walk's
    /// `TileHorizontally`).
    pub fn tile_horizontally(&self) -> Result<()> {
        sys::mdi_arrange(self.inner.client.get(), 1)
    }

    /// Tiles the children side by side (walk's
    /// `TileVertically`).
    pub fn tile_vertically(&self) -> Result<()> {
        sys::mdi_arrange(self.inner.client.get(), 2)
    }

    /// Arranges the minimized children at the bottom (walk's
    /// `ArrangeIcons`).
    pub fn arrange_icons(&self) -> Result<()> {
        sys::mdi_arrange(self.inner.client.get(), 3)
    }

    /// All live document windows (walk's `MdiChildren`).
    pub fn mdi_children(&self) -> Vec<MdiChildWindow> {
        self.inner.children.borrow().clone()
    }

    /// The active document, if any (walk's `ActiveMdiChild`).
    pub fn active_mdi_child(&self) -> Option<MdiChildWindow> {
        let active = sys::mdi_active_child(self.inner.client.get());
        if active == 0 {
            return None;
        }
        self.inner
            .children
            .borrow()
            .iter()
            .find(|child| child.hwnd == active)
            .cloned()
    }

    /// Published when the active document changes (walk's
    /// `ActiveMdiChildChanged`); the new one is
    /// [`active_mdi_child`](Self::active_mdi_child).
    pub fn active_mdi_child_changed(&self) -> Event {
        self.inner.active_changed.clone()
    }

    /// Convenience for [`active_mdi_child_changed`](Self::active_mdi_child_changed).
    pub fn on_active_mdi_child_changed<F: Fn() + 'static>(&self, handler: F) {
        self.inner.active_changed.attach(handler);
    }

    /// Activates the next document (walk's
    /// `ActivateNextMdiChild`; Windows' Ctrl+F6 is its own).
    pub fn activate_next_mdi_child(&self) -> Result<()> {
        sys::mdi_activate_sibling(self.inner.client.get(), false);
        Ok(())
    }

    /// Activates the previous document (walk's
    /// `ActivatePreviousMdiChild`).
    pub fn activate_previous_mdi_child(&self) -> Result<()> {
        sys::mdi_activate_sibling(self.inner.client.get(), true);
        Ok(())
    }

    /// Closes every document and reports whether all closed
    /// (walk's `CloseAllMdiChildren` — walk can cancel through
    /// the children's Closing events; xui has no cancelable
    /// close yet, so this always succeeds).
    pub fn close_all_mdi_children(&self) -> bool {
        // The clone ends the borrow before the closes: each
        // close mutates the list through child_destroyed (from
        // the window procedure, synchronously).
        let children = self.inner.children.borrow().clone();
        for child in children {
            child.close();
        }
        self.inner.children.borrow().is_empty()
    }

    /// Creates a document window (walk's
    /// `NewMdiChildWindow`).
    pub fn new_child(&self) -> Result<MdiChildWindow> {
        let hwnd = sys::mdi_create_child(self.inner.window.core().id, "")?;
        let core = Core::new(hwnd, crate::core::Kind::MdiChild, false);
        sys::register(hwnd, &core);
        let child = MdiChildWindow {
            frame: self.inner.window.core().id,
            client: self.inner.client.get(),
            hwnd,
            core,
        };
        self.inner.children.borrow_mut().push(child.clone());
        sys::mdi_child_added(child.frame, child.hwnd);
        Ok(child)
    }

    /// The backend reports a child destroyed (its WM_DESTROY —
    /// walk's `removeChild`): drop it from the list and publish
    /// if it was the active one.
    pub(crate) fn child_destroyed(&self, hwnd: NativeId) {
        self.inner.children.borrow_mut().retain(|child| child.hwnd != hwnd);
        if self.inner.active.get() == hwnd {
            self.inner.active.set(0);
            self.inner.active_changed.publish();
        }
    }

    /// The backend reports an activation change (WM_MDIACTIVATE
    /// — walk's `updateActiveChild`).
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub(crate) fn set_active_child(&self, hwnd: NativeId) {
        if self.inner.active.replace(hwnd) != hwnd {
            self.inner.active_changed.publish();
        }
    }
}

impl crate::core::sealed::Sealed for MdiMainWindow {}

impl Widget for MdiMainWindow {
    fn core(&self) -> &Rc<Core> {
        self.inner.window.core()
    }
}

impl Container for MdiMainWindow {}

/// One document window inside an [`MdiMainWindow`] (walk's
/// `MdiChildWindow`): a real MDI child whose bounds are
/// relative to the client area of the MDI client.
#[derive(Clone)]
pub struct MdiChildWindow {
    frame: NativeId,
    client: NativeId,
    hwnd: NativeId,
    core: Rc<Core>,
}

impl MdiChildWindow {
    /// The document's title (walk's `Title`).
    pub fn title(&self) -> String {
        sys::get_text(self.hwnd)
    }

    /// Sets the title — on the active child it also moves the
    /// frame's title and the window menu item, as walk's
    /// DefMDIChildProc does (our child class runs our window
    /// procedure, so we do it here).
    pub fn set_title(&self, title: &str) -> Result<()> {
        sys::mdi_set_child_title(self.frame, self.client, self.hwnd, title)
    }

    /// walk's `MdiChildWindow.SetOwner`: an MDI child belongs
    /// to its frame and has no owner — walk returns an error
    /// from the `Window` interface method, and so does xui.
    pub fn set_owner(&self, _owner: Option<&dyn Widget>) -> Result<()> {
        Err(crate::error::Error::Invalid(
            "an MDI child window has no owner".into(),
        ))
    }

    /// Sets the bounds, relative to the MDI client (walk's
    /// `SetBoundsPixels`).
    pub fn set_bounds(&self, bounds: Rectangle) {
        Widget::set_bounds(self, bounds);
    }

    /// Brings the document to the front (walk's `Activate`).
    pub fn activate(&self) -> Result<()> {
        sys::mdi_activate_child(self.client, self.hwnd);
        Ok(())
    }

    /// Whether it is the active document (walk's `IsActive`).
    pub fn is_active(&self) -> bool {
        sys::mdi_active_child(self.client) == self.hwnd
    }

    /// Maximizes the document (walk's `Maximize`).
    pub fn maximize(&self) {
        sys::mdi_maximize(self.client, self.hwnd);
    }

    /// Minimizes the document (walk's `Minimize`).
    pub fn minimize(&self) {
        sys::mdi_minimize(self.hwnd);
    }

    /// Restores it from maximized/minimized (walk's `Restore`).
    pub fn restore(&self) {
        sys::mdi_restore(self.client, self.hwnd);
    }

    /// Whether it is maximized (walk's `IsMaximized`).
    pub fn is_maximized(&self) -> bool {
        sys::mdi_is_maximized(self.hwnd)
    }

    /// Whether it is minimized (walk's `IsMinimized`).
    pub fn is_minimized(&self) -> bool {
        sys::mdi_is_minimized(self.hwnd)
    }

    /// Destroys the document through the client (walk's
    /// `Close`): the client activates the next child and
    /// updates the window menu.
    pub fn close(&self) {
        sys::mdi_destroy_child(self.client, self.hwnd);
        if let Some(frame) = FRAME_LOOKUP.with(|frames| frames.borrow().get(&self.frame).cloned()) {
            frame.child_destroyed(self.hwnd);
        }
    }
}

impl crate::core::sealed::Sealed for MdiChildWindow {}

impl Widget for MdiChildWindow {
    fn core(&self) -> &Rc<Core> {
        &self.core
    }
}

impl Container for MdiChildWindow {}

thread_local! {
    /// Frames by id — the backend's destroy/activate callbacks
    /// arrive with ids only and need the portable object.
    static FRAME_LOOKUP: RefCell<HashMap<NativeId, MdiMainWindow>> = RefCell::new(HashMap::new());
}

use std::collections::HashMap;

/// Registers a frame for the backend callbacks (called from
/// [`MdiMainWindow::new`]).
pub(crate) fn register_frame(frame: &MdiMainWindow) {
    FRAME_LOOKUP.with(|frames| {
        frames
            .borrow_mut()
            .insert(frame.inner.window.core().id, frame.clone());
    });
}

/// The backend reports a child destroyed — routed here from the
/// window procedure (walk's `removeChild` via WM_DESTROY).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn child_destroyed(frame: NativeId, child: NativeId) {
    FRAME_LOOKUP.with(|frames| {
        if let Some(frame) = frames.borrow().get(&frame) {
            frame.child_destroyed(child);
        }
    });
}

/// The backend reports an activation change (WM_MDIACTIVATE).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn active_child_changed(frame: NativeId, child: NativeId) {
    FRAME_LOOKUP.with(|frames| {
        if let Some(frame) = frames.borrow().get(&frame) {
            frame.set_active_child(child);
        }
    });
}
