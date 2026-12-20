//! End-to-end test for the GTK backend: runs a small xui application
//! on its own thread with its own message loop and verifies, from
//! inside that loop once the window is mapped, that the window
//! showed, that walk's layout gave the children their bounds, that
//! the line edit and the check box carry their state, and that the
//! programmatic changes raised their events exactly once (recorded
//! in a log by handlers attached before the changes). Finally,
//! `Application::exit` must end the loop with the right code.
//!
//! The check retries for a few seconds (the first frame can be slow
//! on a software-rendered runner) and, when it gives up, forces one
//! layout pass to distinguish a silent resize hook from a broken
//! layout in its failure message.
//!
//! Runs under `xvfb-run` in CI (see `.github/workflows/ci.yml`).
//! User clicks are driven by the Windows UI test; they are not
//! reachable portably from here yet.

#![cfg(target_os = "linux")]

mod support;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{
    AccRole, AccState, Alignment2D, Application, BoxLayout, CheckBox, Color, Container,
    CustomWidget, GroupBox, Label, LineEdit, MainWindow, PaintMode, ProgressBar, PushButton,
    RadioButton, Rectangle, Size96, Slider, Widget,
};

/// Shared state of the in-loop check.
struct Check {
    tx: mpsc::Sender<Option<String>>,
    mw: MainWindow,
    label: Label,
    button: PushButton,
    edit: LineEdit,
    checkbox: CheckBox,
    progress: ProgressBar,
    slider: Slider,
    group: GroupBox,
    inner: Label,
    radio1: RadioButton,
    radio2: RadioButton,
    /// The cross-backend nested scenario (support::scenario), the
    /// same tree the Windows UI test builds.
    scenario: support::scenario::NestedScenario,
    /// The self-drawn widget and its frame counter.
    custom: CustomWidget,
    paints: Rc<Cell<u32>>,
    /// Events raised by the program's own changes, in order.
    log: Rc<RefCell<String>>,
    attempts: Cell<u32>,
}

/// Schedules one check pass on the application's main loop.
fn schedule(state: Rc<Check>) {
    let state = state.clone();
    let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), move || step(&state));
}

