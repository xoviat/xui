//! Actions and menus, port of walk's `Action`, `ActionList` and
//! `Menu`.
//!
//! An [`Action`] is a reusable command — text, state, and a
//! `triggered` event — that menu items (and, later, toolbars) share.
//! [`Menu`] and [`MenuBar`] are the portable trees the backends
//! build native menus from; the description crosses the seam as
//! plain data ([`MenuNode`]), so no toolkit type does.
//!
//! Deliberately not ported from walk yet: shortcuts, images,
//! tooltips, conditions (the binding system), and walk's
//! `ActionList` change events — actions can be shared between
//! menus today by cloning the handle; lists are built once through
//! the menu builders.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::event::Event;
use crate::sys::{self, NativeId};

thread_local! {
    /// Every live action by id, so a native menu command can find
    /// its portable action (`crate::menu::action_triggered`).
    /// Weak: the registry must not keep actions alive — one
    /// nobody holds (no menu, no handler) leaves on the next
    /// insert (REVIEW: removal paths for id-keyed maps).
    static ACTIONS: RefCell<HashMap<NativeId, Weak<ActionInner>>> = RefCell::new(HashMap::new());

    /// Window id → the menu bar installed on it, so an action
    /// change can rebuild the bar that shows it (v1: a rebuild,
    /// where walk updates the item in place).
    static WINDOW_MENUS: RefCell<HashMap<NativeId, MenuBar>> = RefCell::new(HashMap::new());
}

/// The window with this id is gone: drop the menu bar recorded
/// for it (REVIEW: removal paths for id-keyed maps).
pub(crate) fn forget_window(window: NativeId) {
    let _ = WINDOW_MENUS.try_with(|menus| {
        menus.borrow_mut().remove(&window);
    });
}

/// The next action id. Menu commands arrive in `WM_COMMAND`'s
/// low word, where1 and 2 are already taken by IDOK/IDCANCEL —
/// walk's action ids also start at 3.
fn alloc_action_id() -> NativeId {
    use std::cell::Cell as StdCell;
    thread_local! {
        static NEXT: StdCell<NativeId> = const { StdCell::new(3) };
    }
    NEXT.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

/// A reusable command: the unit menus are built from, port of
/// walk's `Action`. Cloning shares the action (walk's pointer
/// semantics): every handle is one `Rc` to the shared state, so
/// the registry can hold it weakly.
#[derive(Clone)]
pub struct Action {
    inner: Rc<ActionInner>,
}

/// The state an [`Action`] shares — public only so `Action`'s
/// `Deref` target can name it; the fields stay private.
#[doc(hidden)]
pub struct ActionInner {
    id: NativeId,
    text: RefCell<String>,
    checkable: Cell<bool>,
    checked: Cell<bool>,
    core_enabled: Cell<bool>,
    core_visible: Cell<bool>,
    triggered: Event,
}

impl std::ops::Deref for Action {
    type Target = ActionInner;

    fn deref(&self) -> &ActionInner {
        &self.inner
    }
}

impl Action {
    /// Creates an action with empty text, enabled and visible.
    pub fn new() -> Action {
        let action = Action {
            inner: Rc::new(ActionInner {
                id: alloc_action_id(),
                text: RefCell::new(String::new()),
                checkable: Cell::new(false),
                checked: Cell::new(false),
                core_enabled: Cell::new(true),
                core_visible: Cell::new(true),
                triggered: Event::new(),
            }),
        };
        ACTIONS.with(|actions| {
            let mut actions = actions.borrow_mut();
            // Prune actions nobody holds any more before adding
            // the new one (REVIEW: removal paths).
            actions.retain(|_, weak| weak.strong_count() > 0);
            actions.insert(action.inner.id, Rc::downgrade(&action.inner));
        });
        action
    }

    /// Returns the item text.
    pub fn text(&self) -> String {
        self.text.borrow().clone()
    }

    /// Sets the item text; updates the native item if a menu is
    /// built.
    pub fn set_text(&self, text: &str) {
        if self.text.borrow().as_str() == text {
            return;
        }
        *self.text.borrow_mut() = text.to_owned();
        self.state_changed();
    }

    /// Returns whether the action is enabled.
    pub fn enabled(&self) -> bool {
        self.core_enabled.get()
    }

    /// Enables or disables the action (and its native item).
    pub fn set_enabled(&self, enabled: bool) {
        if self.core_enabled.replace(enabled) == enabled {
            return;
        }
        self.state_changed();
    }

    /// Returns whether the action is visible in its menu.
    pub fn visible(&self) -> bool {
        self.core_visible.get()
    }

    /// Shows or hides the action (and its native item).
    pub fn set_visible(&self, visible: bool) {
        if self.core_visible.replace(visible) == visible {
            return;
        }
        self.state_changed();
    }

    /// Returns whether triggering toggles [`checked`](Action::checked).
    pub fn checkable(&self) -> bool {
        self.checkable.get()
    }

    /// Makes the action checkable; checkable actions toggle on
    /// every trigger (walk's `raiseTriggered`).
    pub fn set_checkable(&self, checkable: bool) {
        self.checkable.set(checkable);
    }

    /// Returns whether the action is checked.
    pub fn checked(&self) -> bool {
        self.checked.get()
    }

    /// Checks or unchecks the action (and its native item).
    pub fn set_checked(&self, checked: bool) {
        if self.checked.replace(checked) == checked {
            return;
        }
        self.state_changed();
    }

    /// Pushes the current state to the native item by rebuilding
    /// the menu bar that shows this action (v1; walk updates the
    /// item in place).
    fn state_changed(&self) {
        rebuild_for_action(self.id);
    }

    /// The event raised when the action triggers — from a menu
    /// click. A checkable action has already toggled by then
    /// (walk's `raiseTriggered`).
    pub fn triggered(&self) -> Event {
        self.triggered.clone()
    }

    /// Convenience for [`Action::triggered`].
    pub fn on_triggered<F: Fn() + 'static>(&self, handler: F) {
        self.triggered.attach(handler);
    }

    /// Called by the backends when the native item is chosen.
    /// Only the backends with menus call it; macOS gates
    /// `set_menu`.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub(crate) fn raise_triggered(&self) {
        if self.checkable.get() {
            self.set_checked(!self.checked.get());
        }
        self.triggered.publish();
    }

    pub(crate) fn id(&self) -> NativeId {
        self.id
    }
}

