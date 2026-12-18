//! Port of walk's LogView example: a read-only log pane filled
//! from a background thread.
//!
//! walk defines a `LogView` widget — a subclassed multiline edit
//! drained through a `PostMessage`-posted channel — and points
//! `log.SetOutput` at it. xui's `TextEdit` with
//! [`text_sender`](xui::TextEdit::text_sender) is the same design:
//! a `Send` handle queues the text by control id and wakes the UI
//! thread. Deviations: walk's lines carry `log`-package
//! timestamps; this example posts its message as-is.

use std::thread;
use std::time::Duration;

use xui::{BoxLayout, Container, MainWindow, Size, TextEdit, Widget};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk LogView Example")?;
    mw.set_size(Size::new(400, 600));
    mw.set_min_max_size(Size::new(320, 240), Size::default());
    let layout = BoxLayout::vertical();
    layout.set_margins(xui::Margins::new(0, 0, 0, 0));
    mw.set_layout(layout);

    // walk's LogView: a greedy, read-only multiline edit.
    let view = TextEdit::new(&mw)?;
    view.set_read_only(true)?;

    // walk: `log.SetOutput(lv)` plus a goroutine logging every
    // 100ms — here each line is posted to the UI thread directly.
    let sender = view.text_sender();
    thread::spawn(move || {
        for _ in 0..10_000 {
            sender.send("Text");
            thread::sleep(Duration::from_millis(100));
        }
    });

    mw.run()?;
    Ok(())
}
