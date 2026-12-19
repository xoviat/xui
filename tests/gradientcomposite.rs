//! GradientComposite and background contracts, portable across
//! backends: the three properties with their change events, the
//! background round-trip through `Widget::set_background`, and
//! the solid/gradient variants.

#![cfg(not(target_os = "macos"))]

mod support;

use support::UiTestLock;
use xui::{Background, Color, GradientComposite, MainWindow, Widget};

#[test]
fn gradient_composite_properties_and_background() {
    let _lock = UiTestLock::acquire();

    let mw = MainWindow::new().expect("MainWindow::new");
    let gc = GradientComposite::new(&mw).expect("GradientComposite::new");

    // The defaults (walk's zero values: not vertical, both colors
    // black, no background painted until a color changes).
    assert!(!gc.vertical(), "starts horizontal");
    assert_eq!(gc.color1(), Color::BLACK);
    assert_eq!(gc.color2(), Color::BLACK);
    assert!(gc.background().is_none(), "no background yet");

    // The change events fire once per real change (walk's
    // publishers dedupe equal values).
    let vertical_changes = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let color1_changes = std::rc::Rc::new(std::cell::Cell::new(0u32));
    gc.on_vertical_changed({
        let counter = vertical_changes.clone();
        move || counter.set(counter.get() + 1)
    });
    gc.on_color1_changed({
        let counter = color1_changes.clone();
        move || counter.set(counter.get() + 1)
    });

    gc.set_vertical(true);
    assert!(gc.vertical(), "vertical set");
    assert_eq!(vertical_changes.get(), 1, "one change event");
    gc.set_vertical(true);
    assert_eq!(vertical_changes.get(), 1, "no event for the same value");

    // Setting a color builds the gradient background (walk's
    // updateBackground) — the gradient runs first color to
    // second color.
    gc.set_color1(Color::rgb(255, 0, 0));
    assert_eq!(gc.color1(), Color::rgb(255, 0, 0));
    assert_eq!(color1_changes.get(), 1, "one color event");
    assert!(
        matches!(gc.background(), Some(Background::Gradient(_))),
        "a color change paints a gradient"
    );
    gc.set_color2(Color::rgb(0, 0, 255));
    assert_eq!(gc.color2(), Color::rgb(0, 0, 255));

    // The orientation change rebuilds it as vertical.
    gc.set_vertical(false);
    assert_eq!(vertical_changes.get(), 2, "second change event");

    // The background API on any widget: solids round-trip too,
    // and clearing restores the platform default.
    mw.set_background(Some(Background::Solid(Color::rgb(1, 2, 3))));
    assert_eq!(
        mw.background(),
        Some(Background::Solid(Color::rgb(1, 2, 3))),
        "solid round-trip"
    );
    mw.set_background(None);
    assert!(mw.background().is_none(), "cleared");
}
