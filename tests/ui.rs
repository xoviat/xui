//! End-to-end UI test: runs a small xui application on its own thread
//! with its own message loop, drives it through the test facility
//! (raw window messages), and verifies the results.
//!
//! The whole file is gated to Windows for now; the Linux variant is
//! in `ui_linux.rs`. `support::UiTestLock` makes a plain `cargo test`
//! safe: UI tests never run concurrently with each other, in this
//! process or another.

#![cfg(target_os = "windows")]

mod support;

use std::path::Path;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::Controls::{PBM_GETPOS, TB_ENDTRACK, TBM_GETRANGEMAX};
use windows::Win32::UI::WindowsAndMessaging::{BM_GETCHECK, WM_HSCROLL};
use xui::{
    Alignment2D, BoxLayout, CheckBox, Container, GroupBox, Label, LineEdit, MainWindow,
    ProgressBar, PushButton, RadioButton, Slider, Size, Widget,
};

const TITLE: &str = "xui ui test";

/// `TBM_GETPOS`, which windows-rs does not generate (track bar
/// messages start at `WM_USER`).
const TBM_GETPOS: u32 = 1024;

#[test]
fn control_events_work() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // The application runs on its own thread with its own message
    // loop, exactly like a real xui program. Every handler writes
    // the label, which the test reads from its own thread with
    // `WM_GETTEXT`.
    let app = thread::spawn(|| {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size::new(320, 480));
        mw.set_layout(BoxLayout::vertical());
        // A layout property change relayouts through the container's
        // layout (exercise the contract; the exact gap has no
        // assertion).
        mw.layout().expect("layout").set_spacing(8);

        let label = Label::new(&mw).expect("Label::new");
        label.set_text("before").expect("label.set_text");
        // Pin the label to the near edge of its cell; without this
        // the default alignment centers it.
        label.set_alignment(Alignment2D::HNearVNear);

        // An invisible child that always consumes space still takes
        // room in the layout (walk's AlwaysConsumeSpace).
        let spacer = Label::new(&mw).expect("spacer label");
        spacer.set_visible(false);
        spacer.set_always_consume_space(true);

        let button = PushButton::new(&mw).expect("PushButton::new");
        button.set_text("click me").expect("button.set_text");
        button.on_clicked({
            let label = label.clone();
            move || {
                let _ = label.set_text("after");
            }
        });

        // Initial state first, handlers second: the label must still
        // read "before" when the test looks at it.
        let edit = LineEdit::new(&mw).expect("LineEdit::new");
        edit.set_text("input").expect("edit.set_text");
        edit.on_text_changed({
            let label = label.clone();
            move || {
                let _ = label.set_text("edited");
            }
        });

        let check = CheckBox::new(&mw).expect("CheckBox::new");
        check.set_text("check").expect("check.set_text");
        check.set_checked(true);
        check.on_checked_changed({
            let label = label.clone();
            move || {
                let _ = label.set_text("checked");
            }
        });

        let progress = ProgressBar::new(&mw).expect("ProgressBar::new");
        progress.set_range(0, 100);
        progress.set_value(40);

        let slider = Slider::new(&mw).expect("Slider::new");
        slider.set_range(0, 50);
        slider.set_value(30);
        slider.on_value_changed({
            let label = label.clone();
            move || {
                let _ = label.set_text("slid");
            }
        });

        let group = GroupBox::new(&mw).expect("GroupBox::new");
        group.set_title("group").expect("group.set_title");
        let inner = Label::new(&group).expect("inner label");
        inner.set_text("inner").expect("inner.set_text");

        // Consecutive radio buttons form one group: the first
        // starts it (and is checked), the second joins.
        let radio1 = RadioButton::new(&mw).expect("RadioButton::new");
        radio1.set_text("one").expect("radio1.set_text");
        radio1.set_checked(true);

        let radio2 = RadioButton::new(&mw).expect("RadioButton::new");
        radio2.set_text("two").expect("radio2.set_text");
        radio2.on_checked_changed({
            let label = label.clone();
            move || {
                let _ = label.set_text("radio");
            }
        });

        // The title is set last: when the test sees it, the whole
        // widget tree exists.
        mw.set_title(TITLE).expect("set_title");

        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title(TITLE, Duration::from_secs(5));
    // Wait for `run` to show the window: the first layout pass runs
    // then, and the screenshots below should show laid-out content.
    window.wait_visible(Duration::from_secs(5));

    let label = window.wait_for_child("STATIC", Duration::from_secs(5));
    let button = window
        .find_child_with_text("BUTTON", "click me")
        .expect("no push button window");
    let edit = window
        .find_child_with_text("EDIT", "input")
        .expect("no line edit window");
    let check = window
        .find_child_with_text("BUTTON", "check")
        .expect("no check box window");

    assert_eq!(label.text(), "before");

    // The alignment setter pinned the label to the near edge of its
    // cell: both children of the same parent start at the same
    // screen x (the default alignment would have centered the
    // label, moving it right of the full-width button).
    let (label_x, ..) = label.screen_bounds();
    let (button_x, ..) = button.screen_bounds();
    assert_eq!(label_x, button_x, "label not near-aligned");

    // The invisible spacer still consumes space: the push button
    // starts below it (screen coordinates keep this comparison
    // independent of the parent's origin).
    let spacer = window
        .find_child_with_text("STATIC", "")
        .expect("no spacer window");
    let (_, spacer_top, _, spacer_height) = spacer.screen_bounds();
    let (_, button_top, _, _) = button.screen_bounds();
    assert!(
        button_top > spacer_top + spacer_height,
        "invisible spacer consumed no space: spacer {spacer_top}+{spacer_height}, button at {button_top}"
    );

    shot("01-before.png");

    // The line edit's own notification (EN_CHANGE) reaches the
    // portable event: `WM_SETTEXT` runs on the application thread,
    // so the handler has finished when the call returns.
    edit.set_text("typed");
    assert_eq!(label.text(), "edited");

    // The programmatic check state arrived (BM_SETCHECK does not
    // notify on Win32, so the backend publishes it), and a click
    // toggles the box, raising the state event through BN_CLICKED.
    assert_eq!(check.send(BM_GETCHECK, 0, 0), 1, "not checked");
    check.click();
    assert_eq!(label.text(), "checked");
    assert_eq!(check.send(BM_GETCHECK, 0, 0), 0, "not toggled");

    // The range widgets carry their values and ranges.
    let progress = window
        .find_child("msctls_progress32")
        .expect("no progress bar window");
    assert_eq!(progress.send(PBM_GETPOS, 0, 0), 40, "progress value");
    let slider = window
        .find_child("msctls_trackbar32")
        .expect("no slider window");
    assert_eq!(slider.send(TBM_GETPOS, 0, 0), 30, "slider value");
    assert_eq!(slider.send(TBM_GETRANGEMAX, 0, 0), 50, "slider range");

    // The slider's scroll notification (TB_ENDTRACK, sent to the
    // parent like a user drag's) reaches value_changed.
    window.send(WM_HSCROLL, TB_ENDTRACK as usize, slider.handle());
    assert_eq!(label.text(), "slid");

    // The group box frames its children below the title: its frame
    // carries the title (set through GroupBox::set_title), and the
    // inner label sits below the header instead of at the
    // container's origin (walk's compositePos).
    let frame = window
        .find_child_with_text("BUTTON", "group")
        .expect("no group box frame");
    let inner = window
        .find_child_with_text("STATIC", "inner")
        .expect("no inner label");
    let (_, frame_top, _, _) = frame.screen_bounds();
    let (_, inner_top, _, _) = inner.screen_bounds();
    assert!(
        inner_top > frame_top,
        "inner label not below the group box title: frame {frame_top}, inner {inner_top}"
    );

    // Radio buttons: consecutive siblings form one group — the
    // first starts it, the second joins; checking one unchecks the
    // other and the group keeps a single tab stop.
    let radio1 = window
        .find_child_with_text("BUTTON", "one")
        .expect("no first radio button");
    let radio2 = window
        .find_child_with_text("BUTTON", "two")
        .expect("no second radio button");
    assert_eq!(
        radio1.send(BM_GETCHECK, 0, 0),
        1,
        "first radio not checked"
    );
    assert_eq!(radio2.send(BM_GETCHECK, 0, 0), 0, "second radio checked");

    // The click runs the group dance (walk's RadioButton.WndProc):
    // the other button unchecks, its event publishes, the tab stop
    // moves, and the click is raised.
    radio2.click();
    assert_eq!(
        radio2.send(BM_GETCHECK, 0, 0),
        1,
        "second radio not checked"
    );
    assert_eq!(
        radio1.send(BM_GETCHECK, 0, 0),
        0,
        "first radio still checked"
    );
    assert_eq!(label.text(), "radio");

    // One tab stop per group, on the checked button (walk's
    // updateTabStops).
    const WS_TABSTOP: u32 = 0x0001_0000;
    assert_eq!(
        radio1.style() & WS_TABSTOP,
        0,
        "unchecked radio has a tab stop"
    );
    assert_eq!(
        radio2.style() & WS_TABSTOP,
        WS_TABSTOP,
        "checked radio lacks a tab stop"
    );

    // The push button click still works.
    button.click();
    assert_eq!(label.text(), "after");

    shot("02-after.png");

    // WM_CLOSE ends the message loop; the thread returns the exit
    // code that `run` produced.
    window.close();
    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 0);
}

/// Best-effort screenshot into `target/ui-test/`; a runner without
/// capture support must not fail the test.
fn shot(name: &str) {
    if let Err(e) = support::screenshot(TITLE, &Path::new("target/ui-test").join(name)) {
        eprintln!("screenshot {name} skipped: {e}");
    }
}
