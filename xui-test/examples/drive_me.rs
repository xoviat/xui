//! The GUI `xui-test`'s own tests drive: a tab widget with two
//! pages, a push button that rewrites a label, and a line edit —
//! the controls the interaction API targets. Built as an example
//! so `cargo build -p xui-test --example drive_me` produces the
//! binary the test launches.

use xui::{BoxLayout, Container, Label, LineEdit, MainWindow, PushButton, Size96, TabWidget};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("xui-test drive me")?;
    mw.set_size(Size96::new(480, 320));
    mw.set_layout(BoxLayout::vertical());

    let tabs = TabWidget::new(&mw)?;

    // Page one: a button whose click is visible in a label.
    let first = tabs.add_page("First")?;
    let status = Label::new(&first)?;
    status.set_text("Nothing clicked yet.")?;
    let button = PushButton::new(&first)?;
    button.set_text("Click me")?;
    let status_on_click = status.clone();
    button.on_clicked(move || {
        let _ = status_on_click.set_text("Clicked.");
    });

    // Page two: an edit the test types into.
    let second = tabs.add_page("Second")?;
    let hint = Label::new(&second)?;
    hint.set_text("Type into the box below.")?;
    let edit = LineEdit::new(&second)?;
    edit.set_text("")?;

    mw.run()?;
    Ok(())
}
