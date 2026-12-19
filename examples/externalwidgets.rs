//! The `externalwidgets` example, ported from walk's
//! `examples/externalwidgets`: application-registered window
//! classes hosting custom children — the green `MyWidget`s and
//! a push button.
//!
//! Adaptations: walk's `MyPushButton` wraps the button with a
//! custom `WndProc` (`InitWrapperWindow`) to log `WM_LBUTTONDOWN`
//! — xui does not subclass system-class controls, so the log
//! goes through the portable `on_clicked` event instead (our
//! window procedure only sees widgets of classes registered
//! through `register_window_class`, which is what the three
//! `MyWidget`s are). On Linux and macOS the class name is a
//! Windows concept: the widgets are plain containers with the
//! same API (documented).

use xui::{
    register_window_class, Background, BoxLayout, Color, Container, ExternalWidget, MainWindow,
    PushButton, Size96, Widget,
};

fn main() -> xui::Result<()> {
    // walk's init(): register the class before creating it.
    register_window_class("MyWidget Class")?;

    let mw = MainWindow::new()?;
    mw.set_title("xui External Widgets Example")?;
    mw.set_size(Size96::new(400, 300));
    mw.set_layout(BoxLayout::horizontal());

    for name in ["a", "b", "c"] {
        let widget = ExternalWidget::new(&mw, "MyWidget Class")?;
        widget.set_name(name);
        // walk: `bg := walk.NewSolidColorBrush(walk.RGB(0, 255, 0));
        // w.SetBackground(bg)` — the stage-34 background.
        widget.set_background(Some(Background::Solid(Color::rgb(0, 255, 0))));
        // walk logs WM_LBUTTONDOWN (with the position) from the
        // custom WndProc; our class runs our window procedure, so
        // the portable mouse event carries it. The handler keeps
        // only the name — capturing the widget itself would be
        // the Rc cycle the widget docs warn about (the payload
        // reads through `current_mouse_event` on a Weak handle).
        widget.mouse_down().attach({
            let name = name.to_string();
            move || println!("{name}: mouse down")
        });
    }

    // walk's MyPushButton (see the header for the subclassing
    // difference).
    let button = PushButton::new(&mw)?;
    button.set_text("MyPushButton")?;
    button.on_clicked(|| {
        println!("MyPushButton: clicked");
    });

    mw.run()?;
    Ok(())
}
