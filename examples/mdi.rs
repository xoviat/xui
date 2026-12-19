//! The `mdi` example, ported from walk's `examples/mdi`: a
//! frame with a Window menu (Cascade/Tile/Arrange/Close All),
//! three documents created on start, a File menu, and a status
//! bar that names the active document — with the standard MDI
//! keyboard (Ctrl+F6/Ctrl+Shift+F6 switch, Ctrl+F4 closes)
//! coming from Windows itself through `DefFrameProc`, as in
//! walk.
//!
//! Platform note: MDI is **Windows-only** — GTK has no child
//! windows inside a window (walk's multiplatform note decides
//! it: unsupported, not tabs). On Linux and macOS every MDI
//! call returns `Error::Unsupported` and this example says so
//! and exits cleanly.
//!
//! Adaptations: walk's `OnClosing` prompt lives on the child
//! and fires for every close (including the user's X); xui has
//! no cancelable closing event yet, so the dirty check runs in
//! the File→Close action instead (documented). Ctrl+N is not
//! declared — xui has no shortcut API yet — but File→New works
//! from the menu.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use xui::{
    Action, Application, MdiMainWindow, Menu, MenuBar, MsgBoxStyle, PushButton, StatusBar,
    StatusBarItem, TextEdit, Widget,
};

// Which documents have unsaved edits (walk's `document.dirty`)
// — keyed by the title so the Close action can ask about the
// active one.
thread_local! {
    static DIRTY: RefCell<HashMap<String, Rc<std::cell::Cell<bool>>>> =
        RefCell::new(HashMap::new());
}

fn main() {
    let frame = match MdiMainWindow::new() {
        Ok(frame) => frame,
        Err(error) => {
            // The API is documented Windows-only; say so and
            // leave (the example is a no-op elsewhere).
            eprintln!("mdi is Windows-only: {error}");
            return;
        }
    };

    if let Err(error) = run(frame) {
        eprintln!("{error}");
    }
}

fn run(frame: MdiMainWindow) -> xui::Result<()> {
    frame.set_title("xui MDI Example")?;
    frame.set_size(xui::Size96::new(800, 600));

    // The Window menu: Windows appends the child list to it and
    // marks the active one (walk's SetWindowMenu).
    let cascade = Action::new();
    cascade.set_text("&Cascade");
    cascade.on_triggered({
        let frame = frame.clone();
        move || {
            let _ = frame.cascade();
        }
    });
    let tile_h = Action::new();
    tile_h.set_text("Tile &Horizontally");
    tile_h.on_triggered({
        let frame = frame.clone();
        move || {
            let _ = frame.tile_horizontally();
        }
    });
    let tile_v = Action::new();
    tile_v.set_text("Tile &Vertically");
    tile_v.on_triggered({
        let frame = frame.clone();
        move || {
            let _ = frame.tile_vertically();
        }
    });
    let arrange = Action::new();
    arrange.set_text("&Arrange Icons");
    arrange.on_triggered({
        let frame = frame.clone();
        move || {
            let _ = frame.arrange_icons();
        }
    });
    let close_all = Action::new();
    close_all.set_text("Close A&ll");
    close_all.on_triggered({
        let frame = frame.clone();
        move || {
            frame.close_all_mdi_children();
        }
    });
    let window_menu = Menu::new()
        .action(cascade)
        .action(tile_h)
        .action(tile_v)
        .action(arrange)
        .separator()
        .action(close_all);
    frame.set_window_menu(&window_menu)?;

    // The frame's menu bar: File + Window (walk's MenuItems).
    let new_action = Action::new();
    new_action.set_text("&New");
    new_action.on_triggered({
        let frame = frame.clone();
        move || new_document(&frame)
    });
    let close_action = Action::new();
    close_action.set_text("&Close");
    close_action.on_triggered({
        let frame = frame.clone();
        move || {
            let Some(child) = frame.active_mdi_child() else {
                return;
            };
            // walk's dirty prompt (its OnClosing) — asked here
            // because xui has no cancelable closing event yet.
            let dirty = DIRTY.with(|dirty| {
                dirty.borrow().get(&child.title()).cloned()
            });
            if dirty
                .as_ref()
                .map(|dirty| dirty.get())
                .unwrap_or(false)
            {
                let answer = xui::msg_box(
                    "Close",
                    &format!("{} has changes. Close it anyway?", child.title()),
                    MsgBoxStyle::YES_NO | MsgBoxStyle::ICON_QUESTION,
                )
                .unwrap_or(xui::IDNO);
                if answer != xui::IDYES {
                    return;
                }
            }
            child.close();
        }
    });
    let exit_action = Action::new();
    exit_action.set_text("E&xit");
    exit_action.on_triggered(|| Application::get().exit(0));
    let bar = MenuBar::new()
        .menu(
            "&File",
            Menu::new()
                .action(new_action)
                .action(close_action)
                .separator()
                .action(exit_action),
        )
        .menu("&Window", window_menu);
    frame.set_menu(&bar)?;

    // The status bar names the active document (walk's
    // StatusBarItems + OnActiveMdiChildChanged).
    let status = StatusBar::new(&frame)?;
    let item = StatusBarItem::new();
    item.set_text("No document")?;
    item.set_width(300)?;
    status.items().add(item.clone())?;
    let frame_for_events = frame.clone();
    frame.on_active_mdi_child_changed(move || {
        let text = frame_for_events
            .active_mdi_child()
            .map(|child| format!("Active: {}", child.title()))
            .unwrap_or_else(|| "No document".to_string());
        let _ = item.set_text(&text);
    });

    // walk creates three documents up front.
    for _ in 0..3 {
        new_document(&frame);
    }

    frame.run()?;
    Ok(())
}

/// One document: a titled child with a text edit whose first
/// change marks it dirty (walk's `document` with its TextEdit
/// and OnTextChanged).
fn new_document(frame: &MdiMainWindow) {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let index = COUNTER.fetch_add(1, Ordering::SeqCst) + 1;
    let name = format!("Document {index}");

    let child = match frame.new_child() {
        Ok(child) => child,
        Err(error) => {
            eprintln!("{error}");
            return;
        }
    };
    if let Err(error) = child.set_title(&name) {
        eprintln!("{error}");
        return;
    }
    child.set_bounds(xui::Rectangle::new(0, 0, 400, 250));

    // walk: TextEdit{VScroll: true, OnTextChanged: dirty} +
    // a Clear button under it.
    let dirty = Rc::new(std::cell::Cell::new(false));
    DIRTY.with(|dirty_map| {
        dirty_map.borrow_mut().insert(name.clone(), dirty.clone());
    });
    let edit = match TextEdit::new(&child) {
        Ok(edit) => edit,
        Err(error) => {
            eprintln!("{error}");
            return;
        }
    };
    edit.set_bounds(xui::Rectangle::new(8, 8, 384, 180));
    {
        let dirty = dirty.clone();
        edit.on_text_changed(move || {
            if !dirty.get() {
                dirty.set(true);
            }
        });
    }
    let clear = match PushButton::new(&child) {
        Ok(button) => button,
        Err(error) => {
            eprintln!("{error}");
            return;
        }
    };
    clear.set_text("Clear").expect("set_text");
    clear.set_bounds(xui::Rectangle::new(8, 200, 75, 23));
    {
        let edit = edit.clone();
        clear.on_clicked(move || {
            let _ = edit.set_text("");
        });
    }

    child.activate().expect("activate");
}
