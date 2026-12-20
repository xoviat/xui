//! A static text label, port of walk's `Label`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::layout::Orientation;
use crate::event::Event;
use crate::sys;
use crate::widgets::create_child;

/// A single-line or multi-line text label.
#[derive(Clone)]
pub struct Label(pub(crate) Rc<Core>);

impl Label {
    /// Creates a label as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<Label> {
        let core = create_child(Kind::Label, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(Label(core))
    }

    /// Returns the label's text.
    pub fn text(&self) -> String {
        sys::get_text(self.0.id)
    }

    /// Sets the label's text. Relayouts, as walk does: a label's size
    /// hint is its text size.
    pub fn set_text(&self, text: &str) -> Result<()> {
        if self.text() == text {
            return Ok(());
        }
        sys::set_text(self.0.id, text)?;
        self.request_layout();
        // The relayout may resize the control after the native
        // text change invalidated its *old* bounds; invalidate
        // the final area so the first frame is complete (gh-16).
        sys::invalidate(self.0.id);
        self.0.raise_text_changed();
        Ok(())
    }

    /// The event raised when the text changes.
    pub fn text_changed(&self) -> Event {
        self.0.text_changed.clone()
    }

    /// Convenience for [`Label::text_changed`].
    pub fn on_text_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.text_changed.attach(handler);
    }
}

impl crate::core::sealed::Sealed for Label {}

impl Widget for Label {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::GetUpdateRect;
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

    /// gh-16: after `set_text` grows a label, the pending update
    /// region must cover the whole *new* client area. That is
    /// the contract that makes the first on-screen frame
    /// complete — and what a `PrintWindow` capture would mask,
    /// since `PrintWindow` repaints on request.
    #[test]
    fn set_text_invalidates_the_whole_new_client_area() {
        let mw = crate::MainWindow::new().expect("MainWindow::new");
        mw.set_size(crate::Size96::new(420, 300));
        mw.set_layout(crate::BoxLayout::vertical());
        let label = Label::new(&mw).expect("Label::new");
        label.set_text("short").expect("set_text");
        mw.set_visible(true);
        // The first layout and paint run; the update region is
        // empty again afterwards.
        crate::Application::get().pump_events();
        crate::Application::get().pump_events();

        let hwnd = HWND(label.0.id as *mut _);
        let mut update = RECT::default();
        let pending = unsafe { GetUpdateRect(hwnd, Some(std::ptr::from_mut(&mut update)), false) };
        assert!(
            !pending.as_bool(),
            "the first paint consumed the update region"
        );

        label
            .set_text("a much longer status value that must re-measure")
            .expect("set_text");

        // No pump in between: the contract is about the state
        // set_text leaves behind, not about a later repaint.
        let mut update = RECT::default();
        let pending = unsafe { GetUpdateRect(hwnd, Some(std::ptr::from_mut(&mut update)), false) };
        assert!(pending.as_bool(), "set_text must leave a pending update");
        let mut client = RECT::default();
        unsafe { GetClientRect(hwnd, &mut client) }.expect("GetClientRect");
        assert_eq!(
            (update.left, update.top, update.right, update.bottom),
            (client.left, client.top, client.right, client.bottom),
            "the update region must cover the whole new client area              (got {update:?} vs {client:?})"
        );
    }
}
