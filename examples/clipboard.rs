//! Port of walk's clipboard example: Copy/Paste buttons over a
//! text edit.
//!
//! The clipboard itself comes from the `arboard` crate — a widely
//! used, cross-platform clipboard library used here as an
//! **example-only** dependency: xui's library does not depend on
//! it, and walk's `Clipboard()` has no xui counterpart yet.

use xui::{BoxLayout, Container, MainWindow, PushButton, Size96, TextEdit};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk Clipboard Example")?;
    mw.set_size(Size96::new(300, 200));
    mw.set_layout(BoxLayout::vertical());

    let copy = PushButton::new(&mw)?;
    copy.set_text("Copy")?;

    let paste = PushButton::new(&mw)?;
    paste.set_text("Paste")?;

    let edit = TextEdit::new(&mw)?;

    let edit_for_copy = edit.clone();
    copy.on_clicked(move || {
        if let Err(err) = arboard::Clipboard::new().and_then(|mut cb| cb.set_text(edit_for_copy.text())) {
            eprintln!("Copy: {err}");
        }
    });

    let edit_for_paste = edit.clone();
    paste.on_clicked(move || {
        match arboard::Clipboard::new().and_then(|mut cb| cb.get_text()) {
            Ok(text) => {
                let _ = edit_for_paste.set_text(&text);
            }
            Err(err) => eprintln!("Paste: {err}"),
        }
    });

    mw.run()?;
    Ok(())
}
