//! The cross-backend UI scenario (independent assessment item 5):
//! every backend's UI test builds the same nested tree, applies the
//! same visibility and enablement changes, and verifies the same
//! events.
//!
//! The tree and the event expectations live here so all backends
//! build and check the same thing; each backend drives and observes
//! with the tools it has:
//!
//! * **Windows** (`tests/ui_windows.rs`): portable calls happen in
//!   the fixture on the UI thread — widget handles must not leave that
//!   thread — and the test thread asserts through native window
//!   state and raw messages. The visibility/enablement steps are
//!   therefore one-way, applied before the window shows, so the
//!   first layout already reflects them.
//! * **Linux** (`tests/ui_linux.rs`): the whole scenario, including
//!   the hide/show round trips, runs through the portable API inside
//!   the GTK loop; its results join the step's condition instead of
//!   panicking in the callback.
//! * **macOS** (`tests/ui_macos.rs`): not run yet — that test still
//!   checks only initial text and bounds. The gap is a stage limit,
//!   recorded here and in the README's support matrix.
//!
//! The scenario's events are the pair both platforms can drive: a
//! line edit's text (`WM_SETTEXT`/`EN_CHANGE` on Windows, the
//! portable setter on GTK) and a check box's state (`BM_CLICK` on
//! Windows, the portable setter on GTK).

// Whichever backend's test compiles uses a different subset of this
// module (Windows never reads the round-trip fields, macOS does not
// run the scenario yet — see the module docs), so the whole file is
// exempt from the dead-code lint rather than each platform's view of
// it being faked.
#![allow(dead_code)]

use std::rc::Rc;

use xui::{BoxLayout, CheckBox, Composite, Container, Label, LineEdit, PushButton};

/// What one full drive of the scenario's events records, in order.
pub const EXPECTED_EVENTS: &str = "text;check;";

/// The scenario's tree: `outer` (vertical box) contains `inner`
/// (horizontal box: `nested_label` + `edit`) followed by `button`
/// and `checkbox`.
pub struct NestedScenario {
    pub outer: Composite,
    pub inner: Composite,
    pub nested_label: Label,
    pub edit: LineEdit,
    pub button: PushButton,
    pub checkbox: CheckBox,
}

/// Builds the nested tree under `parent` and attaches the scenario's
/// event handlers, each appending its token to `sink`. The sink runs
/// on the UI thread like every handler, so the caller decides where
/// the tokens go: a label on Windows (readable from the test thread
/// with `WM_GETTEXT`), an `Rc<RefCell<String>>` on Linux. Text set
/// during construction happens before the handlers attach, so it
/// records nothing.
pub fn build_nested_scenario(
    parent: &dyn Container,
    sink: impl Fn(&str) + 'static,
) -> NestedScenario {
    let sink: Rc<dyn Fn(&str)> = Rc::new(sink);

    let outer = Composite::new(parent).expect("scenario: outer composite");
    outer.set_layout(BoxLayout::vertical());

    let inner = Composite::new(&outer).expect("scenario: inner composite");
    inner.set_layout(BoxLayout::horizontal());

    let nested_label = Label::new(&inner).expect("scenario: nested label");
    nested_label
        .set_text("nested")
        .expect("scenario: nested label text");
    let edit = LineEdit::new(&inner).expect("scenario: edit");
    edit.set_text("probe").expect("scenario: edit text");

    let button = PushButton::new(&outer).expect("scenario: button");
    button.set_text("go").expect("scenario: button text");
    let checkbox = CheckBox::new(&outer).expect("scenario: checkbox");
    checkbox.set_text("flag").expect("scenario: checkbox text");

    {
        let s = sink.clone();
        edit.on_text_changed(move || s("text;"));
        let s = sink.clone();
        checkbox.on_checked_changed(move || s("check;"));
    }

    NestedScenario {
        outer,
        inner,
        nested_label,
        edit,
        button,
        checkbox,
    }
}
