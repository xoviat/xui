//! A declarative layer: declare a widget tree, build it once, look
//! handles up by name — xui's counterpart to walk's `declarative`
//! package.
//!
//! The valuable part of walk's design is ported: tree-shaped
//! construction with a clean split between *declaring* a UI and
//! *running* it, and named, typed handle lookup as the replacement
//! for walk's `AssignTo` pointers. The deliberately left behind
//! parts are walk's Go-reflection machinery: string-named
//! properties, deferred initialization, and the expression/binding
//! system — those need a typed property model xui does not have yet.
//!
//! The `Child` enum covers xui's basic widget set: the declared
//! layer is a typed convenience for ordinary forms, not a claim
//! of full widget parity. Anything else — a future `WebView`, an
//! application's own control — builds through [`CustomChild`]
//! (`Child::Custom`) or straight through the widget API after
//! `build`.
//!
//! Events attach **after** `build`, which handles forward and
//! cross-widget references naturally:
//!
//! ```no_run
//! use xui::declarative as d;
//! use xui::Size96;
//!
//! let ui = d::MainWindow::new("Hello")
//!     .size(Size96::new(480, 240))
//!     .layout(d::Layout::vbox())
//!     .children(vec![
//!         d::Label::new("status", "Hello, xui!").into(),
//!         d::PushButton::new("go", "Click me").into(),
//!     ])
//!     .build()?;
//!
//! let status = ui.label("status")?;
//! ui.push_button("go")?.on_clicked(move || {
//!     let _ = status.set_text("Clicked!");
//! });
//!
//! ui.run()?;
//! # Ok::<(), xui::Error>(())
//! ```
//!
//! On any build error the partially built root is dropped, which
//! destroys the descendants through the ownership tree (there is an
//! explicit rollback test), and the name map goes with the failed
//! build — nothing is registered twice or left behind.

use std::collections::HashMap;
use std::rc::Rc;

use crate::canvas::PaintFunc;
use crate::core::{Container, Core, Kind, Widget};
use crate::error::{Error, Result};
use crate::geometry::{Alignment2D, Margins, Size, Size96};
use crate::layout::{BoxLayout, Orientation};

// The runtime handles share their names with the declarations in
// this module, so they are referenced through `_runtime` aliases
// (at the bottom of the file).

/// A box layout declaration: orientation plus optional dressing.
///
/// Unset fields keep [`BoxLayout`]'s defaults (walk's default
/// margins and spacing); builder methods set them explicitly, so a
/// meaningful zero is just `margins(Margins::new(0, 0, 0, 0))` —
/// no zero-flags like walk's `MarginsZero`.
#[derive(Clone, Debug)]
pub struct Layout {
    orientation: Orientation,
    margins: Option<Margins>,
    spacing: Option<i32>,
    alignment: Option<Alignment2D>,
}

impl Layout {
    /// A left-to-right box.
    pub fn hbox() -> Self {
        Self {
            orientation: Orientation::Horizontal,
            margins: None,
            spacing: None,
            alignment: None,
        }
    }

    /// A top-to-bottom box.
    pub fn vbox() -> Self {
        Self {
            orientation: Orientation::Vertical,
            margins: None,
            spacing: None,
            alignment: None,
        }
    }

    /// Sets the margins (1/96 inch units, like [`BoxLayout`]).
    pub fn margins(mut self, margins: Margins) -> Self {
        self.margins = Some(margins);
        self
    }

    /// Sets the spacing between children (1/96 inch units).
    pub fn spacing(mut self, spacing: i32) -> Self {
        self.spacing = Some(spacing);
        self
    }

    /// Sets the container's default child alignment.
    pub fn alignment(mut self, alignment: Alignment2D) -> Self {
        self.alignment = Some(alignment);
        self
    }

    fn build(&self) -> Result<BoxLayout> {
        let layout = match self.orientation {
            Orientation::Horizontal => BoxLayout::horizontal(),
            Orientation::Vertical => BoxLayout::vertical(),
        };
        if let Some(margins) = self.margins {
            layout.set_margins(margins);
        }
        if let Some(spacing) = self.spacing {
            layout.set_spacing(spacing)?;
        }
        if let Some(alignment) = self.alignment {
            layout.set_alignment(alignment);
        }
        Ok(layout)
    }
}

