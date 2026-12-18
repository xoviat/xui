//! Port of walk's LinkLabel example: a label with multiple links;
//! activating one reports its id and URL.
//!
//! walk logs through Go's builtin `log` and caps the label with
//! `MaxSize` — a 1/96-inch value; this example prints to stdout
//! and caps in native pixels (same number at 96 dpi). The link
//! markup is walk's own syntax, handed to the platform as-is
//! (SysLink reads it natively; the GTK port converts it).

use xui::{BoxLayout, Container, LinkLabel, MainWindow, Size, Widget};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk LinkLabel Example")?;
    mw.set_min_max_size(Size::new(300, 200), Size::default());
    mw.set_layout(BoxLayout::vertical());

    let label = LinkLabel::new(&mw)?;
    label.set_text(
        "I can contain multiple links like <a id=\"this\" href=\"https://golang.org\">this</a> \
         or <a id=\"that\" href=\"https://github.com/lxn/walk\">that one</a>.",
    )?;
    // walk: MaxSize: Size{Width: 100, Height: 0} — the cap makes
    // the label wrap at 100 wide.
    label.set_min_max_size(Size::default(), Size::new(100, 0));
    {
        // walk: OnLinkActivated: log.Printf("id: ..., url: ...")
        let watched = label.clone();
        label.on_link_activated(move || {
            if let Some(link) = watched.current_link() {
                println!("id: '{}', url: '{}'", link.id, link.url);
            }
        });
    }

    mw.run()?;
    Ok(())
}
