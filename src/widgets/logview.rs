//! A read-only log pane filled from background threads, port of
//! walk's `LogView`.
//!
//! walk subclasses the multiline edit and implements `io.Writer`
//! on it: `PostAppendText` feeds a channel and posts
//! `TEM_APPENDTEXT`, so `log.SetOutput(lv)` works while other
//! goroutines log through the standard logger. Rust's widget
//! handles stay single-threaded, so the same design gets two
//! halves: the [`LogView`] here on the UI thread, and its
//! [`LogOutput`] — the `Send` handle walk's LogView value itself
//! plays in Go, which carries the queue-plus-wakeup delivery.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::{create_child, TextEdit};

/// A read-only multiline pane for log output, port of walk's
/// `LogView`: the same edit control with walk's `LogView` styles
/// (greedy layout, read-only) and its channel-plus-wakeup
/// delivery behind [`output`](LogView::output).
#[derive(Clone)]
pub struct LogView(pub(crate) Rc<Core>);

impl LogView {
    /// Creates a read-only log pane as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<LogView> {
        let core = create_child(Kind::LogView, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        let view = LogView(core);
        // walk: LogView sets ES_READONLY right after creation.
        view.edit().set_read_only(true)?;
        Ok(view)
    }

    /// The current text (walk's `WidgetBase.Text`).
    pub fn text(&self) -> String {
        sys::get_text(self.0.id)
    }

    /// Appends `text` on the UI thread (walk's `AppendText`);
    /// publishing `text_changed` once per append. From other
    /// threads use [`output`](LogView::output).
    pub fn append_text(&self, text: &str) -> Result<()> {
        self.edit().append_text(text)
    }

    /// The `Send` handle whose writes append here from any thread
    /// — what walk hands to `log.SetOutput` as its LogView value
    /// (see the example's `set_output`). Implements
    /// [`Write`](std::io::Write); see also
    /// [`LogOutput::send`], walk's `PostAppendText`.
    pub fn output(&self) -> LogOutput {
        LogOutput {
            id: self.0.id,
            generation: self.0.generation,
        }
    }

    /// The edit under the hood, for the shared append machinery.
    fn edit(&self) -> TextEdit {
        TextEdit(self.0.clone())
    }
}

impl crate::core::sealed::Sealed for LogView {}

impl Widget for LogView {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

/// The `Send`/`Clone` half of a [`LogView`], returned by
/// [`LogView::output`]: text queued by native id is appended on
/// the UI thread when its wakeup arrives (walk's
/// `LogView.PostAppendText` — channel plus `TEM_APPENDTEXT`).
#[derive(Clone, Copy, Debug)]
pub struct LogOutput {
    id: sys::NativeId,
    generation: u32,
}

impl LogOutput {
    /// Queues `text` for the UI thread to append (walk's
    /// `LogView.PostAppendText`); safe from any thread. The
    /// generation rides along, so text queued for a destroyed
    /// view is dropped rather than delivered to a new widget
    /// that inherited the native id.
    pub fn send(&self, text: &str) {
        sys::queue_posted_text(self.id, self.generation, text);
        sys::post_wake(self.id, self.generation);
    }
}

/// walk's `LogView.Write`: writes land as appended lines — one
/// queued entry per [`write!`](std::write) call (the formatted
/// value is queued whole; going through the default `write` would
/// queue every format fragment as its own line), separated like
/// `append_text` separates lines. Unlike walk (which appends
/// `"\r\n"` after every write), line separation does not come
/// from this impl, so callers write the content without a
/// trailing newline.
impl std::io::Write for LogOutput {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.send(&String::from_utf8_lossy(buf));
        Ok(buf.len())
    }

    fn write_fmt(&mut self, args: std::fmt::Arguments<'_>) -> std::io::Result<()> {
        self.send(&format!("{args}"));
        Ok(())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