/// Common properties every declaration can carry. Each is optional:
/// unset means "leave the widget's default alone", and the values
/// are applied by one helper after construction.
#[derive(Clone, Copy, Debug, Default)]
pub struct WidgetOptions {
    pub visible: Option<bool>,
    pub enabled: Option<bool>,
    /// Minimum size (zero means no minimum, as everywhere else).
    pub min_size: Option<Size>,
    /// Maximum size (zero means no maximum).
    pub max_size: Option<Size>,
    pub alignment: Option<Alignment2D>,
    /// Box stretch factor (must be >= 1); applied after the parent
    /// has its layout.
    pub stretch_factor: Option<i32>,
}

/// The consuming builder methods every declaration gets for the
/// common [`WidgetOptions`].
macro_rules! options_accessors {
    ($($ty:ty),* $(,)?) => {
        $(
            impl $ty {
                /// Sets whether the widget is visible.
                pub fn visible(mut self, visible: bool) -> Self {
                    self.options.visible = Some(visible);
                    self
                }

                /// Sets whether the widget is enabled.
                pub fn enabled(mut self, enabled: bool) -> Self {
                    self.options.enabled = Some(enabled);
                    self
                }

                /// Sets the minimum size in native pixels (zero
                /// means no minimum).
                pub fn min_size(mut self, min_size: Size) -> Self {
                    self.options.min_size = Some(min_size);
                    self
                }

                /// Sets the maximum size in native pixels (zero
                /// means no maximum).
                pub fn max_size(mut self, max_size: Size) -> Self {
                    self.options.max_size = Some(max_size);
                    self
                }

                /// Sets the child's alignment within its box.
                pub fn alignment(mut self, alignment: Alignment2D) -> Self {
                    self.options.alignment = Some(alignment);
                    self
                }

                /// Sets the box stretch factor (>= 1).
                pub fn stretch_factor(mut self, factor: i32) -> Self {
                    self.options.stretch_factor = Some(factor);
                    self
                }
            }
        )*
    };
}

/// The top-level declaration: a window with a title, an optional
/// size and box layout, and children. Built by
/// [`build`](MainWindow::build), which owns the result.
pub struct MainWindow {
    title: String,

    size: Option<Size96>,
    layout: Option<Layout>,
    children: Vec<Child>,
}

impl MainWindow {
    /// Declares a main window with the given title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            size: None,
            layout: None,
            children: Vec::new(),
        }
    }

    /// Sets the window size (outer size in 1/96 inch units,
    /// [`Size96`] — walk's declarative `Size`;
    /// forwarded to `MainWindow::set_size`).
    pub fn size(mut self, size: Size96) -> Self {
        self.size = Some(size);
        self
    }

    /// Sets the window's box layout.
    pub fn layout(mut self, layout: Layout) -> Self {
        self.layout = Some(layout);
        self
    }

    /// Adds one child declaration.
    pub fn child(mut self, child: impl Into<Child>) -> Self {
        self.children.push(child.into());
        self
    }

    /// Adds child declarations in order.
    pub fn children(mut self, children: Vec<Child>) -> Self {
        self.children = children;
        self
    }

    /// Builds the declared tree: creates the window and every
    /// descendant, applies all properties and names, and returns the
    /// handles. The window stays invisible until [`BuiltUi::run`].
    ///
    /// On any error the partially built tree is dropped — native
    /// windows and the name map with it — so a failed build leaves
    /// nothing behind to collide with the next attempt.
    pub fn build(self) -> Result<BuiltUi> {
        let mut ctx = BuildContext::default();
        let window = MainWindow_runtime::new()?;
        window.set_title(&self.title)?;
        if let Some(size) = self.size {
            window.set_size(size);
        }
        if let Some(layout_decl) = self.layout.as_ref() {
            window.set_layout(layout_decl.build()?);
        }
        for child in self.children {
            child.build_into(&window, &mut ctx)?;
        }
        Ok(BuiltUi {
            window,
            handles: ctx.handles,
        })
    }
}

/// A container declaration: a named composite with an optional box
/// layout, common options, and children.
pub struct Composite {
    name: String,
    layout: Option<Layout>,
    options: WidgetOptions,
    children: Vec<Child>,
}

