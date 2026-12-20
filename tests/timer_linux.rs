//! Window timer test for the GTK backend: the gh-6 contracts on
//! a running GLib loop — one test function (GTK pins the UI to
//! its first test thread) with an in-loop watchdog: two
//! independent timers, self-stop returning `Break`, a source
//! stopped before its first tick that stays dead through further
//! context iterations, panic containment, teardown cleanup, and
//! duration validation.

#![cfg(target_os = "linux")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, Container, Error, MainWindow, Size96, TimerId};

#[test]
fn window_timers_periodic_and_lifecycle() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = Rc::new(MainWindow::new().expect("MainWindow::new"));
        mw.set_size(Size96::new(320, 240));
        mw.set_layout(xui::BoxLayout::vertical());

        // Validation: rejected before anything is registered;
        // the handler never runs.
        let never = Rc::new(Cell::new(0u32));
        for bad in [
            Duration::ZERO,
            Duration::from_nanos(999_999),
            Duration::from_millis(u64::from(u32::MAX)) + Duration::from_millis(1),
        ] {
            let never = never.clone();
            let result = mw.start_timer(bad, move || never.set(never.get() + 1));
            assert!(
                matches!(result, Err(Error::Invalid(_))),
                "invalid interval {bad:?} must be Error::Invalid"
            );
        }

        // Timer A: stops itself from inside its handler on the
        // third tick — the self-stop must return `Break`, so the
        // source never runs again.
        let a_ticks = Rc::new(Cell::new(0u32));
        let a_id: Rc<Cell<Option<TimerId>>> = Rc::new(Cell::new(None));
        {
            let mw_a = mw.clone();
            let a_ticks = a_ticks.clone();
            let handler_a_id = a_id.clone();
            let id = mw
                .start_timer(Duration::from_millis(5), move || {
                    a_ticks.set(a_ticks.get() + 1);
                    if a_ticks.get() == 3
                        && let Some(id) = handler_a_id.get()
                    {
                        assert!(mw_a.stop_timer(id), "a handler stops its own timer");
                    }
                })
                .expect("start A");
            a_id.set(Some(id));
        }

        // The long timer never fires: stopped before its first
        // tick, and B pumps extra context iterations to prove
        // the stopped source stays dead.
        let long_ticks = Rc::new(Cell::new(0u32));
        let long_id = {
            let long_ticks = long_ticks.clone();
            mw.start_timer(Duration::from_secs(60), move || {
                long_ticks.set(long_ticks.get() + 1);
            })
            .expect("start long")
        };
        assert!(mw.stop_timer(long_id), "stopping a live timer");
        assert!(!mw.stop_timer(long_id), "stop is idempotent");

        // Panic containment: panics on the first tick and keeps
        // ticking — a panic does not implicitly cancel the timer.
        let p_ticks = Rc::new(Cell::new(0u32));
        {
            let p_ticks = p_ticks.clone();
            let _panic_timer = mw
                .start_timer(Duration::from_millis(5), move || {
                    p_ticks.set(p_ticks.get() + 1);
                    if p_ticks.get() == 1 {
                        panic!("timer panic (contained by xui)");
                    }
                })
                .expect("start panic timer");
        }

        // Timer B: on its fourth tick, pump the context hard —
        // A's self-stopped source and the stopped long timer must
        // not run again — then end the loop with exit code 42.
        let b_ticks = Rc::new(Cell::new(0u32));
        {
            let mw = mw.clone();
            let b_ticks = b_ticks.clone();
            let a_ticks = a_ticks.clone();
            let long_ticks = long_ticks.clone();
            let _b = mw
                .start_timer(Duration::from_millis(5), move || {
                    b_ticks.set(b_ticks.get() + 1);
                    if b_ticks.get() == 4 {
                        for _ in 0..50 {
                            Application::get().pump_events();
                        }
                        assert_eq!(a_ticks.get(), 3, "the self-stopped source stayed dead");
                        assert_eq!(long_ticks.get(), 0, "the stopped source stayed dead");
                        Application::get().exit(42);
                    }
                })
                .expect("start B");
        }

        // Watchdog: if the timers never fire, end the loop with
        // a diagnosable code instead of hanging the job.
        let _ = gtk4::glib::timeout_add_local(Duration::from_secs(10), || {
            Application::get().exit(1);
            gtk4::glib::ControlFlow::Break
        });

        let exit = mw.run().expect("mw.run");

        // Teardown: the window is gone; pump briefly — no
        // further handler may run.
        let before = (a_ticks.get(), b_ticks.get(), p_ticks.get(), long_ticks.get());
        for _ in 0..10 {
            Application::get().pump_events();
        }
        assert_eq!(
            (a_ticks.get(), b_ticks.get(), p_ticks.get(), long_ticks.get()),
            before,
            "no handler runs after teardown"
        );
        assert_eq!(long_ticks.get(), 0, "the stopped timer never ran");
        assert!(p_ticks.get() >= 2, "the panicking timer kept ticking");
        exit
    });

    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 42, "the exit code round-trips (1 = watchdog)");
}
