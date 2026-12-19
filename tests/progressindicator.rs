//! ProgressIndicator contracts, portable across backends: the
//! state machine (walk's PIState/total/completed), the shared
//! handle that background work uses, and the attach behaviour —
//! on a system whose taskbar object cannot be created the whole
//! test skips with a note (environmental, like an unavailable
//! shell for the tray).

#![cfg(not(target_os = "macos"))]

mod support;

use support::UiTestLock;
use xui::{MainWindow, ProgressIndicator, ProgressState};

#[test]
fn progress_state_and_handle_share_the_values() {
    let _lock = UiTestLock::acquire();

    let mw = MainWindow::new().expect("MainWindow::new");
    let progress = match ProgressIndicator::new(&mw) {
        Ok(progress) => progress,
        Err(error) => {
            eprintln!("note: taskbar object unavailable, skipping: {error}");
            return;
        }
    };

    // The defaults (walk's zero-value ProgressIndicator).
    assert_eq!(progress.state(), ProgressState::NoProgress);
    assert_eq!(progress.total(), 0);
    assert_eq!(progress.completed(), 0);

    // The setters store and apply (the apply side is the
    // backend's — the taskbar on Windows, a no-op elsewhere).
    progress
        .set_state(ProgressState::Normal)
        .expect("set_state");
    assert_eq!(progress.state(), ProgressState::Normal);
    progress.set_total(100);
    assert_eq!(progress.total(), 100);
    progress.set_completed(42).expect("set_completed");
    assert_eq!(progress.completed(), 42);
    progress
        .set_overlay_icon(None, "")
        .expect("set_overlay_icon");

    // The handle shares the state: a worker thread's write is
    // what completed() reads — walk's goroutine driving
    // SetCompleted, marshalled to the window thread by the wake
    // (the wake itself is exercised wherever a loop runs; the
    // shared values are what the portable contract can see).
    let handle = progress.handle();
    let writer = {
        let handle = handle.clone();
        std::thread::spawn(move || {
            handle.set_total(200);
            handle.set_completed(150).expect("handle set_completed");
        })
    };
    writer.join().expect("handle thread");
    assert_eq!(progress.total(), 200, "the handle's total is shared");
    assert_eq!(progress.completed(), 150, "the handle's write is shared");

    // State through the handle too (it queues a wake; the value
    // is shared either way).
    handle.set_state(ProgressState::Error).expect("handle state");
    assert_eq!(progress.state(), ProgressState::Error);
}
