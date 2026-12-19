//! Splitter contracts, portable across the live backends: sash
//! insertion between children, the initial distribution, fixed
//! children keeping their size, and a re-layout following the
//! sash positions.
//!
//! macOS is excluded: the container exists there but the mouse
//! events never fire (documented), and gtk4-rs pins GTK to the
//! first test thread anyway.

#![cfg(not(target_os = "macos"))]

mod support;

use support::UiTestLock;
use xui::{
    Application, BoxLayout, Container, MainWindow, Size96, Splitter, Widget,
};

#[test]
fn splitter_lays_out_children_around_sashes() {
    let _lock = UiTestLock::acquire();

    let mw = MainWindow::new().expect("MainWindow::new");
    mw.set_title("xui splitter test").expect("set_title");
    mw.set_size(Size96::new(600, 300));
    mw.set_layout(BoxLayout::vertical());

    let splitter = Splitter::new(&mw).expect("Splitter::new");
    mw.layout()
        .expect("main layout")
        .set_stretch_factor(&splitter, 1).expect("stretch");
    assert_eq!(splitter.orientation(), xui::Orientation::Horizontal);
    assert_eq!(splitter.handle_width(), 5, "walk's default handle");
    let first = xui::Label::new(&splitter).expect("label");
    let second = xui::Label::new(&splitter).expect("label");
    let third = xui::Label::new(&splitter).expect("label");

    // Show so the platform has real sizes (GTK builds rows when
    // the window maps; pump through the portable event pump).
    mw.set_visible(true);
    for _ in 0..100 {
        Application::get().pump_events();
        if splitter.bounds().width > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    // The first reposition distributes the row: widget, sash,
    // widget, sash, widget — the three children plus two
    // handles fill the splitter exactly.
    splitter.set_handle_width(6).expect("handle width");
    let handle = 6;
    let row = splitter.bounds().width;
    let filled: i32 = first.bounds().width
        + second.bounds().width
        + third.bounds().width
        + 2 * handle;
    assert_eq!(filled, row, "children + sashes fill the row");
    assert!(
        first.bounds().x == 0 && second.bounds().x > first.bounds().width,
        "the children are laid out in order with sashes between"
    );

    // A fixed child keeps its size through a re-layout; the
    // others share what is left.
    let fixed_before = first.bounds().width;
    splitter.set_fixed(&first, true);
    assert!(splitter.is_fixed(&first), "fixed round-trips");
    splitter.set_handle_width(7).expect("handle width again");
    assert_eq!(
        first.bounds().width,
        fixed_before,
        "the fixed child keeps its size"
    );
    let movable: i32 = second.bounds().width + third.bounds().width;
    assert!(
        movable > 0,
        "the movable children have sizes"
    );
    let filled: i32 = first.bounds().width
        + second.bounds().width
        + third.bounds().width
        + 2 * 7;
    assert_eq!(filled, row, "still exact after the fixed re-layout");
}
