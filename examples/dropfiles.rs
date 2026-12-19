//! Port of walk's dropfiles example: dropping files from the
//! explorer onto the window lists them in a read-only text edit.

use xui::{BoxLayout, Container, MainWindow, Size, TextEdit, Widget};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk DropFiles Example")?;
    mw.set_min_max_size(Size::new(320, 240), Size::default());
    mw.set_layout(BoxLayout::vertical());

    let edit = TextEdit::new(&mw)?;
    edit.set_read_only(true)?;
    edit.set_text("Drop files here, from windows explorer...")?;

    // walk: OnDropFiles gets the paths as an argument; xui's
    // handler reads them from the window (event + payload
    // accessor, as with LinkLabel's current link).
    {
        let window = mw.clone();
        let edit = edit.clone();
        mw.on_drop_files(move || {
            let files = window.current_drop_files();
            let text = files
                .iter()
                .map(|file| file.display().to_string())
                .collect::<Vec<_>>()
                .join("\r\n");
            let _ = edit.set_text(&text);
        });
    }

    mw.run()?;
    Ok(())
}
