//! A multiline text edit, port of walk's `TextEdit`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// The line ending the platform's edit control stores: Win32
/// multiline edits ignore a bare `\n`, so hosts join with `\n`
/// and the conversion happens here, at the boundary.
#[cfg(windows)]
const NEWLINE: &str = "\r\n";
#[cfg(not(windows))]
const NEWLINE: &str = "\n";

/// Portable form: every line break is `\n`. What hosts read
/// from [`TextEdit::text`] and write to [`TextEdit::set_text`].
fn portable(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The platform form of `text`: portable line breaks converted
/// to what the control stores.
fn platform(text: &str) -> String {
    portable(text).replace('\n', NEWLINE)
}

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
        // Portable line endings out: a Win32 control stores
        // \r\n, hosts must not have to know that (gh-14).
        portable(&sys::get_text(self.0.id))
    }

    /// Replaces the text; raises [`text_changed`](TextEdit::text_changed)
    /// exactly once when it differs (walk publishes from `SetText`
    /// too: a multiline edit's `WM_SETTEXT` does not raise
    /// `EN_CHANGE` on Windows).
    pub fn set_text(&self, text: &str) -> Result<()> {
        // `text()` is already portable, so compare the input in
        // its portable form: "a\r\nb" and "a\nb" are the same
        // text (gh-14).
        if self.text() == portable(text) {
            return Ok(());
        }
        sys::set_text(self.0.id, &platform(text))?;
        self.0.raise_text_changed();
        // Compact height re-measures; walk does the same when the
        // line count changes.
        if self.0.compact_height.get() {
            self.request_layout();
            // The relayout may resize the control after the native
            // text change invalidated its *old* bounds; invalidate
            // the final area so the first frame is complete (gh-16).
            sys::invalidate(self.0.id);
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
        // Join portably; set_text converts to the platform
        // ending on the way down (gh-14 — the hardcoded \r\n
        // put a literal CR in front of every appended line on
        // Unix).
        self.set_text(&format!("{current}\n{text}"))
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
}

/// Drains what [`LogView::output`](crate::LogView::output)
/// queued for `id`, on the UI thread — the two backends' wakeup
/// calls this (walk's `TEM_APPENDTEXT` handling in
/// `LogView.WndProc`).
pub(crate) fn drain_posted_text(id: sys::NativeId, generation: u32) {
    let posted = sys::take_posted_text(id, generation);
    if posted.is_empty() {
        return;
    }
    let Some(core) = sys::lookup(id) else {
        return;
    };
    if !matches!(core.kind, Kind::TextEdit | Kind::LogView) {
        return;
    }
    let edit = TextEdit(core);
    for text in posted {
        let _ = edit.append_text(&text);
    }
}

impl crate::core::sealed::Sealed for TextEdit {}

impl Widget for TextEdit {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// gh-14: the boundary normalization — portable in, platform
    /// out, and back to portable on read — so `set_text("a\nb")`
    /// round-trips on every platform.
    #[test]
    fn line_endings_normalize_at_the_boundary() {
        assert_eq!(portable("a\r\nb"), "a\nb", "CRLF becomes LF");
        assert_eq!(portable("a\rb"), "a\nb", "a lone CR becomes LF");
        assert_eq!(portable("a\nb"), "a\nb", "LF stays LF");

        let stored = platform("a\nb");
        #[cfg(windows)]
        assert_eq!(stored, "a\r\nb", "the Win32 control needs CRLF");
        #[cfg(not(windows))]
        assert_eq!(stored, "a\nb", "Unix controls store LF");
        assert_eq!(portable(&stored), "a\nb", "read back portable");

        // Multi-line joins stay round-trippable.
        let joined = platform(&format!("{}\n{}", portable("a\rb"), "c"));
        assert_eq!(portable(&joined), "a\nb\nc");
    }
}
