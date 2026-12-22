//! The system-wide keyboard shortcut, port of walk's
//! `globalhotkey.go`.
//!
//! **Windows-only**: `RegisterHotKey` is a Win32 facility — on
//! Linux and macOS [`GlobalHotkey::new`] returns
//! [`Error::Unsupported`], as walk's build tag keeps the type
//! off those platforms.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::core::Widget;
use crate::error::{Error, Result};
use crate::event::Event;
use crate::sys;

/// Which modifier keys a [`GlobalHotkey`] combines with its
/// key. xui's own flags — `key` is the Win32 virtual-key code
/// directly (walk's `Key` values are the same codes; xui has
/// no key enum).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers(pub(crate) u8);

impl Modifiers {
    /// No modifier: the key alone.
    pub const NONE: Self = Self(0);
    /// Alt.
    pub const ALT: Self = Self(0b0001);
    /// Ctrl.
    pub const CONTROL: Self = Self(0b0010);
    /// Shift.
    pub const SHIFT: Self = Self(0b0100);
    /// The Windows key.
    pub const WIN: Self = Self(0b1000);

    /// Whether all of `other`'s modifiers are set.
    pub fn contains(self, other: Modifiers) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for Modifiers {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// One registered hotkey of a window: the generation it was
/// registered under and the event to publish.
struct Entry {
    generation: u32,
    activated: Event,
}

thread_local! {
    /// The registry, keyed by (window, id): the id allocation
    /// walks per window, and what [`fire`] validates against —
    /// the same shape as the wake and timer registries.
    static HOTKEYS: RefCell<HashMap<(sys::NativeId, u32), Entry>> =
        RefCell::new(HashMap::new());
}

/// A system-wide keyboard shortcut (walk's `GlobalHotkey`,
/// `RegisterHotKey`): [`activated`](Self::activated) publishes
/// when the user presses the key combination, also while
/// another program has the focus. Windows posts `WM_HOTKEY` to
/// the owner window, so handlers run on its thread.
///
/// [`new`](Self::new) must run on the owner window's thread
/// (walk's requirement — the message goes to the thread that
/// registered the hotkey). Disposing of the hotkey — or of the
/// owner window — unregisters it.
///
/// ```
/// # fn demo(window: &dyn xui::Widget) -> xui::Result<()> {
/// use xui::{GlobalHotkey, Modifiers};
/// let hotkey = GlobalHotkey::new(window, Modifiers::CONTROL | Modifiers::ALT, 0x7B)?; // Ctrl+Alt+F24
/// hotkey.on_activated(|| println!("pressed"));
/// # Ok(())
/// # }
/// ```
pub struct GlobalHotkey {
    window: sys::NativeId,
    id: u32,
    modifiers: Modifiers,
    key: u16,
    repeat: bool,
    activated: Event,
}

impl GlobalHotkey {
    /// Registers `key` with `modifiers` as a system-wide hotkey
    /// of `owner`, published once per key press (walk's
    /// `NewGlobalHotkey`). Windows reserves some combinations
    /// with the Windows key and F12; a combination already
    /// registered — by this program or another — is an error.
    pub fn new(owner: &dyn Widget, modifiers: Modifiers, key: u16) -> Result<Self> {
        Self::with_repeat(owner, modifiers, key, false)
    }

    /// [`new`](Self::new) with `repeat`: the event publishes
    /// again and again while the keys are held down (walk's
    /// `NewGlobalHotkeyWithOptions` with `Repeat`; without it
    /// Windows applies `MOD_NOREPEAT`).
    pub fn with_repeat(
        owner: &dyn Widget,
        modifiers: Modifiers,
        key: u16,
        repeat: bool,
    ) -> Result<Self> {
        if key == 0 {
            return Err(Error::Invalid("the shortcut has no key".into()));
        }
        let core = owner.core();
        let activated = Event::new();
        // One borrow for id allocation, registration and the
        // insert; try_with because this can run while thread
        // locals are tearing down (the stage-39 crash class).
        let id = HOTKEYS
            .try_with(|hotkeys| -> Result<u32> {
                let mut hotkeys = hotkeys.borrow_mut();
                // The smallest id this window does not use
                // (walk's 0x0000..0xBFFF range, starting at 1).
                let id = (1u32..=0xBFFF)
                    .find(|id| !hotkeys.contains_key(&(core.id, *id)))
                    .ok_or_else(|| Error::Invalid("too many hotkeys for one window".into()))?;
                sys::register_hotkey(core.id, id, modifiers.0, key, repeat)?;
                hotkeys.insert(
                    (core.id, id),
                    Entry {
                        generation: core.generation,
                        activated: activated.clone(),
                    },
                );
                Ok(id)
            })
            .map_err(|_| Error::Platform("the hotkey registry is unavailable".into()))??;
        Ok(Self {
            window: core.id,
            id,
            modifiers,
            key,
            repeat,
            activated,
        })
    }

    /// The event published on the owner's thread when the
    /// combination is pressed (walk's `Activated`).
    pub fn activated(&self) -> &Event {
        &self.activated
    }

    /// Attaches a handler to [`activated`](Self::activated).
    pub fn on_activated<F: Fn() + 'static>(&self, handler: F) {
        self.activated.attach(handler);
    }

    /// The modifiers the hotkey was registered with.
    pub fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    /// The virtual-key code the hotkey was registered with.
    pub fn key(&self) -> u16 {
        self.key
    }

    /// Whether the event repeats while the keys are held.
    pub fn repeat(&self) -> bool {
        self.repeat
    }

    /// The identifier Windows passes in `WM_HOTKEY`, unique per
    /// owner window (walk's `ID`).
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Unregisters the hotkey (walk's `Dispose`); further
    /// presses publish nothing. Idempotent.
    pub fn dispose(&self) {
        // try_with: Drop can run while thread locals are
        // tearing down (the stage-39 crash class).
        let removed = HOTKEYS
            .try_with(|hotkeys| {
                hotkeys
                    .borrow_mut()
                    .remove(&(self.window, self.id))
                    .is_some()
            })
            .unwrap_or(false);
        if removed {
            sys::unregister_hotkey(self.window, self.id);
        }
    }
}

impl Drop for GlobalHotkey {
    fn drop(&mut self) {
        self.dispose();
    }
}

/// Publishes the hotkey of `window` with this `id` for a
/// `WM_HOTKEY` the backend validated against the window's
/// generation. Returns whether it was a live match. The event
/// is cloned out before publishing, so a handler that destroys
/// a window cannot trip the registry's borrow (the gh-15
/// shape).
///
/// Only the Windows backend dispatches `WM_HOTKEY` (the other
/// backends' `register_hotkey` is Unsupported).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn fire(window: sys::NativeId, generation: u32, id: u32) -> bool {
    let activated: Option<Event> = HOTKEYS
        .try_with(|hotkeys| {
            hotkeys
                .borrow()
                .get(&(window, id))
                .filter(|entry| entry.generation == generation)
                .map(|entry| entry.activated.clone())
        })
        .ok()
        .flatten();
    match activated {
        Some(activated) => {
            activated.publish();
            true
        }
        None => false,
    }
}

/// Unregisters every hotkey of a gone window (called from
/// `application::forget_window` before the native window dies).
pub(crate) fn forget_window(window: sys::NativeId) {
    // try_with: this runs from Core::drop, which can happen
    // while thread locals are tearing down (the stage-39
    // crash class — the abort this fixes).
    let ids: Vec<u32> = HOTKEYS
        .try_with(|hotkeys| {
            hotkeys
                .borrow()
                .keys()
                .filter(|(owner, _)| *owner == window)
                .map(|(_, id)| *id)
                .collect()
        })
        .unwrap_or_default();
    for id in ids {
        let _ = HOTKEYS.try_with(|hotkeys| hotkeys.borrow_mut().remove(&(window, id)));
        sys::unregister_hotkey(window, id);
    }
}
