//! The `progressindicator` example, ported from walk's
//! `examples/progressindicator` (`pi.go` and the generated
//! `dialog_ui.go`): a dialog whose buttons flip the taskbar
//! progress state, and a START button that drives completion from
//! a worker thread — walk's goroutine, here a thread plus the
//! [`ProgressHandle`] that marshals to the window thread (COM
//! lives in one apartment).
//!
//! Platform note: the taskbar object is Windows (walk's
//! `progressindicator.go` is `//go:build windows`); on Linux and
//! macOS the calls are documented no-ops and the state lives in
//! the portable layer — the dialog and its buttons still work.
//! If the taskbar object cannot be created, this example exits
//! with the error (walk logs failures per call instead).

use std::thread;
use std::time::Duration;

use xui::{
    Dialog, ProgressIndicator, ProgressState, PushButton, Rectangle, Size, Size96, Widget,
};

fn main() -> xui::Result<()> {
    run_my_dialog()
}

fn run_my_dialog() -> xui::Result<()> {
    // walk's dialog_ui: `NewDialog(nil)`, client 598x300, title
    // "Dialog", absolute bounds for the buttons (no layout — the
    // children keep the bounds they are given).
    let dlg = Dialog::new_without_owner()?;
    dlg.set_client_size(Size96::new(598, 300));
    dlg.set_title("Dialog")?;

    let progress = ProgressIndicator::new(&dlg)?;

    // walk's generated UI, button by button.
    let no_progress_btn = PushButton::new(&dlg)?;
    no_progress_btn.set_name("noProgressBtn");
    no_progress_btn.set_bounds(Rectangle::new(40, 60, 161, 23));
    no_progress_btn.set_text("NoProgress")?;
    no_progress_btn.set_min_max_size(Size::new(0, 0), Size::new(161, 16_777_215));

    let indeterminate_btn = PushButton::new(&dlg)?;
    indeterminate_btn.set_name("indeterminateBtn");
    indeterminate_btn.set_bounds(Rectangle::new(40, 90, 161, 23));
    indeterminate_btn.set_text("Indeterminate")?;
    indeterminate_btn.set_min_max_size(Size::new(0, 0), Size::new(161, 16_777_215));

    let normal_btn = PushButton::new(&dlg)?;
    normal_btn.set_name("normalBtn");
    normal_btn.set_bounds(Rectangle::new(40, 120, 161, 23));
    normal_btn.set_text("Normal")?;
    normal_btn.set_min_max_size(Size::new(0, 0), Size::new(161, 16_777_215));

    let err_btn = PushButton::new(&dlg)?;
    err_btn.set_name("errBtn");
    err_btn.set_bounds(Rectangle::new(40, 150, 161, 23));
    err_btn.set_text("Error")?;
    err_btn.set_min_max_size(Size::new(0, 0), Size::new(161, 16_777_215));

    let paused_btn = PushButton::new(&dlg)?;
    paused_btn.set_name("pausedBtn");
    paused_btn.set_bounds(Rectangle::new(40, 180, 161, 23));
    paused_btn.set_text("Paused")?;
    paused_btn.set_min_max_size(Size::new(0, 0), Size::new(161, 16_777_215));

    let start_btn = PushButton::new(&dlg)?;
    start_btn.set_name("startBtn");
    start_btn.set_bounds(Rectangle::new(290, 180, 75, 23));
    start_btn.set_text("START")?;

    // walk's Clicked().Attach handlers: print, then set the
    // state (walk logs a failure with log.Print).
    no_progress_btn.on_clicked({
        let progress = progress.clone();
        move || {
            println!("SetState noprogress");
            if let Err(error) = progress.set_state(ProgressState::NoProgress) {
                eprintln!("{error}");
            }
        }
    });
    indeterminate_btn.on_clicked({
        let progress = progress.clone();
        move || {
            println!("SetState indeterminate");
            if let Err(error) = progress.set_state(ProgressState::Indeterminate) {
                eprintln!("{error}");
            }
        }
    });
    normal_btn.on_clicked({
        let progress = progress.clone();
        move || {
            println!("SetState normal");
            if let Err(error) = progress.set_state(ProgressState::Normal) {
                eprintln!("{error}");
            }
        }
    });
    err_btn.on_clicked({
        let progress = progress.clone();
        move || {
            println!("SetState error");
            if let Err(error) = progress.set_state(ProgressState::Error) {
                eprintln!("{error}");
            }
        }
    });
    paused_btn.on_clicked({
        let progress = progress.clone();
        move || {
            println!("SetState paused");
            if let Err(error) = progress.set_state(ProgressState::Paused) {
                eprintln!("{error}");
            }
        }
    });

    // walk's START handler: a goroutine counts to 100, sleeping
    // 100ms per step and posting the completion.
    start_btn.on_clicked({
        let handle = progress.handle();
        move || {
            let handle = handle.clone();
            thread::spawn(move || {
                handle.set_total(100);
                for i in 0..100 {
                    println!("SetProgress {i}");
                    thread::sleep(Duration::from_millis(100));
                    if let Err(error) = handle.set_completed(i) {
                        eprintln!("{error}");
                    }
                }
            });
        }
    });

    // walk: `return dlg.Run()`.
    dlg.run()?;
    Ok(())
}