fn step(state: &Rc<Check>) -> gtk4::glib::ControlFlow {
    // The visibility round trips and the enablement cycle run on
    // every pass and end restored, so retries repeat safely; their
    // outcome joins `ok` below (a panic in this callback must not
    // cross the FFI boundary).
    let before = state.scenario.button.bounds();
    state.scenario.inner.set_visible(false);
    let hidden = state.scenario.button.bounds();
    state.scenario.inner.set_visible(true);
    let restored = state.scenario.button.bounds();
    let container_visibility =
        before.height > 0 && hidden.y < before.y && restored == before;

    let edit_before = state.scenario.edit.bounds();
    state.scenario.nested_label.set_visible(false);
    let edit_hidden = state.scenario.edit.bounds();
    state.scenario.nested_label.set_visible(true);
    let edit_restored = state.scenario.edit.bounds();
    let leaf_visibility =
        edit_before.x > 0 && edit_hidden.x < edit_before.x && edit_restored == edit_before;

    state.scenario.button.set_enabled(false);
    let button_disabled = !state.scenario.button.enabled();
    state.scenario.button.set_enabled(true);
    state.scenario.outer.set_enabled(false);
    let recursive_disabled = !state.scenario.inner.enabled() && !state.scenario.button.enabled();
    state.scenario.outer.set_enabled(true);
    let reenabled = state.scenario.inner.enabled() && state.scenario.button.enabled();

    let scenario_ok = container_visibility
        && leaf_visibility
        && button_disabled
        && recursive_disabled
        && reenabled;

    // The self-drawn widget painted at least once (GTK draws on
    // map), and the setters the fixture ran read back. GTK has no
    // pixel to sample portably, so the callback and the API are
    // what this backend observes — Windows samples pixels.
    let custom_ok = state.paints.get() > 0
        && state.custom.paint_mode() == PaintMode::Buffered
        && state.custom.invalidates_on_resize();

    let lb = state.label.bounds();
    let bb = state.button.bounds();
    let ok = state.label.text() == "before"
        && state.edit.text() == "input"
        && state.checkbox.checked()
        && state.progress.value() == 40
        && state.slider.value() == 30
        && state.slider.min_value() == 0
        && state.slider.max_value() == 50
        // The group box title round-trips and its children are laid
        // out below the header (walk's compositePos).
        && state.group.title() == "group"
        && state.inner.text() == "inner"
        && state.inner.bounds().y >= 8
        // The group dance: checking the second radio unchecked the
        // first and published exactly one event for it.
        && !state.radio1.checked()
        && state.radio2.checked()
        && state.log.borrow().as_str()
            == format!(
                "text;check;value;uncheck;{}",
                support::scenario::EXPECTED_EVENTS
            )
        && scenario_ok
        && custom_ok
        && lb.width > 0
        && lb.height > 0
        && bb.width > 0
        && bb.height > 0
        && bb.y > lb.y;

    if ok {
        let _ = state.tx.send(None);
        Application::get().exit(0);
        return gtk4::glib::ControlFlow::Break;
    }

    if state.attempts.get() >= 10 {
        // About five seconds have passed. Force one layout pass to
        // distinguish a resize hook that never ran from a layout
        // that computes garbage either way.
        state.mw.set_layout(BoxLayout::vertical());
        let message = format!(
            "visible={} label={:?} edit={:?} checked={} progress={} slider={} ({},{}) \
             group={:?} inner={:?} (y={}) radios={}/{} log={:?} | \
             scenario vis={container_visibility}/{leaf_visibility} \
             enable={button_disabled}/{recursive_disabled}/{reenabled} \
             paints={} | \
             bounds: label={lb:?} button={bb:?} | after forced layout: label={:?} button={:?}",
            state.mw.visible(),
            state.label.text(),
            state.edit.text(),
            state.checkbox.checked(),
            state.progress.value(),
            state.slider.value(),
            state.slider.min_value(),
            state.slider.max_value(),
            state.group.title(),
            state.inner.text(),
            state.inner.bounds().y,
            state.radio1.checked(),
            state.radio2.checked(),
            state.log.borrow(),
            state.paints.get(),
            state.label.bounds(),
            state.button.bounds(),
        );
        let _ = state.tx.send(Some(message));
        Application::get().exit(1);
        return gtk4::glib::ControlFlow::Break;
    }

    state.attempts.set(state.attempts.get() + 1);
    schedule(state.clone());
    gtk4::glib::ControlFlow::Break
}