impl Composite {
    /// Declares a composite with the given lookup name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            layout: None,
            options: WidgetOptions::default(),
            children: Vec::new(),
        }
    }

    /// Sets the composite's box layout.
    pub fn layout(mut self, layout: Layout) -> Self {
        self.layout = Some(layout);
        self
    }

    /// Adds one child declaration.
    pub fn child(mut self, child: impl Into<Child>) -> Self {
        self.children.push(child.into());
        self
    }

    /// Adds child declarations in order.
    pub fn children(mut self, children: Vec<Child>) -> Self {
        self.children = children;
        self
    }
}

options_accessors!(Composite);

/// A group box declaration: a titled container (the box's chrome
/// and layout inset come from the widget itself).
pub struct GroupBox {
    name: String,
    title: String,
    layout: Option<Layout>,
    options: WidgetOptions,
    children: Vec<Child>,
}

impl GroupBox {
    /// Declares a group box with the given lookup name and title.
    pub fn new(name: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            title: title.into(),
            layout: None,
            options: WidgetOptions::default(),
            children: Vec::new(),
        }
    }

    /// Sets the group box's box layout.
    pub fn layout(mut self, layout: Layout) -> Self {
        self.layout = Some(layout);
        self
    }

    /// Adds one child declaration.
    pub fn child(mut self, child: impl Into<Child>) -> Self {
        self.children.push(child.into());
        self
    }

    /// Adds child declarations in order.
    pub fn children(mut self, children: Vec<Child>) -> Self {
        self.children = children;
        self
    }
}

options_accessors!(GroupBox);

/// A label declaration.
pub struct Label {
    name: String,
    text: String,
    options: WidgetOptions,
}

impl Label {
    /// Declares a label with the given lookup name and text.
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
            options: WidgetOptions::default(),
        }
    }
}

options_accessors!(Label);

/// A push button declaration.
pub struct PushButton {
    name: String,
    text: String,
    options: WidgetOptions,
}

impl PushButton {
    /// Declares a push button with the given lookup name and text.
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
            options: WidgetOptions::default(),
        }
    }
}

options_accessors!(PushButton);

/// A line edit declaration.
pub struct LineEdit {
    name: String,
    text: String,
    options: WidgetOptions,
}

impl LineEdit {
    /// Declares a line edit with the given lookup name and initial
    /// text.
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
            options: WidgetOptions::default(),
        }
    }
}

options_accessors!(LineEdit);

/// A multiline text edit declaration.
pub struct TextEdit {
    name: String,
    text: String,
    compact_height: bool,
    read_only: bool,
    options: WidgetOptions,
}

impl TextEdit {
    /// Declares a multiline text edit with the given lookup name
    /// and initial text.
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
            compact_height: false,
            read_only: false,
            options: WidgetOptions::default(),
        }
    }

    /// Sets compact height: the height follows the wrapped text
    /// instead of filling the box.
    pub fn compact_height(mut self, compact: bool) -> Self {
        self.compact_height = compact;
        self
    }

    /// Sets the read-only state.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

options_accessors!(TextEdit);

/// A check box declaration.
pub struct CheckBox {
    name: String,
    text: String,
    options: WidgetOptions,
}

impl CheckBox {
    /// Declares a check box with the given lookup name and text.
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
            options: WidgetOptions::default(),
        }
    }
}

options_accessors!(CheckBox);

/// A radio button declaration. Consecutive radio buttons in the
/// same parent form one group, exactly as when built imperatively.
pub struct RadioButton {
    name: String,
    text: String,
    options: WidgetOptions,
}

impl RadioButton {
    /// Declares a radio button with the given lookup name and text.
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
            options: WidgetOptions::default(),
        }
    }
}

options_accessors!(RadioButton);

/// A progress bar declaration.
pub struct ProgressBar {
    name: String,
    range: Option<(i32, i32)>,
    value: Option<i32>,
    options: WidgetOptions,
}

impl ProgressBar {
    /// Declares a progress bar with the given lookup name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            range: None,
            value: None,
            options: WidgetOptions::default(),
        }
    }

    /// Sets the range (minimum and maximum).
    pub fn range(mut self, min: i32, max: i32) -> Self {
        self.range = Some((min, max));
        self
    }

    /// Sets the current value.
    pub fn value(mut self, value: i32) -> Self {
        self.value = Some(value);
        self
    }
}

options_accessors!(ProgressBar);

/// A slider declaration.
pub struct Slider {
    name: String,
    orientation: Orientation,
    range: Option<(i32, i32)>,
    value: Option<i32>,
    options: WidgetOptions,
}

