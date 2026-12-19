//! A label with clickable links, port of walk's `LinkLabel`.
//!
//! walk uses the Win32 `SysLink` control: the text carries link
//! markup — `<a id="..." href="...">text</a>`, as in walk's
//! example — and activation arrives through `NM_CLICK`/`NM_RETURN`
//! with the link's id and URL. xui keeps that text syntax
//! portable: GTK's markup label parses the same `<a>` tags (its
//! Pango markup has no `id` attribute, so `set_text` records the
//! ids alongside and offers `title`, which Pango does understand;
//! raw markup round-trips through the stored text).
//!
//! walk also exposes per-link state (`Enabled`/`Focused`/
//! `Visited` via `LM_GETITEM`/`LM_SETITEM`); that is not ported
//! yet. And where walk passes the [`LinkLabelLink`] to the
//! handler, xui publishes first — the handler reads
//! [`current_link`](LinkLabel::current_link), the same shape as
//! `current_index_changed`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::event::Event;
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// The link the user activated (walk's `LinkLabelLink`): its
/// position among the links in the text, its `id` attribute, and
/// its URL. walk also offers state accessors here; see the module
/// docs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkLabelLink {
    /// Zero-based position of the link in the text.
    pub index: usize,
    /// The `id` attribute of the link (empty when the markup has
    /// none — the activation only carries the URL on GTK, where
    /// Pango markup has no `id`).
    pub id: String,
    /// The `href` URL.
    pub url: String,
}

/// A label whose links the user can click, port of walk's
/// `LinkLabel`.
#[derive(Clone)]
pub struct LinkLabel(pub(crate) Rc<Core>);

impl LinkLabel {
    /// Creates a link label as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<LinkLabel> {
        let core = create_child(Kind::LinkLabel, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(LinkLabel(core))
    }

    /// Returns the text, markup included, as set (walk's
    /// `Text`): stored portably rather than read from the widget
    /// — SysLink keeps the markup verbatim, but the GTK port
    /// rewrites it for Pango (see the module docs).
    pub fn text(&self) -> String {
        self.0.link_text.borrow().clone()
    }

    /// Sets the text — walk's link markup — and raises
    /// [`text_changed`], as walk's `SetText` does (its
    /// `WM_SETTEXT` publishes too). Invalid markup is the
    /// platform's problem, as in walk: SysLink and Pango both
    /// need specials like `&` escaped by the caller.
    ///
    /// [`text_changed`]: LinkLabel::text_changed
    pub fn set_text(&self, text: &str) -> Result<()> {
        if self.text() == text {
            return Ok(());
        }
        sys::set_text(self.0.id, text)?;
        *self.0.link_text.borrow_mut() = text.to_string();
        self.request_layout();
        self.0.raise_text_changed();
        Ok(())
    }

    /// The event raised when the text changes (walk's `Text`
    /// property event).
    pub fn text_changed(&self) -> Event {
        self.0.text_changed.clone()
    }

    /// Convenience for [`LinkLabel::text_changed`].
    pub fn on_text_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.text_changed.attach(handler);
    }

    /// The link the user just activated — read it from an
    /// [`link_activated`](LinkLabel::link_activated) handler
    /// (walk passes the link to its handler instead).
    pub fn current_link(&self) -> Option<LinkLabelLink> {
        self.0.current_link.borrow().clone()
    }

    /// Published when the user activates a link (walk's
    /// `LinkActivated`, from `NM_CLICK`/`NM_RETURN` on Windows and
    /// the label's `activate-link` on GTK).
    pub fn link_activated(&self) -> Event {
        self.0.link_activated.clone()
    }

    /// Convenience for [`LinkLabel::link_activated`].
    pub fn on_link_activated<F: Fn() + 'static>(&self, handler: F) {
        self.0.link_activated.attach(handler);
    }
}

impl crate::core::sealed::Sealed for LinkLabel {}

impl Widget for LinkLabel {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
