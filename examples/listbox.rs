//! Port of walk's list box example: environment variable names in
//! a list; selecting one shows its value in a read-only edit, and
//! activating one shows it in a message box.
//!
//! Deviations from walk: the list and the edit share a horizontal
//! box instead of an `HSplitter` (xui has no splitter yet), and
//! walk's `EnvModel` becomes a plain name/value vector built here
//! (xui has no data binding).

use std::env;

use xui::{
    msg_box, BoxLayout, Composite, Container, ListBox, MainWindow, Margins, MsgBoxStyle,
    Size96, TextEdit,
};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk ListBox Example")?;
    mw.set_size(Size96::new(300, 400));
    let layout = BoxLayout::vertical();
    layout.set_margins(Margins::new(0, 0, 0, 0));
    mw.set_layout(layout);

    // walk's EnvModel: names are the items, values go to the edit
    // (walk converts ';' to newlines the same way).
    let env_items: Vec<(String, String)> = env::vars()
        .map(|(name, value)| (name, value.replace(';', "\r\n")))
        .collect();

    // The list and the value edit side by side (walk's
    // HSplitter).
    let pane = Composite::new(&mw)?;
    pane.set_layout(BoxLayout::horizontal());

    let list = ListBox::new(&pane)?;
    list.set_items(env_items.iter().map(|(name, _)| name.clone()));

    let edit = TextEdit::new(&pane)?;
    edit.set_read_only(true).expect("set_read_only");

    {
        let edit = edit.clone();
        let items = env_items.clone();
        let watched = list.clone();
        // walk's lb_CurrentIndexChanged: show the value of the
        // selected name.
        list.on_current_index_changed(move || {
            let index = watched.current_index();
            if let Some((_, value)) = items.get(index as usize) {
                let _ = edit.set_text(value);
            }
        });
    }
    {
        // walk's lb_ItemActivated: show the value in a box.
        let items = env_items.clone();
        let watched = list.clone();
        list.on_item_activated(move || {
            let index = watched.current_index();
            if let Some((_, value)) = items.get(index as usize) {
                let _ = msg_box("Value", value, MsgBoxStyle::ICON_INFORMATION);
            }
        });
    }

    mw.run()?;
    Ok(())
}