impl Slider {
    /// Declares a horizontal slider with the given lookup name.
    pub fn new(name: impl Into<String>) -> Self {
        Self::with_orientation(name, Orientation::Horizontal)
    }

    /// Declares a slider with the given orientation.
    pub fn with_orientation(name: impl Into<String>, orientation: Orientation) -> Self {
        Self {
            name: name.into(),
            orientation,
            range: None,
            value: None,
            options: WidgetOptions::default(),
        }
    }

    /// Sets the range (minimum and maximum).
    pub fn range(mut self, min: i32, max: i32) -> Self {
        self.range = Some((min, max));
        self
    }

    /// Sets the current value.
    pub fn value(mut self, value: i32) -> Self {
        self.value = Some(value);
        self
    }
}

options_accessors!(Slider);

/// A self-drawn widget declaration; the paint callback runs after
/// build, on every repaint, exactly like the imperative
/// [`CustomWidget`](crate::CustomWidget).
pub struct CustomWidgetDecl {
    name: String,
    paint: PaintFunc,
    options: WidgetOptions,
}

impl CustomWidgetDecl {
    /// Declares a self-drawn widget with the given lookup name.
    pub fn new(
        name: impl Into<String>,
        paint: impl Fn(&mut crate::Canvas, crate::geometry::Rectangle) + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            paint: Box::new(paint),
            options: WidgetOptions::default(),
        }
    }
}

options_accessors!(CustomWidgetDecl);

/// An application-defined child — the object-safe escape hatch
/// that keeps [`Child`] open-ended (REVIEW: extension point).
/// Build anything a [`Container`] accepts: future xui widgets and
/// application-specific controls join the declared layer without
/// a new variant. The common [`WidgetOptions`] do not apply (the
/// builder applies what it needs itself), and custom children
/// carry no `name`, so they are not registered for lookup.
pub trait CustomChild {
    /// Builds this child under `parent`.
    fn build_child(self: Box<Self>, parent: &dyn Container) -> Result<()>;
}

/// A child of a container declaration: the set of declarations
/// that can nest, covering xui's basic widget set — a typed
/// convenience for ordinary forms, not a claim of full widget
/// parity (walk reflects over an open property set instead).
/// Each built-in has a `From` implementation, so `.into()` turns
/// a declaration into a child; everything else builds through
/// [`Child::Custom`].
pub enum Child {
    Composite(Composite),
    GroupBox(GroupBox),
    Label(Label),
    PushButton(PushButton),
    LineEdit(LineEdit),
    TextEdit(TextEdit),
    CheckBox(CheckBox),
    RadioButton(RadioButton),
    ProgressBar(ProgressBar),
    Slider(Slider),
    CustomWidget(CustomWidgetDecl),
    /// An application-defined child (see [`CustomChild`]).
    Custom(Box<dyn CustomChild>),
}

macro_rules! child_from {
    ($($from:ty => $variant:ident),* $(,)?) => {
        $(
            impl From<$from> for Child {
                fn from(decl: $from) -> Self {
                    Child::$variant(decl)
                }
            }
        )*
    };
}

child_from! {
    Composite => Composite,
    GroupBox => GroupBox,
    Label => Label,
    PushButton => PushButton,
    LineEdit => LineEdit,
    TextEdit => TextEdit,
    CheckBox => CheckBox,
    RadioButton => RadioButton,
    ProgressBar => ProgressBar,
    Slider => Slider,
    CustomWidgetDecl => CustomWidget,
}

