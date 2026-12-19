//! Owner-drawing contracts for the ListBox, portable across the
//! live backends: the styler switch, the appended rows, the
//! item text reads and the visibility pair (the heights flow
//! through the styler into the backend — Windows sets them with
//! LB_SETITEMHEIGHT, GTK as row size requests).
//!
//! macOS is excluded (ListBox is gated there, like its tests).

#![cfg(not(target_os = "macos"))]

mod support;

use std::cell::Cell;
use std::rc::Rc;

use support::UiTestLock;
use xui::{
    Container, ItemStyler, ListItemStyle, ListBox, MainWindow, Size96, TextMeasurer, Widget,
};

/// A styler with fixed heights: proves the trait runs (the
/// heights are recorded) without needing a canvas.
struct FixedStyler {
    calls: Rc<Cell<u32>>,
}

impl ItemStyler for FixedStyler {
    fn default_item_height(&self, _dpi: u32, _measure: &dyn TextMeasurer) -> i32 {
        42
    }

    fn item_height(&self, _text: &str, _width: i32, _dpi: u32, _measure: &dyn TextMeasurer) -> i32 {
        self.calls.set(self.calls.get() + 1);
        42
    }

    fn item_height_depends_on_width(&self) -> bool {
        false
    }

    fn style_item(&self, _style: &mut ListItemStyle, _measure: &dyn TextMeasurer, _dpi: u32) {
        self.calls.set(self.calls.get() + 1);
    }
}

#[test]
fn owner_draw_styler_and_rows() {
    let _lock = UiTestLock::acquire();

    let mw = MainWindow::new().expect("MainWindow::new");
    mw.set_title("xui owner drawing test").expect("set_title");
    mw.set_size(Size96::new(320, 240));
    mw.set_layout(xui::BoxLayout::vertical());

    let list = ListBox::new(&mw).expect("ListBox::new");
    list.set_items(["first", "second", "third"]);

    // The styler switch is accepted and the rows read back
    // through the native control.
    let calls = Rc::new(Cell::new(0u32));
    list.set_item_styler(Box::new(FixedStyler {
        calls: calls.clone(),
    }));
    assert_eq!(list.items(), vec!["first", "second", "third"]);
    assert_eq!(list.item_text(1), "second", "item_text reads the row");

    // Appends land in the control (the example's ticker path).
    list.append_item("fourth");
    assert_eq!(list.items().len(), 4, "append landed");
    assert_eq!(list.item_text(3), "fourth");
    assert!(
        calls.get() > 0,
        "the styler's item_height ran for the rows"
    );

    // Visibility needs a shown window (a hidden list has no
    // client area to be visible in): show, pump, then ask.
    mw.set_visible(true);
    for _ in 0..100 {
        xui::Application::get().pump_events();
        if list.item_visible(0) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(list.item_visible(0), "the first row is visible");

    // The scroll-to (GTK has no scroll_to_row — see the
    // inventory — but the query answers).
    list.ensure_item_visible(3);
    assert!(list.item_visible(3), "the appended row is visible");
}
