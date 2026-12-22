//! Dialog — a window that runs modally, port of walk's
//! `dialog.go`.
//!
//! A dialog is a top-level window owned by another form: it is not
//! part of the owner's children (the owner is stored beside the
//! core), it centers itself in the owner when shown, and [`run`]
//! pumps messages until it is destroyed, returning the
//! [`result`] — walk's `Dialog.Run`/`Result`.
//!
//! Default and cancel buttons follow walk: the default button
//! takes the `BS_DEFPUSHBUTTON` style and is what IDOK (Enter)
//! presses; IDCANCEL (Escape) presses the cancel button. The
//! handlers read the slots on the dialog's core, so the
//! backend's command dispatch stays uniform.

use std::cell::Cell;
use std::rc::Rc;

use crate::accessibility::AccRole;
use crate::core::{Core, Kind, Widget};
use crate::geometry::{Size, Size96};
use crate::sys;
use crate::widgets::{MainWindow, PushButton};
use crate::Result;

/// The dialog results, port of walk's `DlgCmd*` constants.
impl Dialog {
    /// The dialog was accepted (walk's `DlgCmdOK` / `IDOK`).
    pub const OK: i32 = 1;
    /// The dialog was cancelled (walk's `DlgCmdCancel` /
    /// `IDCANCEL`).
    pub const CANCEL: i32 = 2;
    /// The dialog was closed with the close command (walk's
    /// `DlgCmdClose` / `IDCLOSE`).
    pub const CLOSE: i32 = 8;
}

/// A modal window, port of walk's `Dialog`.
///
/// Not a [`Widget`] subclass in the handle sense of the controls —
/// it is a form like [`MainWindow`] (walk's `Dialog` embeds
/// `FormBase` too), so it implements [`Widget`] for the shared
/// surface (layout, children, visibility) and adds the dialog
/// protocol on top.
///
/// [`Widget`]: crate::Widget
#[derive(Clone)]
pub struct Dialog {
    core: Rc<Core>,
    /// The owning form (walk's `FormBase.owner`); `None` for
    /// [`Dialog::new_without_owner`] — no centering, no owner to
    /// disable.
    owner: Option<Rc<Core>>,
    // Shared, not plain Cells: a handler's `Dialog` clone (the
    // accept/cancel pattern) must set the same result `run` reads.
    result: Rc<Cell<i32>>,
    center_in_owner: Rc<Cell<bool>>,
}

impl Dialog {
    /// Creates a dialog owned by `owner` (walk's `NewDialog`).
    /// Not shown until [`show`](Self::show) or [`run`](Self::run).
    pub fn new(owner: &MainWindow) -> Result<Dialog> {
        Dialog::create(Some(owner))
    }

    /// Creates a dialog with no owner (walk's `NewDialog(nil)`,
    /// as the progressindicator example passes): nothing to
    /// center in, no owner to disable during the modal run.
    pub fn new_without_owner() -> Result<Dialog> {
        Dialog::create(None)
    }

    fn create(owner: Option<&MainWindow>) -> Result<Dialog> {
        let id = sys::create_widget(
            Kind::Dialog,
            owner.map(|owner| owner.core().id),
            "",
            crate::layout::Orientation::Horizontal,
        )?;
        let core = Core::new(id, Kind::Dialog, false);
        sys::register(id, &core);
        // walk's forms accept file drops (the OnDropFiles property
        // is where the handler goes).
        sys::enable_drops(id);
        // walk's markAsDialog: screen readers recognize the window
        // as a dialog (the role oleacc reports for #32770).
        sys::set_accessible_role(id, AccRole::DIALOG)?;
        Ok(Dialog {
            owner: owner.map(|owner| owner.core().clone()),
            core,
            result: Rc::new(Cell::new(0)),
            center_in_owner: Rc::new(Cell::new(owner.is_some())),
        })
    }

    /// The result value the dialog reports after [`run`](Self::run)
    /// — walk's `Result`. Zero until something sets it (the
    /// default when the window dies without `accept`/`cancel`).
    pub fn result(&self) -> i32 {
        self.result.get()
    }

    /// Closes the dialog with [`Dialog::OK`] (walk's `Accept`).
    pub fn accept(&self) {
        self.close(Dialog::OK);
    }

    /// Closes the dialog with [`Dialog::CANCEL`] (walk's
    /// `Cancel`).
    pub fn cancel(&self) {
        self.close(Dialog::CANCEL);
    }

    /// Closes the dialog with `result` (walk's `Close`). The
    /// window is destroyed; a running [`run`](Self::run) returns
    /// with the result.
    pub fn close(&self, result: i32) {
        self.result.set(result);
        sys::destroy(self.core.id);
    }