impl Child {
    /// Builds this child under `parent`, recording names in `ctx`.
    /// The stretch factor is applied through the parent's box
    /// layout, which must already exist (spec: containers get their
    /// layout before their children).
    fn build_into(self, parent: &dyn Container, ctx: &mut BuildContext) -> Result<()> {
        match self {
            Child::Composite(decl) => {
                let runtime = Composite_runtime::new(parent)?;
                if let Some(layout_decl) = decl.layout.as_ref() {
                    runtime.set_layout(layout_decl.build()?);
                }
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
                for child in decl.children {
                    child.build_into(&runtime, ctx)?;
                }
            }
            Child::GroupBox(decl) => {
                let runtime = GroupBox_runtime::new(parent)?;
                runtime.set_title(&decl.title)?;
                if let Some(layout_decl) = decl.layout.as_ref() {
                    runtime.set_layout(layout_decl.build()?);
                }
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
                for child in decl.children {
                    child.build_into(&runtime, ctx)?;
                }
            }
            Child::Label(decl) => {
                let runtime = Label_runtime::new(parent)?;
                runtime.set_text(&decl.text)?;
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
            }
            Child::PushButton(decl) => {
                let runtime = PushButton_runtime::new(parent)?;
                runtime.set_text(&decl.text)?;
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
            }
            Child::LineEdit(decl) => {
                let runtime = LineEdit_runtime::new(parent)?;
                runtime.set_text(&decl.text)?;
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
            }
            Child::TextEdit(decl) => {
                let runtime = TextEdit_runtime::new(parent)?;
                runtime.set_text(&decl.text)?;
                runtime.set_compact_height(decl.compact_height);
                if decl.read_only {
                    runtime.set_read_only(true)?;
                }
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
            }
            Child::CheckBox(decl) => {
                let runtime = CheckBox_runtime::new(parent)?;
                runtime.set_text(&decl.text)?;
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
            }
            Child::RadioButton(decl) => {
                let runtime = RadioButton_runtime::new(parent)?;
                runtime.set_text(&decl.text)?;
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
            }
            Child::ProgressBar(decl) => {
                let runtime = ProgressBar_runtime::new(parent)?;
                if let Some((min, max)) = decl.range {
                    runtime.set_range(min, max);
                }
                if let Some(value) = decl.value {
                    runtime.set_value(value);
                }
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
            }
            Child::Slider(decl) => {
                let runtime = Slider_runtime::with_orientation(parent, decl.orientation)?;
                if let Some((min, max)) = decl.range {
                    runtime.set_range(min, max);
                }
                if let Some(value) = decl.value {
                    runtime.set_value(value);
                }
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
            }
            Child::CustomWidget(decl) => {
                let runtime = CustomWidget_runtime::new(parent, decl.paint)?;
                apply_options(&runtime, &decl.options, parent)?;
                ctx.insert(&decl.name, runtime.core().clone())?;
            }
            Child::Custom(child) => {
                child.build_child(parent)?;
            }
        }
        Ok(())
    }
}

/// Names recorded during one build; unknown names and type
/// mismatches surface at lookup time as errors, not panics.
#[derive(Default)]
struct BuildContext {
    handles: HashMap<String, Rc<Core>>,
}

impl BuildContext {
    fn insert(&mut self, name: &str, core: Rc<Core>) -> Result<()> {
        if self.handles.contains_key(name) {
            return Err(Error::Invalid(format!(
                "duplicate name {name:?} in the declared tree"
            )));
        }
        // The name is also the widget's settings key (walk's
        // Name property), so it lives on the core too.
        *core.name.borrow_mut() = name.to_string();
        self.handles.insert(name.to_owned(), core);
        Ok(())
    }
}

/// Applies the common options; the stretch factor goes through the
/// parent's box layout, which must already exist.
fn apply_options<W: Widget>(
    widget: &W,
    options: &WidgetOptions,
    parent: &dyn Container,
) -> Result<()> {
    if let Some(visible) = options.visible {
        widget.set_visible(visible);
    }
    if let Some(enabled) = options.enabled {
        widget.set_enabled(enabled);
    }
    if options.min_size.is_some() || options.max_size.is_some() {
        widget.set_min_max_size(
            options.min_size.unwrap_or_default(),
            options.max_size.unwrap_or_default(),
        );
    }
    if let Some(alignment) = options.alignment {
        widget.set_alignment(alignment);
    }
    if let Some(factor) = options.stretch_factor
        && let Some(layout) = parent.layout()
    {
        // Applied after the child exists, as the spec requires;
        // BoxLayout relayouts on stretch changes.
        layout.set_stretch_factor(widget, factor)?;
    }
    Ok(())
}

/// A built declarative tree: owns the main window and provides
/// checked, typed handle lookup by name — the Rust replacement for
/// walk's `AssignTo` pointers.
pub struct BuiltUi {
    window: MainWindow_runtime,
    handles: HashMap<String, Rc<Core>>,
}

impl BuiltUi {
    /// Looks the widget up by name and checks its kind.
    fn get(&self, name: &str, kind: Kind) -> Result<Rc<Core>> {
        let core = self.handles.get(name).ok_or_else(|| {
            Error::Invalid(format!("no widget named {name:?} in the built tree"))
        })?;
        if core.kind != kind {
            return Err(Error::Invalid(format!(
                "widget {name:?} is a {:?}, not a {kind:?}",
                core.kind
            )));
        }
        Ok(core.clone())
    }

