//! wake test for the GTK backend: a wake handler that destroys
//! a window while the wake is running — the gh-15 reentrancy
//! (`Core::drop` -> `forget_window` under the registry's
//! borrow). One test function (GTK pins the UI to its first
//! test thread).

#![cfg(target_os = "linux")]

mod support;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, MainWindow, Size96};

#[test]
fn a_wake_handler_may_destroy_a_window() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let ran = Rc::new(Cell::new(false));
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));
        mw.set_layout(BoxLayout::vertical());

        // The window the handler destroys, parked in a slot so
        // the `Fn` handler can take it: dropping the last Rc
        // runs Core::drop -> forget_window while the wake
        // handlers are executing.
        let window = MainWindow::new().expect("doomed");
        window.set_size(Size96::new(200, 150));
        let doomed = Rc::new(RefCell::new(Some(window)));

        let poke = mw.wake_handle();
        mw.on_wake({
            let ran = ran.clone();
            let doomed = doomed.clone();
            move || {
                drop(doomed.borrow_mut().take());
                ran.set(true);
            }
        });
        poke.wake();

        // Deliver the wake without a run loop.
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ran.get() && Instant::now() < deadline {
            Application::get().pump_events();
            thread::sleep(Duration::from_millis(10));
        }
        // Asserting inside the thread keeps the Rc off the
        // thread boundary; a failure surfaces through `join`.
        assert!(ran.get(), "the wake handler ran to completion");
    });

    app.join().expect("application thread panicked");
}
