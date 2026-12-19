//! NumberEdit test for the Windows backend: value/range semantics
//! mirror walk's, a user edit commits through EN_CHANGE (routed
//! through the field's child handle), and the up/down buddy
//! arrives as UDN_DELTAPOS — the walk paths.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::Controls::{NMUPDOWN, UDN_DELTAPOS};
use xui::{BoxLayout, Container, Label, MainWindow, NumberEdit, Size96};

#[test]
fn numberedit_values_ranges_and_delta() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(300, 200));
        mw.set_layout(BoxLayout::vertical());

        let status = Label::new(&mw).expect("Label::new");
        status.set_text("idle").expect("set_text");

        let number = NumberEdit::new(&mw).expect("NumberEdit::new");
        assert_eq!(number.value(), 0.0, "walk starts at 0");
        let (min, max) = number.range();
        assert_eq!(min, f64::MIN, "initial range low");
        assert_eq!(max, f64::MAX, "initial range high");

        {
            let status = status.clone();
            let watched = number.clone();
            number.on_value_changed(move || {
                let _ = status.set_text(&format!("v{}", watched.value()));
            });
        }

        // set_value publishes when it changes; the same value does
        // not (walk's setValue guard).
        number.set_value(30.0).expect("set_value");
        assert_eq!(number.value(), 30.0, "value");
        assert_eq!(status.text(), "v30", "value_changed event");
        number.set_value(30.0).expect("same value");
        assert_eq!(status.text(), "v30", "unchanged must not publish");

        // A real range rejects out-of-range sets (walk) and
        // adjusts the current value into it.
        number.set_range(0.0, 100.0).expect("set_range");
        assert!(number.set_value(150.0).is_err(), "out of range");
        number.set_range(0.0, 20.0).expect("tighten range");
        assert_eq!(number.value(), 20.0, "range clamps the value");
        assert_eq!(status.text(), "v20", "clamping publishes");
        assert!(number.set_range(5.0, 1.0).is_err(), "min > max");

        // A range the test's interactions can move inside.
        number.set_range(0.0, 100.0).expect("widen range");
        number.set_value(30.0).expect("reset value");
        assert_eq!(status.text(), "v30", "reset publishes");

        mw.set_title("xui numberedit test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui numberedit test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let status = window.wait_for_child("STATIC", Duration::from_secs(5));

    // The wrapper holds the field and the up-down buddy; neither
    // child is registered on its own — notifications find the
    // wrapper through the child map.
    let wrapper = window.wait_for_child("XUI_Composite_Class", Duration::from_secs(5));
    let field = wrapper
        .find_child_with_text("EDIT", "30")
        .expect("the edit shows the value");
    let mut edits = wrapper.children();
    edits.retain(|child| child.class_name().eq_ignore_ascii_case("EDIT"));
    let edit = edits.into_iter().next().expect("field child");
    let mut others = wrapper.children();
    others.retain(|child| {
        !child.class_name().eq_ignore_ascii_case("EDIT") && child.class_name() != "STATIC"
    });
    let updown = others.into_iter().next().expect("up-down child");

    // A user edit: typing "7" plus the EN_CHANGE the field sends
    // to its wrapper — committed through NUMBER_CHILD.
    field.set_text("7");
    wrapper.send(
        windows::Win32::UI::WindowsAndMessaging::WM_COMMAND,
        (768usize << 16) | 1, // EN_CHANGE, any field id
        edit.handle(),
    );
    assert_eq!(status.text(), "v7", "user edit commits");

    // The up/down buddy: UDN_DELTAPOS from the unregistered
    // up-down hwnd steps by walk's increment (1), clamped to the
    // range like walk's incrementValue.
    let mut down = NMUPDOWN {
        iDelta: -1, // walk applies -iDelta * increment => +1
        ..Default::default()
    };
    down.hdr.hwndFrom = windows::Win32::Foundation::HWND(updown.handle() as *mut _);
    down.hdr.idFrom = 0;
    down.hdr.code = UDN_DELTAPOS;
    wrapper.send(
        windows::Win32::UI::WindowsAndMessaging::WM_NOTIFY,
        0,
        &down as *const NMUPDOWN as isize,
    );
    assert_eq!(status.text(), "v8", "up-down step commits");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
