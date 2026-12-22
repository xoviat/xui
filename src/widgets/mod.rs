//! Widget types, port of walk's widget set — the portable
//! controls (buttons, edits, lists, tables, trees, images, ...)
//! and the containers they live in (`Composite`, `MainWindow`,
//! `Dialog`, tab and MDI windows).

mod button;
mod checkbox;
mod composite;
mod externalwidget;
mod customwidget;
mod dateedit;
mod dialog;
mod gradientcomposite;
mod groupbox;
mod imageview;
mod label;
mod lineedit;
mod mainwindow;
pub(crate) mod notifyicon;
mod numberedit;
mod progressbar;
mod radiobutton;
mod combobox;
mod listbox;
mod linklabel;
mod logview;
pub(crate) mod mdi;
pub use mdi::{MdiChildWindow, MdiMainWindow};
mod slider;
mod spacer;
mod statusbar;
mod tabwidget;
mod textedit;
mod timeedit;
mod toolbar;

pub use button::PushButton;
pub use checkbox::CheckBox;
pub use composite::Composite;
pub use externalwidget::{register_window_class, ExternalWidget};
pub use customwidget::CustomWidget;
pub use dateedit::DateEdit;
pub use dialog::Dialog;
pub use gradientcomposite::GradientComposite;
pub use groupbox::GroupBox;
pub use imageview::{ImageView, ImageViewMode};
pub use label::Label;
pub use lineedit::LineEdit;
pub use mainwindow::MainWindow;
pub use notifyicon::{BalloonKind, MouseButton, NotifyIcon, NotifyIconWeak};
pub use numberedit::NumberEdit;
pub use progressbar::ProgressBar;
pub use radiobutton::RadioButton;
#[cfg(target_os = "windows")]
pub(crate) use listbox::ListMeasure;
pub use combobox::ComboBox;
pub use listbox::{ItemStyler, ListItemStyle, ListBox, TextMeasurer};
pub use slider::Slider;
pub use spacer::{HSpacer, VSpacer};
pub use logview::{LogOutput, LogView};
pub use linklabel::{LinkLabel, LinkLabelLink};
pub use statusbar::{StatusBar, StatusBarItem, StatusBarItems};
pub use tabwidget::{TabPage, TabWidget};
pub use toolbar::ToolBar;
pub use textedit::TextEdit;
pub use timeedit::TimeEdit;

// Called by the backends when a radio button is clicked. Only the
// backends that can have radio buttons need it; they are gated on
// macOS.
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) use radiobutton::radio_button_clicked;
// Posted text arrives through the backends' wakeup.
pub(crate) use textedit::drain_posted_text;
// The ImageView state lives on the widget core, its measurement is
// shared by the backends; exported to the crate only.
pub(crate) use imageview::{imageview_measure, ImageViewState};
// Status bar items live on their bar's core; the backends raise
// their clicks through it.
pub(crate) use statusbar::ItemInner;
// The backends call this after a user switches tabs (macOS gates
// tab widgets, so the export would be unused there).
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) use tabwidget::apply_current;

use std::rc::Rc;

use crate::core::{Core, Kind};
use crate::error::Result;
use crate::layout::Orientation;
use crate::sys;

/// Creates a native child widget and wraps it in a [`Core`], the first
/// half of every widget constructor: `create -> Core::new -> register`
/// is done here, `Container::add_child` (which links it into the tree
/// and requests layout) by the constructor.
pub(crate) fn create_child(
    kind: Kind,
    parent: &Rc<Core>,
    orientation: Orientation,
) -> Result<Rc<Core>> {
    create_child_with(kind, parent, orientation, "")
}

/// [`create_child`] with a creation hint in the title channel:
/// backends that need an option the portable API cannot express
/// after creation read it from `title` (DateEdit's none option —
/// the Win32 control fixes `DTS_SHOWNONE` at creation).
pub(crate) fn create_child_with(
    kind: Kind,
    parent: &Rc<Core>,
    orientation: Orientation,
    title: &str,
) -> Result<Rc<Core>> {
    let id = sys::create_widget(kind, Some(parent.id), title, orientation)?;
    let core = Core::new(id, kind, true);
    core.orientation.set(orientation);
    sys::register(id, &core);
    Ok(core)
}
