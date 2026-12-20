//! A periodic UI timer (gh-6): a label ticks every 500ms on the
//! UI thread — no worker thread, no async runtime, no `Send`
//! requirement (the handler captures `Rc` handles like any other
//! handler). The Stop button cancels the timer from its own
//! handler, ten ticks stop it from inside the callback itself,
//! and anything left is stopped after the window closes.
//!
//! On macOS `start_timer` returns `Error::Unsupported`, so this
//! example reports the gate instead of ticking there.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use xui::{BoxLayout, Container, Error, Label, MainWindow, PushButton, Size96, TimerId};

fn main() -> xui::Result<()> {
    let mw = Rc::new(MainWindow::new()?);
    mw.set_title("xui timer")?;
    mw.set_size(Size96::new(360, 160));
    mw.set_layout(BoxLayout::vertical());

    let label = Label::new(&*mw)?;
    label.set_text("waiting for the first tick...")?;

    // The id lands in a cell the handlers can read: the callback
    // that stops its own timer runs before `start_timer` has
    // returned it.
    let timer: Rc<Cell<Option<TimerId>>> = Rc::new(Cell::new(None));
    let ticks = Rc::new(Cell::new(0u32));

    match mw.start_timer(Duration::from_millis(500), {
        let label = label.clone();
        let ticks = ticks.clone();
        let timer = timer.clone();
        let mw = mw.clone();
        move || {
            ticks.set(ticks.get() + 1);
            let _ = label.set_text(&format!("tick {}", ticks.get()));
            // A handler may stop its own timer.
            if ticks.get() == 10
                && let Some(id) = timer.get()
            {
                mw.stop_timer(id);
                let _ = label.set_text("stopped after ten ticks");
            }
        }
    }) {
        Ok(id) => timer.set(Some(id)),
        Err(Error::Unsupported(_)) => {
            // The macOS gate: honest failure, no timer at all.
            let _ = label.set_text("timers are not available on macOS");
        }
        Err(error) => return Err(error),
    }

    let stop = PushButton::new(&*mw)?;
    stop.set_text("Stop the timer")?;
    {
        let mw = mw.clone();
        let label = label.clone();
        let timer = timer.clone();
        stop.on_clicked(move || {
            let stopped = timer.get();
            timer.set(None);
            if let Some(id) = stopped
                && mw.stop_timer(id)
            {
                let _ = label.set_text("stopped by the button");
            }
        });
    }

    mw.run()?;

    // Clean shutdown: window teardown forgets its timers anyway,
    // but stopping explicitly is the ordinary idiom for a timer
    // that should not outlive its work.
    if let Some(id) = timer.get() {
        mw.stop_timer(id);
    }
    Ok(())
}
