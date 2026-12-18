//! A multiline text edit, port of walk's `TextEdit`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// A multiline edit control (`ES_MULTILINE`/`ES_WANTRETURN` on
/// Windows, a text view in a scrolled window on GTK), port of
/// walk's `TextEdit`.
///
/// The event contract mirrors [`LineEdit`](crate::LineEdit): text
/// changes are native-driven (`EN_CHANGE` / the GTK buffer), so
/// both user edits and [`set_text`](TextEdit::set_text) announce
/// exactly once.
#[derive(Clone)]
pub struct TextEdit(pub(crate) Rc<Core>);

impl TextEdit {
    /// Creates a multiline text edit as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<TextEdit> {
        let core = create_child(Kind::TextEdit, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(TextEdit(core))
    }

    /// Returns the text.
    pub fn text(&self) -> String {
        sys::get_text(self.0.id)
    }

    /// Replaces the text; raises [`text_changed`](TextEdit::text_changed)
    /// exactly once when it differs (walk publishes from `SetText`
    /// too: a multiline edit's `WM_SETTEXT` does not raise
    /// `EN_CHANGE` on Windows).
    pub fn set_text(&self, text: &str) -> Result<()> {
        if self.text() == text {
            return Ok(());
        }
        sys::set_text(self.0.id, text)?;
        self.0.raise_text_changed();
        // Compact height re-measures; walk does the same when the
        // line count changes.
        if self.0.compact_height.get() {
            self.request_layout();
        }
        Ok(())
    }

    /// Appends to the text (and raises `text_changed` if anything
    /// changed). walk positions the caret via `EM_REPLACESEL`;
    /// xui's portable form does not manage the caret yet.
    pub fn append_text(&self, text: &str) -> Result<()> {
        let current = self.text();
        if current.is_empty() {
            return self.set_text(text);
        }
        self.set_text(&format!("{current}\r\n{text}"))
    }

    /// Returns whether the edit is read-only.
    pub fn read_only(&self) -> bool {
        sys::read_only(self.0.id)
    }

    /// Makes the edit read-only (walk's `SetReadOnly`).
    pub fn set_read_only(&self, read_only: bool) -> Result<()> {
        sys::set_read_only(self.0.id, read_only)
    }

    /// Returns whether the height follows the wrapped text instead
    /// of filling the box (walk's `CompactHeight`). Only compact
    /// edits carry a height-for-width function into the layout —
    /// this is what activates the dormant hfw branches of the port.
    pub fn compact_height(&self) -> bool {
        self.0.compact_height.get()
    }

    /// Sets compact height; relayouts, since both the layout flags
    /// and the height-for-width behavior change.
    pub fn set_compact_height(&self, compact: bool) {
        if self.0.compact_height.replace(compact) != compact {
            self.request_layout();
        }
    }

    /// The event raised when the text changes — by the user or by
    /// [`set_text`](TextEdit::set_text).
    pub fn text_changed(&self) -> Event {
        self.0.text_changed.clone()
    }

    /// Convenience for [`TextEdit::text_changed`].
    pub fn on_text_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.text_changed.attach(handler);
    }

    /// A `Send` handle that appends to this edit from any thread —
    /// walk's `LogView.PostAppendText` (its channel plus
    /// `TEM_APPENDTEXT`): text is queued by native id and lands on
    /// the UI thread, so the widget handles themselves stay
    /// single-threaded. See [`TextSender::send`].
    pub fn text_sender(&self) -> TextSender {
        TextSender { id: self.0.id }
    }
}

/// A `Send`/`Clone` handle for appending to a
/// [`TextEdit`](crate::TextEdit) from other threads, returned by
/// [`TextEdit::text_sender`]. The text is queued and the UI thread
/// woken; each drained line appends through the normal path,
/// publishing `text_changed` as [`TextEdit::append_text`] does.
#[derive(Clone, Copy, Debug)]
pub struct TextSender {
    id: sys::NativeId,
}

impl TextSender {
    /// Queues `text` for the UI thread to append (walk's
    /// `LogView.PostAppendText`); safe from any thread.
    pub fn send(&self, text: &str) {
        sys::queue_posted_text(self.id, text);
        sys::post_wake(self.id);
    }
}

/// Drains what [`TextSender::send`] queued for `id`, on the UI
/// thread — the two backends' wakeup calls this (walk's
/// `TEM_APPENDTEXT` handling in `LogView.WndProc`).
pub(crate) fn drain_posted_text(id: sys::NativeId) {
    let posted = sys::take_posted_text(id);
    if posted.is_empty() {
        return;
    }
    let Some(core) = sys::lookup(id) else {
        return;
    };
    if core.kind != Kind::TextEdit {
        return;
    }
    let edit = TextEdit(core);
    for text in posted {
        let _ = edit.append_text(&text);
    }
}

impl Widget for TextEdit {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