    /// Runs the window's message loop until it closes; returns the
    /// exit code.
    pub fn run(&self) -> Result<i32> {
        self.window.run()
    }

    /// Installs a menu bar on the built window (the declarative
    /// declarations have no menu property; menus build through
    /// their own API).
    pub fn set_menu(&self, menu: &crate::menu::MenuBar) -> Result<()> {
        self.window.set_menu(menu)
    }
}

/// The typed lookup accessors; each maps to the runtime handle it
/// expects and errors on a name or kind mismatch.
macro_rules! lookup_accessors {
    ($($fn_name:ident => $kind:ident -> $handle:ty),* $(,)?) => {
        impl BuiltUi {
            $(
                /// Looks the widget up by name, checking its kind.
                pub fn $fn_name(&self, name: &str) -> Result<$handle> {
                    Ok(<$handle>::from_core(self.get(name, Kind::$kind)?))
                }
            )*
        }
    };
}

lookup_accessors! {
    composite => Composite -> Composite_runtime,
    group_box => GroupBox -> GroupBox_runtime,
    label => Label -> Label_runtime,
    push_button => PushButton -> PushButton_runtime,
    line_edit => LineEdit -> LineEdit_runtime,
    text_edit => TextEdit -> TextEdit_runtime,
    check_box => CheckBox -> CheckBox_runtime,
    radio_button => RadioButton -> RadioButton_runtime,
    progress_bar => ProgressBar -> ProgressBar_runtime,
    slider => Slider -> Slider_runtime,
    custom_widget => CustomWidget -> CustomWidget_runtime,
}

// The runtime handles are tuple structs whose fields are private to
// their widgets module, so the lookup accessors need constructors.
// They live here to keep the declarative wiring in one place; each
// is the same one-liner the widgets could grow themselves later.
impl Composite_runtime {
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        Composite_runtime(core)
    }
}

impl GroupBox_runtime {
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        GroupBox_runtime(core)
    }
}

impl Label_runtime {
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        Label_runtime(core)
    }
}

impl PushButton_runtime {
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        PushButton_runtime(core)
    }
}

impl LineEdit_runtime {
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        LineEdit_runtime(core)
    }
}

impl TextEdit_runtime {
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        TextEdit_runtime(core)
    }
}

impl CheckBox_runtime {
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        CheckBox_runtime(core)
    }
}

impl ProgressBar_runtime {
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        ProgressBar_runtime(core)
    }
}

impl Slider_runtime {
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        Slider_runtime(core)
    }
}

impl CustomWidget_runtime {
    pub(crate) fn from_core(core: Rc<Core>) -> Self {
        CustomWidget_runtime(core)
    }
}

// Aliases: the declarations and the runtime handles share names, so
// inside this module the runtime types are referenced through these
// aliases. (The `use` at the top imports the declarations' own
// names.)
use crate::widgets::CheckBox as CheckBox_runtime;
use crate::widgets::Composite as Composite_runtime;
use crate::widgets::CustomWidget as CustomWidget_runtime;
use crate::widgets::GroupBox as GroupBox_runtime;
use crate::widgets::Label as Label_runtime;
use crate::widgets::LineEdit as LineEdit_runtime;
use crate::widgets::TextEdit as TextEdit_runtime;
use crate::widgets::MainWindow as MainWindow_runtime;
use crate::widgets::ProgressBar as ProgressBar_runtime;
use crate::widgets::PushButton as PushButton_runtime;
use crate::widgets::RadioButton as RadioButton_runtime;
use crate::widgets::Slider as Slider_runtime;

