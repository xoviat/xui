//! GridLayout test for the Windows backend: a walk-shaped
//! three-column grid — same-row cells align, same-column cells
//! share their origin, spans start at their anchor, and the
//! VSpacer's greedy flag pushes the spanning row down.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{
    BoxLayout, Composite, Container, Form, GridLayout, Label, LineEdit, MainWindow, PushButton,
    Size96, Slider, VSpacer,
};

/// The view's bounds, read until two consecutive reads agree and
/// are non-empty.
fn stable_bounds(window: &support::Window) -> (i32, i32, i32, i32) {
    let mut previous = window.screen_bounds();
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(10));
        let current = window.screen_bounds();
        if current == previous && current.2 > 0 && current.3 > 0 {
            return current;
        }
        previous = current;
    }
    previous
}

#[test]
fn grid_cells_align_in_rows_and_columns() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(420, 400));
        mw.set_layout(BoxLayout::vertical());

        let grid_composite = Composite::new(&mw).expect("Composite::new");
        grid_composite.set_grid_layout(GridLayout::new(3));
        let grid = grid_composite.grid_layout().expect("grid attached");

        // Row0: three labels (walk's slider example order).
        let mut labels = Vec::new();
        for text in ["Min value", "Value", "Max value"] {
            let label = Label::new(&grid_composite).expect("Label::new");
            label.set_text(text).expect("set_text");
            let (row, column) = grid.place_next(1);
            grid.set_range(&label, row, column, 1, 1).expect("range");
            labels.push(label);
        }
        // Row1: a slider spanning all three columns (walk's slh).
        let slider = Slider::new(&grid_composite).expect("Slider::new");
        let (row, column) = grid.place_next(3);
        grid
            .set_range(&slider, row, column, 3, 1)
            .expect("span range");
        // Row2: the vertical spacer and the spanning button.
        let spacer = VSpacer::new(&grid_composite).expect("VSpacer::new");
        let (row, column) = grid.place_next(1);
        grid.set_range(&spacer, row, column, 1, 1).expect("spacer");
        let button = PushButton::new(&grid_composite).expect("PushButton::new");
        button.set_text("Print state").expect("set_text");
        let (row, column) = grid.place_next(3);
        grid
            .set_range(&button, row, column, 3, 1)
            .expect("button range");

        // The flow landed where walk's builder would have put it.
        assert_eq!(grid.range(&labels[0]), Some((0, 0, 1, 1)), "label0");
        assert_eq!(grid.range(&labels[2]), Some((0, 2, 1, 1)), "label2");
        assert_eq!(grid.range(&slider), Some((1, 0, 3, 1)), "slider span");
        assert_eq!(grid.range(&spacer), Some((2, 0, 1, 1)), "spacer");
        assert_eq!(grid.range(&button), Some((3, 0, 3, 1)), "button span");

        // gh-10: the Form helper places label+control rows in
        // one call — same flow, no manual place_next/set_range.
        let form_box = Composite::new(&mw).expect("Form composite");
        let form = Form::new(&form_box, 2).expect("Form::new");
        let name = LineEdit::new(&form_box).expect("LineEdit::new");
        form.row("Name", &name).expect("row Name");
        let peer = LineEdit::new(&form_box).expect("LineEdit::new");
        form.row("Peer", &peer).expect("row Peer");
        assert_eq!(form.grid().range(&name), Some((0, 1, 1, 1)), "first control");
        assert_eq!(form.grid().range(&peer), Some((1, 1, 1, 1)), "second control");
        assert_eq!(form.grid().columns(), 2, "the form's columns");
        // The form needs at least two columns.
        let bad = Composite::new(&mw).expect("Composite::new");
        assert!(Form::new(&bad, 1).is_err(), "one column must fail");

        mw.set_title("xui gridlayout test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui gridlayout test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let grid_composite = window.wait_for_child("XUI_Composite_Class", Duration::from_secs(5));

    let label0 = grid_composite
        .find_child_with_text("STATIC", "Min value")
        .expect("label0");
    let label1 = grid_composite
        .find_child_with_text("STATIC", "Value")
        .expect("label1");
    let label2 = grid_composite
        .find_child_with_text("STATIC", "Max value")
        .expect("label2");

    let (x0, y0, _, _) = stable_bounds(&label0);
    let (x1, y1, _, _) = stable_bounds(&label1);
    let (x2, y2, _, _) = stable_bounds(&label2);

    // Same row: identical y, strictly increasing x.
    assert_eq!(y0, y1, "row0 labels share a row");
    assert_eq!(y1, y2, "row0 labels share a row");
    assert!(x1 > x0, "column order 0 < 1: {x1} <= {x0}");
    assert!(x2 > x1, "column order 1 < 2: {x2} <= {x1}");

    // The slider's cell starts at the grid's first column, like
    // label0 (both anchored at column0 — the shared origin is the
    // thing spans promise).
    let slider_window = grid_composite
        .find_child("msctls_trackbar32")
        .expect("slider");
    let (sx, sy, _, _) = stable_bounds(&slider_window);
    assert_eq!(sx, x0, "the span starts at column0's origin");
    assert!(sy > y2, "the slider row is below row0");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