    /// Centers the dialog in its owner when it is shown — on by
    /// default, as walk's `centerInOwnerWhenRun` (only set when
    /// there is an owner).
    pub fn set_center_in_owner(&self, center: bool) {
        self.center_in_owner.set(center);
    }

    /// The dialog's default button (walk's `SetDefaultButton`):
    /// it takes the default style and is what Enter presses. Must
    /// be a descendant of this dialog, as walk requires.
    pub fn set_default_button(&self, button: &PushButton) -> Result<()> {
        if !self.is_descendant(button.core()) {
            return Err(crate::error::Error::Invalid(
                "not a descendant of the dialog".into(),
            ));
        }
        if let Some(previous) = self.core.dialog_default.borrow().upgrade()
            && previous.id != button.core().id
        {
            let _ = sys::set_button_default(previous.id, false);
        }
        sys::set_button_default(button.core().id, true)?;
        *self.core.dialog_default.borrow_mut() = Rc::downgrade(button.core());
        Ok(())
    }

    /// The dialog's cancel button (walk's `SetCancelButton`):
    /// Escape / IDCANCEL presses it. Must be a descendant of this
    /// dialog, as walk requires.
    pub fn set_cancel_button(&self, button: &PushButton) -> Result<()> {
        if !self.is_descendant(button.core()) {
            return Err(crate::error::Error::Invalid(
                "not a descendant of the dialog".into(),
            ));
        }
        *self.core.dialog_cancel.borrow_mut() = Rc::downgrade(button.core());
        // The backends without a dialog command path (GTK's
        // Escape key) look the button up by id.
        sys::dialog_set_cancel(self.core.id, Some(button.core().id));
        Ok(())
    }

    /// Shows the dialog without running it modally (walk's
    /// `Show`): centered in the owner, focused, laid out.
    pub fn show(&self) -> Result<()> {
        if self.center_in_owner.get()
            && let Some(owner) = &self.owner
            && let (Some(owner_frame), Some(my_frame)) = (
                sys::window_frame(owner.id),
                sys::window_frame(self.core.id),
            )
        {
            let x = owner_frame.x + (owner_frame.width - my_frame.width) / 2;
            let y = owner_frame.y + (owner_frame.height - my_frame.height) / 2;
            sys::set_window_position(self.core.id, crate::geometry::Point { x, y });
        }
        sys::set_active_form(self.core.id);
        self.set_visible(true);
        sys::focus_first_tabstop(self.core.id);
        Ok(())
    }

    /// Shows the dialog modally and returns its
    /// [`result`](Dialog::result) (walk's `Dialog.Run`): the owner does not receive input
    /// until the dialog closes, and Enter/Tab/Escape follow the
    /// dialog.
    pub fn run(&self) -> Result<i32> {
        self.show()?;
        let owner = self.owner.as_ref().map(|owner| owner.id);
        let _ = sys::run_modal_loop(self.core.id, owner)?;
        // Back to the owner for the messages after the dialog (or
        // nowhere in particular without one).
        if let Some(owner) = owner {
            sys::set_active_form(owner);
        }
        Ok(self.result.get())
    }

    /// Sets the window title (walk's `SetTitle`).
    /// Sets the owner window — walk's `FormBase.SetOwner`:
    /// the link the dialog was created with can be moved or
    /// cleared (`None`) later.
    pub fn set_owner(&self, owner: Option<&dyn Widget>) -> Result<()> {
        crate::sys::set_owner(self.core.id, owner.map(|owner| owner.core().id))
    }

    pub fn set_title(&self, title: &str) -> Result<()> {
        sys::set_title(self.core.id, title)
    }

    /// Sets the client size in 1/96 inch units ([`Size96`])
    /// (walk's `SetClientSize`).
    pub fn set_client_size(&self, size: Size96) {
        let dpi = sys::dpi(self.core.id);
        let client = Size::new(
            crate::geometry::int_from_96dpi(size.width, dpi),
            crate::geometry::int_from_96dpi(size.height, dpi),
        );
        let outer = sys::outer_size_from_client(self.core.id, client);
        sys::set_size_pixels(self.core.id, outer);
    }

    fn is_descendant(&self, candidate: &Rc<Core>) -> bool {
        let mut current = candidate.clone();
        loop {
            if current.id == self.core.id {
                return true;
            }
            let Some(parent) = current.parent.borrow().upgrade() else {
                return false;
            };
            current = parent;
        }
    }
}

impl crate::core::sealed::Sealed for Dialog {}

impl Widget for Dialog {
    fn core(&self) -> &Rc<Core> {
        &self.core
    }
}

impl crate::core::Container for Dialog {}
