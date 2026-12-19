//! GridLayout test for the GTK backend: the portable contracts —
//! walk's row-major flow, range bookkeeping, and the placement
//! errors (foreign children, zero spans). Geometric assertions are
//! the Windows-only stage limit, as in the other Linux tests.

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{
    Application, BoxLayout, Composite, Container, GridLayout, Label, MainWindow, Size96, Slider,
    VSpacer,
};

#[test]
fn grid_flow_ranges_and_errors() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(420, 400));
        mw.set_layout(BoxLayout::vertical());

        let grid_composite = Composite::new(&mw).expect("Composite::new");
        grid_composite.set_grid_layout(GridLayout::new(3));
        let grid = grid_composite.grid_layout().expect("grid attached");

        // walk's flow: three labels wrap the three columns, the
        // span-3 slider fills the next row...
        let mut labels = Vec::new();
        for text in ["Min value", "Value", "Max value"] {
            let label = Label::new(&grid_composite).expect("Label::new");
            label.set_text(text).expect("set_text");
            let (row, column) = grid.place_next(1);
            grid.set_range(&label, row, column, 1, 1).expect("range");
            labels.push(label);
        }
        let slider = Slider::new(&grid_composite).expect("Slider::new");
        let (row, column) = grid.place_next(3);
        grid.set_range(&slider, row, column, 3, 1).expect("span");
        // ... the spacer moves to a fresh row, the button spans it.
        let spacer = VSpacer::new(&grid_composite).expect("VSpacer::new");
        let (row, column) = grid.place_next(1);
        grid.set_range(&spacer, row, column, 1, 1).expect("spacer");

        assert_eq!(grid.range(&labels[0]), Some((0, 0, 1, 1)), "label0");
        assert_eq!(grid.range(&labels[1]), Some((0, 1, 1, 1)), "label1");
        assert_eq!(grid.range(&labels[2]), Some((0, 2, 1, 1)), "label2");
        assert_eq!(grid.range(&slider), Some((1, 0, 3, 1)), "slider span");
        assert_eq!(grid.range(&spacer), Some((2, 0, 1, 1)), "spacer");

        // Placement errors: a foreign child and a zero span.
        let outsider = Label::new(&mw).expect("outsider");
        assert!(
            grid.set_range(&outsider, 0, 0, 1, 1).is_err(),
            "a foreign child must be rejected"
        );
        assert!(
            grid.set_range(&labels[0], 0, 0, 0, 1).is_err(),
            "a zero span must be rejected"
        );

        // Re-placing a child moves it (walk's SetRange clears the
        // old cells): label2 to row3 keeps one entry total.
        let (row, column) = grid.place_next(1);
        grid.set_range(&labels[2], row, column, 1, 1).expect("move");
        assert_eq!(grid.range(&labels[2]), Some((row, column, 1, 1)));

        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });
        mw.run().expect("mw.run");
    });

    app.join().expect("application thread panicked");
}
