//! Builds a window the declarative way: declare the tree, build
//! it, look handles up by name, attach events, run.

use xui::declarative as d;
use xui::{Size96};

fn main() -> xui::Result<()> {
    let ui = d::MainWindow::new("Hello")
        .size(Size96::new(480, 240))
        .layout(d::Layout::vbox())
        .children(vec![
            d::Label::new("status", "Hello, xui!").into(),
            d::PushButton::new("go", "Click me").into(),
        ])
        .build()?;

    let status = ui.label("status")?;
    ui.push_button("go")?.on_clicked(move || {
        let _ = status.set_text("Clicked!");
    });

    ui.run()?;
    Ok(())
}
