//! The smallest complete xui program: a window with a label and a
//! push button, using walk's box layout.

use xui::{BoxLayout, Container, Label, MainWindow, PushButton, Size96};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("xui hello")?;
    mw.set_size(Size96::new(480, 240));
    mw.set_layout(BoxLayout::vertical());

    let label = Label::new(&mw)?;
    label.set_text("Hello from xui!")?;

    let button = PushButton::new(&mw)?;
    button.set_text("Click me")?;

    let clicks = std::cell::Cell::new(0u32);
    let label = label.clone();
    button.on_clicked(move || {
        clicks.set(clicks.get() + 1);
        let _ = label.set_text(&format!("Clicked {} time(s).", clicks.get()));
    });

    mw.run()?;
    Ok(())
}