#[test]
fn form_shows_and_lays_out() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // A panic inside a GTK callback must not unwind across the FFI
    // boundary, so the check reports through a channel instead and
    // the test thread raises the failure after the loop has ended.
    let (tx, rx) = mpsc::channel::<Option<String>>();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 560));
        mw.set_layout(BoxLayout::vertical());

        let label = Label::new(&mw).expect("Label::new");
        label.set_text("before").expect("label.set_text");

        let button = PushButton::new(&mw).expect("PushButton::new");
        button.set_text("click me").expect("button.set_text");

        let log = Rc::new(RefCell::new(String::new()));

        // Handlers first, changes second: each change must be
        // announced exactly once through the portable event.
        let edit = LineEdit::new(&mw).expect("LineEdit::new");
        let log1 = log.clone();
        edit.on_text_changed(move || log1.borrow_mut().push_str("text;"));
        edit.set_text("input").expect("edit.set_text");

        let checkbox = CheckBox::new(&mw).expect("CheckBox::new");
        checkbox.set_text("check").expect("check.set_text");
        let log2 = log.clone();
        checkbox.on_checked_changed(move || log2.borrow_mut().push_str("check;"));
        checkbox.set_checked(true);

        let progress = ProgressBar::new(&mw).expect("ProgressBar::new");
        progress.set_range(0, 100);
        progress.set_value(40);
        // Indeterminate mode: the pulse timer is the state; it
        // is removed again so nothing keeps pulsing after the
        // assertions.
        assert!(!progress.indeterminate(), "starts determinate");
        progress.set_indeterminate(true).expect("set_indeterminate");
        assert!(progress.indeterminate(), "indeterminate after set");
        progress.set_indeterminate(false).expect("unset indeterminate");
        assert!(!progress.indeterminate(), "determinate again");

        let slider = Slider::new(&mw).expect("Slider::new");
        slider.set_range(0, 50);
        let log3 = log.clone();
        slider.on_value_changed(move || log3.borrow_mut().push_str("value;"));
        slider.set_value(30);

        let group = GroupBox::new(&mw).expect("GroupBox::new");
        group.set_title("group").expect("group.set_title");
        let inner = Label::new(&group).expect("inner label");
        inner.set_text("inner").expect("inner.set_text");

        // Consecutive radio buttons form one group. Checking the
        // second unchecks the first, which publishes its own
        // exactly-once event into the log.
        let radio1 = RadioButton::new(&mw).expect("RadioButton::new");
        radio1.set_text("one").expect("radio1.set_text");
        radio1.set_checked(true);
        let log4 = log.clone();
        radio1.on_checked_changed(move || log4.borrow_mut().push_str("uncheck;"));

        let radio2 = RadioButton::new(&mw).expect("RadioButton::new");
        radio2.set_text("two").expect("radio2.set_text");
        radio2.set_checked(true);

        // The cross-backend scenario (support::scenario): the same
        // nested tree and events as the Windows UI test, driven here
        // through the portable API. The construction text is set
        // before the handlers attach; the two changes below record
        // in the shared order.
        let scenario = support::scenario::build_nested_scenario(&mw, {
            let log = log.clone();
            move |token| log.borrow_mut().push_str(token)
        });
        scenario.edit.set_text("hello").expect("scenario edit");
        scenario.checkbox.set_checked(true);

        // The self-drawn widget: fills red and counts frames; the
        // setters run here so the step can read the getters back.
        let paints = Rc::new(Cell::new(0u32));
        let custom = CustomWidget::new(&mw, {
            let paints = paints.clone();
            move |canvas, bounds| {
                canvas.fill_rect(bounds, Color::RED);
                canvas.draw_text(
                    Rectangle::new(
                        bounds.x + 4,
                        bounds.y + 4,
                        (bounds.width - 8).max(0),
                        (bounds.height - 8).max(0),
                    ),
                    "drawn",
                    Color::WHITE,
                    Alignment2D::HCenterVCenter,
                );
                paints.set(paints.get() + 1);
            }
        })
        .expect("CustomWidget::new");
        custom.set_paint_mode(PaintMode::Buffered);
        custom.set_invalidates_on_resize(true);
        custom.invalidate();

        // Accessibility: the portable round-trip with the GTK
        // property push — the name goes through the accessible
        // property, the role through GtkAccessibleRole; states come
        // from the native widget and need no override.
        label
            .set_accessible_name("status label")
            .expect("set_accessible_name");
        assert_eq!(label.accessible_name(), "status label");
        label
            .set_accessible_role(AccRole::STATICTEXT)
            .expect("set_accessible_role");
        assert_eq!(label.accessible_role(), Some(AccRole::STATICTEXT));
        label
            .set_accessible_state(AccState::SELECTED)
            .expect("set_accessible_state");
        assert_eq!(label.accessible_state(), AccState::SELECTED);

        schedule(Rc::new(Check {
            tx,
            mw: mw.clone(),
            label,
            button,
            edit,
            checkbox,
            progress,
            slider,
            group,
            inner,
            radio1,
            radio2,
            scenario,
            custom,
            paints,
            log,
            attempts: Cell::new(0),
        }));

        mw.run().expect("mw.run")
    });

    let exit = app.join().expect("application thread panicked");
    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(Some(failure)) => panic!("{failure}"),
        Ok(None) => {}
        Err(_) => panic!("the check never ran: the window did not map or the loop never started"),
    }
    assert_eq!(exit, 0);
}
