//! A radio button, port of walk's `RadioButton`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, RadioButtonGroup, Widget};
use crate::error::Result;
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// One radio button of a group. Consecutive radio buttons in the
/// same parent form one group; see [`RadioButtonGroup`].
#[derive(Clone)]
pub struct RadioButton(Rc<Core>);

impl RadioButton {
    /// Creates a radio button as a child of `parent`. The new
    /// button joins the group of its preceding sibling, or starts a
    /// new group, as in walk's `NewRadioButton`.
    pub fn new(parent: &dyn Container) -> Result<RadioButton> {
        let previous = parent
            .children()
            .last()
            .filter(|child| child.kind == Kind::RadioButton)
            .cloned();

        let core = create_child(Kind::RadioButton, parent.core(), Orientation::Horizontal)?;

        let group = match &previous {
            Some(previous) => previous
                .radio_group
                .borrow()
                .clone()
                .expect("a radio button always has a group"),
            None => RadioButtonGroup::default(),
        };
        // Win32: the first button of a group carries WS_GROUP; GTK:
        // the buttons are linked into one native group. Tab stops
        // are managed by the group (walk's updateTabStops).
        sys::radio_group(core.id, previous.as_ref().map(|previous| previous.id));
        group.add(&core);
        *core.radio_group.borrow_mut() = Some(group.clone());

        parent.add_child(&core)?;
        group.update_tab_stops();
        Ok(RadioButton(core))
    }

    /// Used by [`RadioButtonGroup`] to hand out handles to the
    /// group's buttons.
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        RadioButton(core)
    }

    /// Returns whether the button is checked.
    pub fn checked(&self) -> bool {
        sys::checked(self.0.id)
    }

    /// Returns the label text.
    pub fn text(&self) -> String {
        sys::get_text(self.0.id)
    }

    /// Sets the label text, relayouting as a push button does: the
    /// size hint depends on the text.
    pub fn set_text(&self, text: &str) -> Result<()> {
        if self.text() == text {
            return Ok(());
        }
        sys::set_text(self.0.id, text)?;
        self.request_layout();
        // The relayout may resize the control after the native
        // text change invalidated its *old* bounds; invalidate
        // the final area so the first frame is complete (gh-16).
        sys::invalidate(self.0.id);
        self.0.raise_text_changed();
        Ok(())
    }

    /// Checks or unchecks the button. Checking it unchecks the other
    /// buttons of the group — each of those publishes its own
    /// `checked_changed` — and the group's tab stop moves, as in
    /// walk's `RadioButton.setChecked`.
    pub fn set_checked(&self, checked: bool) {
        if let Some(group) = self.0.radio_group.borrow().clone() {
            group.set_checked(&self.0, checked);
        }
    }

    /// The group this button belongs to. Cloning shares the group,
    /// as walk's pointer semantics do.
    pub fn group(&self) -> RadioButtonGroup {
        self.0
            .radio_group
            .borrow()
            .clone()
            .expect("a radio button always has a group")
    }

    /// The event raised when the state changes — by the user or by
    /// [`set_checked`](RadioButton::set_checked).
    pub fn checked_changed(&self) -> Event {
        self.0.checked_changed.clone()
    }

    /// Convenience for [`RadioButton::checked_changed`].
    pub fn on_checked_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.checked_changed.attach(handler);
    }

    /// The event raised when the user clicks the button (walk
    /// raises it from `BN_CLICKED`).
    pub fn clicked(&self) -> Event {
        self.0.clicked.clone()
    }

    /// Convenience for [`RadioButton::clicked`].
    pub fn on_clicked<F: Fn() + 'static>(&self, handler: F) {
        self.0.clicked.attach(handler);
    }
}

impl crate::core::sealed::Sealed for RadioButton {}

impl Widget for RadioButton {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

/// The portable half of walk's `RadioButton.WndProc` on
/// `BN_CLICKED`: a newly checked button runs the full group dance
/// (publishing the state events of everyone it unchecks) and then
/// raises the click; an already-checked one only refreshes the tab
/// stops. The control has already updated its own native state by
/// then, so — like walk's CheckBox, which publishes directly from
/// `BN_CLICKED` — the newly checked button's event is published
/// here rather than through `set_checked`, which would see no
/// change. Called by the Windows and GTK backends on the user-click
/// notification; on GTK's toggled handler the unchecked branch is
/// unreachable (radio buttons are never toggled off by the user).
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn radio_button_clicked(core: &Rc<Core>) {
    if sys::checked(core.id) {
        let Some(group) = core.radio_group.borrow().clone() else {
            return;
        };
        if !group.is_checked_button(core) {
            group.set_checked(core, true);
            core.raise_checked_changed();
        } else {
            // The control has checked itself again: walk only
            // refreshes the tab stops here.
            group.update_tab_stops();
        }
        core.raise_clicked();
    } else if let Some(group) = core.radio_group.borrow().clone() {
        group.update_tab_stops();
    }
}
