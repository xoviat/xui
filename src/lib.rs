//! xui: a cross-platform GUI library for Rust.
//!
//! xui is a port of [walk], the "Windows Application Library Kit" for
//! Go: native controls, its own layout engine, one public API with a
//! separate implementation per operating system (the approach of
//! walk's `multiplatform.md`).
//!
//! The API follows walk: widgets are cheap `Clone` handles, layouts
//! are box layouts with margins and spacing in 1/96 inch units, and
//! sizes passed to top-level windows use [`Size96`] (1/96 inch)
//! while widget geometry is in native pixels ([`Size`]) — two
//! types, so the unit systems cannot be mixed at a call site.
//!
//! ```no_run
//! use xui::{BoxLayout, Container, Label, MainWindow, PushButton};
//!
//! fn main() -> xui::Result<()> {
//!     let mw = MainWindow::new()?;
//!     mw.set_title("Hello")?;
//!     mw.set_layout(BoxLayout::vertical());
//!
//!     let label = Label::new(&mw)?;
//!     label.set_text("Hello, xui!")?;
//!
//!     let button = PushButton::new(&mw)?;
//!     button.set_text("Click me")?;
//!     let label = label.clone();
//!     button.on_clicked(move || {
//!         let _ = label.set_text("Clicked!");
//!     });
//!
//!     mw.run()?;
//!     Ok(())
//! }
//! ```
//!
//! # Threading and the event loop
//!
//! xui is single-threaded by design:
//!
//! - Create widgets, call their methods, and attach handlers on the
//!   **UI thread** — the thread that creates the [`MainWindow`] and
//!   calls [`MainWindow::run`]. Widget handles are `Rc` based and
//!   not `Send`, so the compiler prevents crossing threads.
//! - [`MainWindow::run`] owns **one run loop** and, for now, one
//!   top-level window: closing it ends `run`. [`Dialog::run`] runs
//!   a modal loop nested on top of it (walk's `Dialog.Run`), and
//!   an MDI frame keeps the same model.
//! - Handlers run on the UI thread inside native callbacks; a
//!   panicking handler is contained and reported rather than
//!   unwinding into Win32, GTK, or Objective-C (see [`Event`]).
//!   Periodic [`MainWindow::start_timer`] callbacks run there
//!   too — same rules, no thread of their own.
//! - **macOS**: the UI thread must be the process's main thread
//!   (an AppKit requirement); the backend returns an error
//!   otherwise. On Windows and Linux any thread works, as long as
//!   it stays the UI thread for the whole lifetime of the
//!   application.
//!
//! [walk]: https://github.com/lpintes/walk

// `image` is the Rust equivalent of Go's builtin package that
// walk's ImageView decodes through; it is a library dependency
// ahead of its first use (the ImageView port), so the lint is
// noted here rather than the dependency being removed.
#![allow(unused_crate_dependencies)]

mod application;
mod binding;
#[cfg(feature = "raw-window-handle")]
mod raw_handles;
mod accessibility;
mod bitmap;
mod canvas;
mod color;
mod core;
pub mod declarative;
pub mod platform;
mod dialog;
mod drives;
mod hotkey;
mod taskdialog;
mod shell;
mod error;
mod event;
mod geometry;
mod gridlayout;
mod icon;
mod layout;
mod menu;
pub mod brush;
pub mod progressindicator;
pub mod settings;
mod splitter;
mod sys;
mod tableview;
mod timer;
mod treeview;
mod widgets;
#[cfg(feature = "webview")]
mod webview;

pub use accessibility::{AccLiveSetting, AccRole, AccState};
pub use binding::{Binding, Computed, DataBinder, Observable, Property};
pub use application::{Application, WakeHandle};
pub use hotkey::{GlobalHotkey, Modifiers};
pub use taskdialog::{
    TaskDialog, TaskDialogButton, TaskDialogCommonButtons, TaskDialogIcon, TaskDialogResult,
};
pub use timer::TimerId;
pub use bitmap::Bitmap;
pub use brush::{Background, GradientBrush, GradientStop, GradientTriangle, GradientVertex};
pub use canvas::{BitmapCanvas, Canvas, Font, LineDash, PaintFunc, PaintMode};
pub use color::Color;
pub use core::{Container, RadioButtonGroup, Widget};
pub use error::{Error, Result};
pub use event::{Event, PayloadEvent, PayloadSubscription, Subscription};
pub use gridlayout::{Form, GridLayout};
pub use icon::Icon;
pub use progressindicator::{ProgressHandle, ProgressIndicator, ProgressState};
pub use geometry::{
    int_from_96dpi, int_to_96dpi, margins_from_96dpi, size_from_96dpi, size_to_96dpi,
    Alignment1D, Alignment2D, Margins, Point, Rectangle, Size, Size96,
};
pub use layout::{BoxLayout, LayoutFlags, Orientation};
pub use dialog::{
    msg_box, msg_box_in, FileDialog, FileDialogKind, MsgBoxStyle, IDCONTINUE, IDCANCEL,
    IDNO, IDOK, IDRETRY, IDTRY, IDYES,
};
pub use drives::drive_names;
pub use shell::{
    move_to_recycle_bin, move_to_recycle_bin_in, shell_open, shell_open_in,
};
#[cfg(feature = "webview")]
pub use webview::{WebView, WebViewPhase};
pub use menu::{Action, ActionInner, Menu, MenuBar};
pub use splitter::Splitter;
pub use tableview::{TableModel, TableView, TableViewColumn};
pub use treeview::{downcast, TreeExpansion, TreeItem, TreeModel, TreeView, TreeViewWeak};
pub use widgets::{
    register_window_class, BalloonKind, CheckBox, ComboBox, Composite, CustomWidget, DateEdit,
    Dialog, ExternalWidget, GradientComposite, GroupBox, HSpacer, ItemStyler, ListItemStyle,
    TextMeasurer, ImageView, ImageViewMode, Label, LineEdit, LinkLabel, LinkLabelLink, ListBox,
    LogOutput, LogView, MainWindow, MdiChildWindow, MdiMainWindow, MouseButton, NotifyIcon,
    NotifyIconWeak, NumberEdit, ProgressBar,
    PushButton, RadioButton, Slider, StatusBar, StatusBarItem, StatusBarItems, TabPage, TabWidget,
    TextEdit, TimeEdit, ToolBar, VSpacer,
};
