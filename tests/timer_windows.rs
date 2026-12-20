//! Window timer test for the Windows backend: the gh-6 contracts
//! on a real message loop — periodic ticks, independent timers,
//! self-stop from inside a handler, stop before the first tick, a
//! fabricated stale `WM_TIMER`, panic containment, teardown
//! cleanup, and duration validation.

#![cfg(target_os = "windows")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::WindowsAndMessaging::WM_TIMER;
use xui::{Application, BoxLayout, Container, Error, MainWindow, Size96, TimerId};

#[test]
fn window_timers_periodic_and_lifecycle() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // One channel per timer so each count is asserted alone; the
    // handlers run on the app thread, the assertions here.
    let (tx_a, rx_a) = mpsc::channel::<()>();
    let (tx_b, rx_b) = mpsc::channel::<()>();
    let (tx_long, rx_long) = mpsc::channel::<()>();
    let (tx_panic, rx_panic) = mpsc::channel::<()>();
    let (tx_id, rx_id) = mpsc::channel::<TimerId>();

    let app = thread::spawn(move || {
        let mw = Rc::new(MainWindow::new().expect("MainWindow::new"));
        mw.set_size(Size96::new(320, 240));
        mw.set_layout(BoxLayout::vertical());

        // (6) Validation: rejected before anything is registered
        // and before the loop starts; the handler never runs.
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

        // (1) Timer A: counts its ticks and stops itself from
        // inside its handler on the third one.
        let a_ticks = Rc::new(Cell::new(0u32));
        let a_id: Rc<Cell<Option<TimerId>>> = Rc::new(Cell::new(None));
        {
            let mw_a = mw.clone();
            let a_ticks = a_ticks.clone();
            let handler_a_id = a_id.clone();
            let id = mw
                .start_timer(Duration::from_millis(5), move || {
                    a_ticks.set(a_ticks.get() + 1);
                    let _ = tx_a.send(());
                    if a_ticks.get() == 3
                        && let Some(id) = handler_a_id.get()
                    {
                        assert!(mw_a.stop_timer(id), "a handler stops its own timer");
                    }
                })
                .expect("start A");
            a_id.set(Some(id));
        }

        // (2) The long timer never fires: stopped immediately,
        // before its first tick (60s away). Its id goes to the
        // test thread, which fabricates a stale WM_TIMER with it.
        let long_ticks = Rc::new(Cell::new(0u32));
        let long_id = {
            let long_ticks = long_ticks.clone();
            mw.start_timer(Duration::from_secs(60), move || {
                long_ticks.set(long_ticks.get() + 1);
                let _ = tx_long.send(());
            })
            .expect("start long")
        };
        assert!(mw.stop_timer(long_id), "stopping a live timer");
        assert!(!mw.stop_timer(long_id), "stop is idempotent");
        let _ = tx_id.send(long_id);

        // (4) Panic containment: panics on the first tick and
        // must keep ticking afterwards — a panic does not
        // implicitly cancel the timer.
        let p_ticks = Rc::new(Cell::new(0u32));
        {
            let p_ticks = p_ticks.clone();
            let _panic_timer = mw
                .start_timer(Duration::from_millis(5), move || {
                    p_ticks.set(p_ticks.get() + 1);
                    let _ = tx_panic.send(());
                    if p_ticks.get() == 1 {
                        panic!("timer panic (contained by xui)");
                    }
                })
                .expect("start panic timer");
        }

        // (1) Timer B: ends the loop with a chosen exit code on
        // its fifth tick — after A's third, which it must not
        // outlive.
        let b_ticks = Rc::new(Cell::new(0u32));
        {
            let b_ticks = b_ticks.clone();
            let _b = mw
                .start_timer(Duration::from_millis(5), move || {
                    b_ticks.set(b_ticks.get() + 1);
                    let _ = tx_b.send(());
                    if b_ticks.get() == 5 {
                        Application::get().exit(42);
                    }
                })
                .expect("start B");
        }

        mw.set_title("xui timer test").expect("set_title");
        let exit = mw.run().expect("mw.run");
        assert_eq!(exit, 42, "the exit code round-trips");

        // (5) Teardown: the window is gone; pump briefly — no
        // further handler may run.
        for _ in 0..10 {
            Application::get().pump_events();
        }
        exit
    });

    // (3) A stale native tick: post WM_TIMER with the stopped
    // long timer's id while the loop runs. The registry — not
    // KillTimer alone — must keep it from reaching any handler.
    let window = support::Window::wait_for_title("xui timer test", Duration::from_secs(5));
    let stale = rx_id.recv_timeout(Duration::from_secs(5)).expect("stale id");
    window.send(WM_TIMER, stale.raw() as usize, 0);

    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 42, "run returned the chosen exit code");

    // (1) Exact counts: A stopped at three and never advanced;
    // B reached five and ended the loop; the panic timer
    // survived its own panic; the stopped long timer never ran.
    assert_eq!(rx_a.try_iter().count(), 3, "A ticked exactly three times");
    assert_eq!(rx_b.try_iter().count(), 5, "B ticked exactly five times");
    assert!(
        rx_panic.try_iter().count() >= 2,
        "the panicking timer kept ticking"
    );
    assert_eq!(rx_long.try_iter().count(), 0, "the stopped timer never ran");

    // (5) Nothing arrives after teardown.
    thread::sleep(Duration::from_millis(100));
    assert_eq!(rx_a.try_iter().count(), 0, "no A tick after teardown");
    assert_eq!(rx_b.try_iter().count(), 0, "no B tick after teardown");
    assert_eq!(
        rx_panic.try_iter().count(),
        0,
        "no panic-timer tick after teardown"
    );
}
