//! End-to-end test for the GTK backend: runs a small xui application
//! on its own thread with its own message loop and verifies, from
//! inside that loop once the window is mapped, that the window
//! showed, that walk's layout gave the children their bounds, and
//! that `Application::exit` ends the loop with the right code.
//!
//! The check retries for a few seconds (the first frame can be slow
//! on a software-rendered runner) and, when it gives up, forces one
//! layout pass to distinguish a silent resize hook from a broken
//! layout in its failure message.
//!
//! Runs under `xvfb-run` in CI (see `.github/workflows/ci.yml`).
//! The click signal path is driven by the Windows UI test; it is not
//! reachable portably from here yet.

#![cfg(target_os = "linux")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{
    Application, BoxLayout, Container, Label, MainWindow, PushButton, Size, Widget,
};

/// Shared state of the in-loop check.
struct Check {
    tx: mpsc::Sender<Option<String>>,
    mw: MainWindow,
    label: Label,
    button: PushButton,
    attempts: Cell<u32>,
}

/// Schedules one check pass on the application's main loop.
fn schedule(state: Rc<Check>) {
    let state = state.clone();
    let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), move || step(&state));
}

fn step(state: &Rc<Check>) -> gtk4::glib::ControlFlow {
    let lb = state.label.bounds();
    let bb = state.button.bounds();
    let text_ok = state.label.text() == "before";
    let bounds_ok = lb.width > 0
        && lb.height > 0
        && bb.width > 0
        && bb.height > 0
        && bb.y > lb.y;

    if text_ok && bounds_ok {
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
            "visible={} text_ok={text_ok} label={lb:?} button={bb:?} | \
             after forced layout: label={:?} button={:?}",
            state.mw.visible(),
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
        mw.set_size(Size::new(320, 160));
        mw.set_layout(BoxLayout::vertical());

        let label = Label::new(&mw).expect("Label::new");
        label.set_text("before").expect("set_text");

        let button = PushButton::new(&mw).expect("PushButton::new");
        button.set_text("click me").expect("set_text");

        schedule(Rc::new(Check {
            tx,
            mw: mw.clone(),
            label,
            button,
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
