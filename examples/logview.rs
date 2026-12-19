//! Port of walk's LogView example: a read-only log pane filled
//! from a background thread through the standard logger.
//!
//! walk creates a LogView, points Go's builtin `log` at it
//! (`log.SetOutput(lv)`), and spawns a goroutine calling
//! `log.Println("Text")` every 100ms. xui mirrors each step: a
//! [`LogView`] pane, `set_output` registering its
//! [`output`](xui::LogView::output) with Rust's `log` facade —
//! the ecosystem's stand-in for Go's builtin logger, a
//! dev-dependency here — and a thread that logs through the
//! global logger, exactly as walk's goroutine does. Deviations:
//! Go's `log` prepends timestamps; records are written as given.

use std::thread;
use std::time::Duration;

use log::{info, LevelFilter, Log, Metadata, Record};
use std::io::Write;
use xui::{Container, LogOutput, LogView, MainWindow, Size, Size96, Widget};

/// walk: `log.SetOutput(lv)` — the logger writes every record into
/// the view, from whichever thread logs.
fn set_output(view: &LogView) {
    struct ViewLogger(LogOutput);

    impl Log for ViewLogger {
        fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
            true
        }

        fn log(&self, record: &Record<'_>) {
            let mut output = self.0;
            // The record's message only; walk's LogView.Write adds
            // the line break through its own append.
            let _ = write!(output, "{}", record.args());
        }

        fn flush(&self) {}
    }

    log::set_boxed_logger(Box::new(ViewLogger(view.output())))
        .expect("the logger is registered once");
    log::set_max_level(LevelFilter::Info);
}

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk LogView Example")?;
    mw.set_size(Size96::new(400, 600));
    mw.set_min_max_size(Size::new(320, 240), Size::default());
    let layout = xui::BoxLayout::vertical();
    layout.set_margins(xui::Margins::new(0, 0, 0, 0));
    mw.set_layout(layout);

    // walk: lv, err := NewLogView(mw)
    let view = LogView::new(&mw)?;
    // walk: log.SetOutput(lv)
    set_output(&view);

    // walk: go func() { for range 10000 { time.Sleep(100ms);
    // log.Println("Text") } }() — the goroutine talks to the
    // logger, not to the view.
    thread::spawn(move || {
        for _ in 0..10_000 {
            info!("Text");
            thread::sleep(Duration::from_millis(100));
        }
    });

    mw.run()?;
    Ok(())
}
