//! The `notifyicon` example, ported from walk's
//! `examples/notifyicon/notifyicon.go`: an icon in the taskbar
//! notification area with a tool tip, a balloon, a context menu
//! and an activated handler — no visible window of its own.
//!
//! Platform note: the tray is a Windows feature (walk's source is
//! `//go:build windows`; GTK4 removed the tray API). On Linux and
//! macOS this example still runs — the window shows (xui's `run`
//! shows the window; walk's `Form.Run` does not), the calls are
//! no-ops, and the tray is simply not there.

use xui::{Action, Application, Icon, MainWindow, Menu, NotifyIcon};

const STOP_ICO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/img/stop.ico");

fn main() -> xui::Result<()> {
    // We need a main window for the message loop; walk's example
    // never shows it (see the platform note above).
    let mw = MainWindow::new()?;
    mw.set_title("xui NotifyIcon Example")?;

    // We load our icon from a file — decoding is the
    // application's job, so the example decodes and hands xui the
    // pixels (walk's NewIconFromFile decodes internally).
    let icon = Icon::from_image(image::open(STOP_ICO)?.to_rgba8());

    // Create the notify icon and make sure we clean it up on exit.
    let ni = NotifyIcon::new(&mw)?;

    // Set the icon and a tool tip text.
    ni.set_icon(Some(&icon))?;
    ni.set_tool_tip("Click or press Enter for info, or use the context menu to exit.")?;

    // When the icon is clicked or selected with the keyboard
    // (Windows+B, then Enter), bring up our balloon. The handler
    // holds a weak handle — the event lives inside the icon.
    ni.on_activated({
        let weak = ni.downgrade();
        let icon = icon.clone();
        move || {
            if let Some(ni) = weak.upgrade() {
                let _ = ni.show_custom(
                    "xui NotifyIcon Example",
                    "There are multiple ShowX methods sporting different icons.",
                    Some(&icon),
                );
            }
        }
    });

    // We put an exit action into the context menu.
    let exit_action = Action::new();
    exit_action.set_text("E&xit");
    exit_action.on_triggered(|| Application::get().exit(0));
    ni.set_context_menu(Menu::new().action(exit_action));

    // The notify icon is hidden initially, so we have to make it
    // visible.
    ni.set_visible(true)?;

    // Now that the icon is visible, we can bring up an info
    // balloon.
    ni.show_info(
        "xui NotifyIcon Example",
        "Click the icon to show again.",
    )?;

    // Run the message loop.
    mw.run()?;

    // walk's `defer ni.Dispose()`.
    ni.dispose()?;
    Ok(())
}