impl Default for Action {
    fn default() -> Self {
        Self::new()
    }
}

/// The portable menu command a backend builds from — plain data,
/// so no toolkit type crosses the sys seam.
// Read by the Win32 and GTK menu builders; macOS gates
// `set_menu`, so nothing reads the nodes there.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) enum MenuNode {
    /// A menu item bound to an action.
    Item {
        id: NativeId,
        text: String,
        enabled: bool,
        checked: bool,
        /// Read by the GTK backend (it builds toggle menu items
        /// natively); Win32 shows the checked state and lets the
        /// portable action do the toggling.
        #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
        checkable: bool,
        visible: bool,
    },
    /// A submenu with its title.
    Submenu { title: String, children: Vec<MenuNode> },
    /// A separator line.
    Separator,
}

/// The menu-node form of an action — shared by menus and the
/// toolbar (walk's toolbar items are menu items too).
pub(crate) fn action_node(action: &Action) -> MenuNode {
    MenuNode::Item {
        id: action.id(),
        text: action.text(),
        enabled: action.enabled(),
        checked: action.checked(),
        checkable: action.checkable(),
        visible: action.visible(),
    }
}

/// One entry of a [`Menu`].
#[derive(Clone)]
enum Entry {
    Action(Action),
    Submenu { title: String, menu: Menu },
    Separator,
}

/// A dropdown menu (also the building block of a [`MenuBar`]),
/// port of walk's `Menu`.
#[derive(Default, Clone)]
pub struct Menu {
    entries: Vec<Entry>,
}

impl Menu {
    /// Creates an empty menu.
    pub fn new() -> Menu {
        Menu::default()
    }

    /// Appends an action as an item.
    pub fn action(mut self, action: Action) -> Self {
        self.entries.push(Entry::Action(action));
        self
    }

    /// Appends a submenu with the given title.
    pub fn submenu(mut self, title: impl Into<String>, menu: Menu) -> Self {
        self.entries.push(Entry::Submenu {
            title: title.into(),
            menu,
        });
        self
    }

