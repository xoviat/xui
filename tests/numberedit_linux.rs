//! NumberEdit test for the GTK backend: the spin button carries
//! the same portable contracts — value commits, events fire once,
//! range clamping publishes — with the arrows GTK provides.

#![cfg(target_os = "linux")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, MainWindow, NumberEdit, Size96};

#[test]
fn numberedit_contracts() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(300, 200));
        mw.set_layout(BoxLayout::vertical());

        let number = NumberEdit::new(&mw).expect("NumberEdit::new");
        assert_eq!(number.value(), 0.0, "walk starts at 0");

        let fired = Rc::new(Cell::new(0u32));
        {
            let fired = fired.clone();
            number.on_value_changed(move || fired.set(fired.get() + 1));
        }

        number.set_value(30.0).expect("set_value");
        assert_eq!(number.value(), 30.0, "value");
        assert_eq!(fired.get(), 1, "one event per change");
        number.set_value(30.0).expect("same");
        assert_eq!(fired.get(), 1, "unchanged must not publish");

        number.set_range(0.0, 100.0).expect("range");
        assert!(number.set_value(150.0).is_err(), "out of range");
        number.set_range(0.0, 20.0).expect("tighten");
        assert_eq!(number.value(), 20.0, "clamped");
        assert_eq!(fired.get(), 2, "clamping publishes");

        number.set_increment(5.0);
        assert_eq!(number.increment(), 5.0, "increment getter");

        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });
        mw.run().expect("mw.run");
    });

    app.join().expect("application thread panicked");
}
