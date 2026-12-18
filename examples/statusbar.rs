//! Port of walk's statusbar example: a status bar with a
//! clickable item, tab-aligned texts, and a tooltip.
//!
//! walk docks the bar to the bottom of the main window itself; xui
//! takes it as the last child of the window's vertical box, which
//! puts it in the same place. Deviations: no icons yet (walk's
//! items show `check.ico`/`stop.ico` and swap them on click — the
//! clicked item toggles its text), so the icon-only fifth item is
//! left out.

use xui::{
    BoxLayout, Container, MainWindow, Margins, Size, StatusBar, StatusBarItem, Widget,
};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk Statusbar Example")?;
    mw.set_min_max_size(Size::new(600, 200), Size::default());
    let layout = BoxLayout::vertical();
    layout.set_margins(Margins::new(0, 0, 0, 0));
    mw.set_layout(layout);

    // The bar starts hidden and appears with its first item.
    let bar = StatusBar::new(&mw)?;

    // walk's first item: fixed width, clickable — it toggles its
    // text (and, in walk, its icon).
    let clickable = StatusBarItem::new();
    clickable.set_width(80)?;
    clickable.set_text("click")?;
    {
        let clicked = clickable.clone();
        clickable.on_clicked(move || {
            let next = if clicked.text() == "click" { "again" } else { "click" };
            let _ = clicked.set_text(next);
        });
    }
    bar.items().add(clickable)?;

    let left = StatusBarItem::new();
    left.set_text("left")?;
    left.set_tool_tip("no tooltip for me")?;
    bar.items().add(left)?;

    let center = StatusBarItem::new();
    center.set_text("\tcenter")?;
    bar.items().add(center)?;

    let right = StatusBarItem::new();
    right.set_text("\t\tright")?;
    bar.items().add(right)?;

    mw.run()?;
    Ok(())
}