    /// Appends a separator line.
    pub fn separator(mut self) -> Self {
        self.entries.push(Entry::Separator);
        self
    }

    pub(crate) fn nodes(&self) -> Vec<MenuNode> {
        self.entries
            .iter()
            .map(|entry| match entry {
                Entry::Action(action) => action_node(action),
                Entry::Submenu { title, menu } => MenuNode::Submenu {
                    title: title.clone(),
                    children: menu.nodes(),
                },
                Entry::Separator => MenuNode::Separator,
            })
            .collect()
    }
}

/// The menu bar across the top of a main window: named submenus,
/// port of walk's menubar (walk builds it from submenu actions;
/// named pairs are simpler and equivalent here).
#[derive(Default, Clone)]
pub struct MenuBar {
    menus: Vec<(String, Menu)>,
}

impl MenuBar {
    /// Creates an empty menu bar.
    pub fn new() -> MenuBar {
        MenuBar::default()
    }

    /// Appends a top-level menu with the given title.
    pub fn menu(mut self, title: impl Into<String>, menu: Menu) -> Self {
        self.menus.push((title.into(), menu));
        self
    }

    pub(crate) fn nodes(&self) -> Vec<MenuNode> {
        self.menus
            .iter()
            .map(|(title, menu)| MenuNode::Submenu {
                title: title.clone(),
                children: menu.nodes(),
            })
            .collect()
    }

    fn contains_action(&self, action_id: NativeId) -> bool {
        fn walk(entries: &[Entry], action_id: NativeId) -> bool {
            entries.iter().any(|entry| match entry {
                Entry::Action(action) => action.id() == action_id,
                Entry::Submenu { menu, .. } => walk(&menu.entries, action_id),
                Entry::Separator => false,
            })
        }
        self.menus
            .iter()
            .any(|(_, menu)| walk(&menu.entries, action_id))
    }
}

/// Records the bar installed on a window (called by
/// `MainWindow::set_menu`), so action changes can rebuild it.
pub(crate) fn remember_window_menu(window_id: NativeId, bar: &MenuBar) {
    WINDOW_MENUS.with(|menus| {
        menus.borrow_mut().insert(window_id, bar.clone());
    });
}

/// Rebuilds the menu bar that contains the action, so the change
/// shows up natively.
fn rebuild_for_action(action_id: NativeId) {
    let rebuild = WINDOW_MENUS.with(|menus| {
        let menus = menus.borrow();
        menus
            .iter()
            .find(|(_, bar)| bar.contains_action(action_id))
            .map(|(window_id, bar)| (*window_id, bar.clone()))
    });
    if let Some((window_id, bar)) = rebuild {
        let _ = sys::set_menu(window_id, &bar.nodes());
    }
}

/// Called by the backends when a native menu item is chosen: the
/// checkable toggle and the event run on the portable side, like
/// walk's `raiseTriggered`. Returns whether the id was one of our
/// actions.
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn action_triggered(id: NativeId) -> bool {
    // try_with: the call arrives from native callbacks that can run
    // while thread locals are tearing down.
    let found = ACTIONS.try_with(|actions| {
        actions
            .borrow()
            .get(&id)
            .and_then(Weak::upgrade)
            .map(|inner| Action { inner })
    });
    match found {
        Ok(Some(action)) => {
            action.raise_triggered();
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dead_actions_leave_the_registry() {
        let id = {
            let action = Action::new();
            action.id()
        };
        // The next insert prunes entries nobody holds.
        let _keeper = Action::new();
        let alive = ACTIONS.with(|actions| {
            actions
                .borrow()
                .get(&id)
                .is_some_and(|weak| weak.strong_count() > 0)
        });
        assert!(!alive, "an unreferenced action leaves the registry");

        // A menu that still holds its action keeps it alive.
        let held = Action::new();
        let held_id = held.id();
        let menu = Menu::new().action(held); // moved into the menu
        let _another = Action::new(); // triggers the prune
        let menu_holds = ACTIONS.with(|actions| {
            actions
                .borrow()
                .get(&held_id)
                .is_some_and(|weak| weak.strong_count() > 0)
        });
        assert!(menu_holds, "a menu's clone keeps its action alive");
        assert!(!menu.nodes().is_empty(), "the menu still builds");
    }
}
