//! Port of walk's image viewer: one `Open` action shared by the
//! menu and the toolbar, a file dialog, and one tab per opened
//! image (an `ImageView` in `Shrink` mode).
//!
//! Deviations: walk's Open items carry `../img` icons — xui's icon
//! API is not ported, so menu items and the toolbar button are
//! text-only — and walk docks its toolbar at the window edge, xui
//! puts it first in the window's box (the same position). A page
//! whose image fails to load is left in place (walk discards it).

use std::cell::RefCell;
use std::rc::Rc;

use xui::{
    msg_box, Action, Application, BoxLayout, Container, FileDialog, ImageView, ImageViewMode,
    MainWindow, Margins, Menu, MenuBar, MsgBoxStyle, Size, Size96, TabWidget, ToolBar, Widget,
};

/// walk: `path.Base(strings.Replace(filePath, "\\", "/", -1))`.
fn basename(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk Image Viewer Example")?;
    mw.set_min_max_size(Size::new(320, 240), Size::default());
    mw.set_size(Size96::new(800, 600));
    let layout = BoxLayout::vertical();
    layout.set_margins(Margins::new(0, 0, 0, 0));
    mw.set_layout(layout);

    // walk's openAction — one instance behind menu and toolbar.
    let open = Action::new();
    open.set_text("&Open");
    let exit = Action::new();
    exit.set_text("E&xit");
    exit.on_triggered(|| Application::get().exit(0));
    let about = Action::new();
    about.set_text("About");
    about.on_triggered(|| {
        let _ = msg_box(
            "About Walk Image Viewer Example",
            "An example that demonstrates a tabbed image viewer.",
            MsgBoxStyle::ICON_INFORMATION,
        );
    });

    let menu = MenuBar::new()
        .menu(
            "File",
            Menu::new()
                .action(open.clone())
                .separator()
                .action(exit.clone()),
        )
        .menu("Help", Menu::new().action(about));
    mw.set_menu(&menu)?;

    // walk: ToolBarItems: []MenuItem{ActionRef{openAction}} — the
    // same action, so either surface triggers it.
    let tool_bar = ToolBar::new(&mw)?;
    tool_bar.add_action(&open)?;

    let tabs = TabWidget::new(&mw)?;

    // walk's openAction_Triggered → openImage: the dialog, then a
    // new page holding the image.
    let prev_path = Rc::new(RefCell::new(std::path::PathBuf::new()));
    open.on_triggered({
        let tabs = tabs.clone();
        let prev_path = prev_path.clone();
        move || {
            let mut dialog = FileDialog::new();
            dialog.set_title("Select an Image");
            dialog.set_filter(
                "Image Files (*.emf;*.bmp;*.exif;*.gif;*.jpeg;*.jpg;*.png;*.tiff)|\
                 *.emf;*.bmp;*.exif;*.gif;*.jpeg;*.jpg;*.png;*.tiff",
            );
            dialog.set_file_path(&*prev_path.borrow());
            let Ok(paths) = dialog.show_open() else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                // The dialog was cancelled.
                return;
            };

            let Ok(page) = tabs.add_page(&basename(&path)) else {
                return;
            };
            page.set_layout(BoxLayout::horizontal());
            let Ok(view) = ImageView::new(&page) else {
                return;
            };
            view.set_mode(ImageViewMode::Shrink);
            // The application decodes; xui takes the pixels.
            let Ok(decoded) = image::open(&path) else {
                return;
            };
            view.set_image(decoded.to_rgba8());
            let _ = tabs.set_current_index(tabs.page_count() as i32 - 1);
            *prev_path.borrow_mut() = path;
        }
    });

    mw.run()?;
    Ok(())
}