/// The declarative macro: tree-shaped sugar over the declaration
/// builders. It only generates the same declaration values and
/// builder calls — there is no second API, and `.build()` stays
/// outside the macro so fallibility, handle lookup and cleanup
/// remain visible (the review's rule for this DSL).
///
/// Each item is `Type(args)` with optional `key: value` properties
/// (the keys are the declaration's builder methods: `size`,
/// `layout`, `enabled`, `stretch_factor`, ...). Nesting uses the
/// `children` property with a `vec` of `d!` items, which keeps the
/// property grammar uniform and macro_rules unambiguous:
/// `children: vec![d!(Label("s", "hi")), ...]`.
///
/// ```no_run
/// use xui::declarative as d;
/// use xui::d;
/// use xui::Size96;
///
/// let ui = xui::d! {
///     MainWindow("Hello") {
///         size: Size96::new(480, 240),
///         layout: d::Layout::vbox(),
///         children: vec![
///             d!(Label("status", "Hello, xui!")).into(),
///             d!(PushButton("go", "Click me")).into(),
///         ],
///     }
/// }.build()?;
/// # Ok::<(), xui::Error>(())
/// ```
#[macro_export]
macro_rules! d {
    // A single declaration with optional properties (the braced
    // group arrives as one token tree).
    ($name:ident ( $($args:expr),* $(,)? ) $($props:tt)*) => {
        $crate::d!(@item $name, ($($args),*), ($($props)*))
    };

    // Dispatch on the declaration type — one arm per type, each
    // naming only its constructor.
    (@item $name:ident, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@ctor $name, ($($args),*), ($($props)*))
    };
    (@ctor MainWindow, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::MainWindow::new($($args),*), $($props)*)
    };
    (@ctor Composite, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::Composite::new($($args),*), $($props)*)
    };
    (@ctor GroupBox, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::GroupBox::new($($args),*), $($props)*)
    };
    (@ctor Label, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::Label::new($($args),*), $($props)*)
    };
    (@ctor PushButton, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::PushButton::new($($args),*), $($props)*)
    };
    (@ctor LineEdit, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::LineEdit::new($($args),*), $($props)*)
    };
    (@ctor TextEdit, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::TextEdit::new($($args),*), $($props)*)
    };
    (@ctor CheckBox, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::CheckBox::new($($args),*), $($props)*)
    };
    (@ctor RadioButton, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::RadioButton::new($($args),*), $($props)*)
    };
    (@ctor ProgressBar, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::ProgressBar::new($($args),*), $($props)*)
    };
    (@ctor Slider, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::Slider::new($($args),*), $($props)*)
    };
    (@ctor CustomWidget, ($($args:expr),*), ($($props:tt)*)) => {
        $crate::d!(@chain $crate::declarative::CustomWidgetDecl::new($($args),*), $($props)*)
    };

    // Chain the property builder calls: one flat arm (no
    // recursion), applying `.key(value)` in order. `children` must
    // come last, preceded by a comma — the macro's one syntactic
    // rule. The braces around the property block are unwrapped
    // first.
    (@chain $base:expr,) => {
        $base
    };
    (@chain $base:expr, { $($inner:tt)* }) => {
        $crate::d!(@chain $base, $($inner)*)
    };
    (@chain $base:expr, $( $key:ident : $value:expr ),* $(,)?) => {
        $base $(.$key($value))*
    };
}

#[cfg(test)]
mod d_macro_tests {
    #[test]
    fn bare_item() {
        let _ = crate::d!(Label("a", "b"));
    }

    #[test]
    fn one_prop() {
        let _ = crate::d!(Label("a", "b") { enabled: false });
    }

    #[test]
    fn two_bool_props() {
        let _ = crate::d!(Label("a", "b") { enabled: false, visible: true });
    }

    #[test]
    fn numeric_prop() {
        let _ = crate::d!(Label("a", "b") { stretch_factor: 2 });
    }

    #[test]
    fn bool_then_numeric() {
        let _ = crate::d!(Label("a", "b") { enabled: false, stretch_factor: 2 });
    }

    #[test]
    fn nested_children() {
        let _ = crate::d!(Composite("panel") {
            layout: crate::declarative::Layout::hbox(),
            children: vec![
                crate::d!(Label("inner", "x")).into(),
                crate::d!(PushButton("b", "b")).into(),
            ],
        });
    }

    #[test]
    fn every_declaration_type() {
        let _ = crate::d!(MainWindow("t") {
            children: vec![
                crate::d!(GroupBox("g", "group")).into(),
                crate::d!(LineEdit("e", "text")).into(),
                crate::d!(TextEdit("t2", "multi")).into(),
                crate::d!(CheckBox("c", "c")).into(),
                crate::d!(RadioButton("r", "r")).into(),
                crate::d!(ProgressBar("p")).into(),
                crate::d!(Slider("s")).into(),
                crate::d!(CustomWidget("w", |_canvas, _bounds| {})).into(),
            ],
        });
    }
}
