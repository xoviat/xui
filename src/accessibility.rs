//! Accessibility: roles, states and names for screen readers,
//! port of walk's `accessibility.go` (MSAA Dynamic Annotation on
//! Windows, the platform's own mechanisms elsewhere).
//!
//! The enums carry the MSAA `ROLE_SYSTEM_*`/`STATE_SYSTEM_*`
//! values, so a state can be OR-ed into a combination (walk does
//! the same). What the setters do per platform:
//!
//! * **Windows**: MSAA Dynamic Annotation through
//!   `IAccPropServices::SetHwndProp(Str)` plus the matching
//!   `NotifyWinEvent`, as walk does — this is where an explicit
//!   role/state/name actually overrides the control's defaults.
//! * **GTK**: the role maps to `GtkAccessibleRole`; the name goes
//!   through the accessible property API. States need no override:
//!   GTK's native widgets expose them (checked, readonly, ...)
//!   themselves.
//! * **macOS**: gated — `Err(Unsupported)` until NSAccessibility
//!   is ported.
//!
//! The values are stored portably, so getters round-trip on every
//! platform regardless of the native push.

/// A UI role, port of walk's `AccRole` — the MSAA
/// `ROLE_SYSTEM_*` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccRole(pub i32);

impl AccRole {
    pub const TITLEBAR: Self = Self(0x1);
    pub const MENUBAR: Self = Self(0x2);
    pub const SCROLLBAR: Self = Self(0x3);
    pub const GRIP: Self = Self(0x4);
    pub const SOUND: Self = Self(0x5);
    pub const CURSOR: Self = Self(0x6);
    pub const CARET: Self = Self(0x7);
    pub const ALERT: Self = Self(0x8);
    pub const WINDOW: Self = Self(0x9);
    pub const CLIENT: Self = Self(0xa);
    pub const MENUPOPUP: Self = Self(0xb);
    pub const MENUITEM: Self = Self(0xc);
    pub const TOOLTIP: Self = Self(0xd);
    pub const APPLICATION: Self = Self(0xe);
    pub const DOCUMENT: Self = Self(0xf);
    pub const PANE: Self = Self(0x10);
    pub const CHART: Self = Self(0x11);
    pub const DIALOG: Self = Self(0x12);
    pub const BORDER: Self = Self(0x13);
    pub const GROUPING: Self = Self(0x14);
    pub const SEPARATOR: Self = Self(0x15);
    pub const TOOLBAR: Self = Self(0x16);
    pub const STATUSBAR: Self = Self(0x17);
    pub const TABLE: Self = Self(0x18);
    pub const COLUMNHEADER: Self = Self(0x19);
    pub const ROWHEADER: Self = Self(0x1a);
    pub const COLUMN: Self = Self(0x1b);
    pub const ROW: Self = Self(0x1c);
    pub const CELL: Self = Self(0x1d);
    pub const LINK: Self = Self(0x1e);
    pub const HELPBALLOON: Self = Self(0x1f);
    pub const CHARACTER: Self = Self(0x20);
    pub const LIST: Self = Self(0x21);
    pub const LISTITEM: Self = Self(0x22);
    pub const OUTLINE: Self = Self(0x23);
    pub const OUTLINEITEM: Self = Self(0x24);
    pub const PAGETAB: Self = Self(0x25);
    pub const PROPERTYPAGE: Self = Self(0x26);
    pub const INDICATOR: Self = Self(0x27);
    pub const GRAPHIC: Self = Self(0x28);
    pub const STATICTEXT: Self = Self(0x29);
    pub const TEXT: Self = Self(0x2a);
    pub const PUSHBUTTON: Self = Self(0x2b);
    pub const CHECKBUTTON: Self = Self(0x2c);
    pub const RADIOBUTTON: Self = Self(0x2d);
    pub const COMBOBOX: Self = Self(0x2e);
    pub const DROPLIST: Self = Self(0x2f);
    pub const PROGRESSBAR: Self = Self(0x30);
    pub const DIAL: Self = Self(0x31);
    pub const HOTKEYFIELD: Self = Self(0x32);
    pub const SLIDER: Self = Self(0x33);
    pub const SPINBUTTON: Self = Self(0x34);
    pub const DIAGRAM: Self = Self(0x35);
    pub const ANIMATION: Self = Self(0x36);
    pub const EQUATION: Self = Self(0x37);
    pub const BUTTONDROPDOWN: Self = Self(0x38);
    pub const BUTTONMENU: Self = Self(0x39);
    pub const BUTTONDROPDOWNGRID: Self = Self(0x3a);
    pub const WHITESPACE: Self = Self(0x3b);
    pub const PAGETABLIST: Self = Self(0x3c);
    pub const CLOCK: Self = Self(0x3d);
    pub const SPLITBUTTON: Self = Self(0x3e);
    pub const IPADDRESS: Self = Self(0x3f);
    pub const OUTLINEBUTTON: Self = Self(0x40);
}

/// A window/control state, port of walk's `AccState` — the
/// MSAA `STATE_SYSTEM_*` values (bit flags for combinations).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccState(pub i32);

impl AccState {
    pub const NORMAL: Self = Self(0x0);
    pub const UNAVAILABLE: Self = Self(0x1);
    pub const SELECTED: Self = Self(0x2);
    pub const FOCUSED: Self = Self(0x4);
    pub const PRESSED: Self = Self(0x8);
    pub const CHECKED: Self = Self(0x10);
    pub const INDETERMINATE: Self = Self(0x20);
    pub const MIXED: Self = Self(0x20);
    pub const READONLY: Self = Self(0x40);
    pub const HOTTRACKED: Self = Self(0x80);
    pub const DEFAULT: Self = Self(0x100);
    pub const EXPANDED: Self = Self(0x200);
    pub const COLLAPSED: Self = Self(0x400);
    pub const BUSY: Self = Self(0x800);
    pub const FLOATING: Self = Self(0x1000);
    pub const MARQUEED: Self = Self(0x2000);
    pub const ANIMATED: Self = Self(0x4000);
    pub const INVISIBLE: Self = Self(0x8000);
    pub const OFFSCREEN: Self = Self(0x10000);
    pub const SIZEABLE: Self = Self(0x20000);
    pub const MOVEABLE: Self = Self(0x40000);
    pub const SELFVOICING: Self = Self(0x80000);
    pub const FOCUSABLE: Self = Self(0x100000);
    pub const SELECTABLE: Self = Self(0x200000);
    pub const LINKED: Self = Self(0x400000);
    pub const TRAVERSED: Self = Self(0x800000);
    pub const MULTISELECTABLE: Self = Self(0x1000000);
    pub const EXTSELECTABLE: Self = Self(0x2000000);
    pub const ALERT_LOW: Self = Self(0x4000000);
    pub const ALERT_MEDIUM: Self = Self(0x8000000);
    pub const ALERT_HIGH: Self = Self(0x10000000);
    pub const PROTECTED: Self = Self(0x20000000);
    pub const HASPOPUP: Self = Self(0x40000000);
}

/// How screen readers report live-region changes, port of walk's
/// `AccLiveSetting` (the UI Automation LiveSetting values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccLiveSetting(pub i32);

impl Default for AccLiveSetting {
    fn default() -> Self {
        Self::OFF
    }
}

impl AccLiveSetting {
    /// Ordinary window: changes are not reported.
    pub const OFF: Self = Self(0);
    /// Report changes without interrupting speech (a status line).
    pub const POLITE: Self = Self(1);
    /// Report changes immediately, interrupting speech (an error).
    pub const ASSERTIVE: Self = Self(2);
}
