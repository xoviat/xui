//! Port of walk's actions example: menu actions, a submenu filled
//! before install, checkable actions, a toggle condition and
//! message boxes.
//!
//! Deviations from walk, following xui's scope rules: no data
//! binding (walk's `Bind` conditions become handlers calling the
//! setters directly), no shortcuts, no toolbar, no context menu,
//! no images and no accessibility help strings — none of those
//! exist in xui yet. The "Recent" submenu is filled before
//! `set_menu`: xui's v1 menus rebuild from portable state rather
//! than being mutated after installation.

use std::cell::Cell;
use std::rc::Rc;

use xui::declarative as d;
use xui::d;
use xui::{
    msg_box, Action, Application, Menu, MenuBar, MsgBoxStyle, Size96,
};

fn open_dialog() {
    let _ = msg_box(
        "Open",
        "Pretend to open a file...",
        MsgBoxStyle::ICON_INFORMATION,
    );
}

fn main() -> xui::Result<()> {
    let ui = d! {
        MainWindow("Walk Actions Example") {
            size: Size96::new(300, 200),
            layout: d::Layout::vbox(),
            children: vec![
                d!(CheckBox("enabledCB", "Open / Special Enabled")).into(),
                d!(PushButton("toggle", "Enable Special Mode")).into(),
            ],
        }
    }
    .build()?;

    // walk sets this through the declarative struct's Checked
    // field; xui's check boxes take it after build.
    let enabled_cb = ui.check_box("enabledCB")?;
    enabled_cb.set_checked(true);

    // --- the actions (walk's openAction, showAboutBoxAction, ...) ---
    let open = Action::new();
    open.set_text("&Open");
    open.on_triggered(open_dialog);

    let about = Action::new();
    about.set_text("About");
    about.on_triggered(|| {
        let _ = msg_box(
            "About",
            "Walk Actions Example",
            MsgBoxStyle::ICON_INFORMATION,
        );
    });

    let exit = Action::new();
    exit.set_text("E&xit");
    exit.on_triggered(|| Application::get().exit(0));

    // walk's Special starts disabled: the "isSpecialMode"
    // condition is unsatisfied until the toggle button flips it.
    let special = Action::new();
    special.set_text("Special");
    special.set_enabled(false);
    special.on_triggered(|| {
        let _ = msg_box("Special", "Nothing to see here.", MsgBoxStyle::ICON_INFORMATION);
    });

    let new_a = Action::new();
    new_a.set_text("A");
    new_a.on_triggered(|| {
        let _ = msg_box(
            "New",
            "Newing something up... or not.",
            MsgBoxStyle::ICON_INFORMATION,
        );
    });
    let new_b = Action::new();
    new_b.set_text("B");
    new_b.on_triggered(|| {
        let _ = msg_box(
            "New",
            "Newing something up... or not.",
            MsgBoxStyle::ICON_INFORMATION,
        );
    });
    let new_c = Action::new();
    new_c.set_text("C");
    new_c.on_triggered(|| {
        let _ = msg_box(
            "New",
            "Newing something up... or not.",
            MsgBoxStyle::ICON_INFORMATION,
        );
    });

    // The View actions are checkable (walk binds their Checked).
    let mut view_actions = Vec::new();
    for text in ["X", "Y", "Z"] {
        let action = Action::new();
        action.set_text(text);
        action.set_checkable(true);
        action.on_triggered(|| {
            let _ = msg_box(
                "Change View",
                "By now you may have guessed it. Nothing changed.",
                MsgBoxStyle::ICON_INFORMATION,
            );
        });
        view_actions.push(action);
    }

    // --- the condition chain (walk's Bind expressions) ---
    let special_mode = Rc::new(Cell::new(false));
    {
        let open = open.clone();
        let special = special.clone();
        let special_mode = special_mode.clone();
        enabled_cb.on_checked_changed({
            let enabled_cb = enabled_cb.clone();
            move || {
                let checked = enabled_cb.checked();
                // Bind("enabledCB.Checked") and
                // Bind("isSpecialMode && enabledCB.Checked").
                open.set_enabled(checked);
                special.set_enabled(special_mode.get() && checked);
            }
        });
    }
    {
        let special = special.clone();
        let special_mode = special_mode.clone();
        let enabled_cb = enabled_cb.clone();
        let toggle = ui.push_button("toggle")?;
        let watched = toggle.clone();
        toggle.on_clicked(move || {
            let now = !special_mode.get();
            special_mode.set(now);
            let _ = watched.set_text(if now {
                "Disable Special Mode"
            } else {
                "Enable Special Mode"
            });
            special.set_enabled(now && enabled_cb.checked());
        });
    }

    // --- the menu bar (walk's MenuItems) ---
    let recent = Menu::new()
        .action({
            let action = Action::new();
            action.set_text("Foo");
            action.on_triggered(open_dialog);
            action
        })
        .action({
            let action = Action::new();
            action.set_text("Bar");
            action.on_triggered(open_dialog);
            action
        })
        .action({
            let action = Action::new();
            action.set_text("Baz");
            action.on_triggered(open_dialog);
            action
        });

    let file = Menu::new()
        .action(open.clone())
        .submenu("Recent", recent)
        .separator()
        .action(exit);
    let mut view = Menu::new();
    for action in &view_actions {
        view = view.action(action.clone());
    }
    let help = Menu::new().action(about);

    let bar = MenuBar::new()
        .menu("File", file)
        .menu("View", view)
        .menu("Help", help);
    ui.set_menu(&bar)?;

    ui.run()?;
    Ok(())
}
