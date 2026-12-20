//! TableView test for the GTK backend: the portable contracts —
//! columns, model application through refresh, selection
//! round-trips with exactly-once events. Native rendering is the
//! Windows-only stage limit, as in the other Linux tests.

#![cfg(target_os = "linux")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{
    Alignment1D, Application, BoxLayout, Container, MainWindow, Size96, TableModel, TableView,
    TableViewColumn,
};

struct Model {
    rows: Vec<[String; 2]>,
}

impl TableModel for Model {
    fn row_count(&self) -> usize {
        self.rows.len()
    }

    fn cell_text(&self, row: usize, column: usize) -> String {
        self.rows[row][column].clone()
    }
}

#[test]
fn tableview_portable_contracts() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(600, 400));
        mw.set_layout(BoxLayout::vertical());

        let view = TableView::new(&mw).expect("TableView::new");
        view.add_column(TableViewColumn::new("#")).expect("column");
        view.add_column(TableViewColumn::new("Name").width(200).alignment(Alignment1D::Far))
            .expect("column");
        assert_eq!(view.columns().len(), 2, "columns round-trip");
        assert_eq!(view.columns()[1].title(), "Name", "title");

        // An empty view refreshes cleanly (no model yet).
        view.refresh().expect("refresh without a model");

        let fired = Rc::new(Cell::new(0u32));
        {
            let fired = fired.clone();
            view.on_selection_changed(move || fired.set(fired.get() + 1));
        }

        // The activation handler attaches; driving row-activated
        // needs the native view, which the portable API does not
        // expose (the Windows test drives LVN_ITEMACTIVATE for
        // the same payload path).
        view.on_item_activated(|_index| {});

        let model = Rc::new(Model {
            rows: vec![
                ["0".into(), "alpha".into()],
                ["1".into(), "beta".into()],
                ["2".into(), "gamma".into()],
            ],
        });
        view.set_model(model.clone()).expect("set_model");
        view.refresh().expect("refresh");

        // Selection round-trips through the native tree selection.
        view.set_selected_indexes(&[1]).expect("select");
        assert_eq!(view.selected_indexes(), vec![1], "selected row");
        assert_eq!(fired.get(), 1, "one event per programmatic set");

        view.set_selected_indexes(&[]).expect("clear");
        assert!(view.selected_indexes().is_empty(), "cleared");
        assert_eq!(fired.get(), 2, "clearing publishes once");

        view.set_check_boxes(true).expect("check boxes");
        view.set_multi_selection(true).expect("multi");
        view.set_columns_orderable(true).expect("orderable");

        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });
        mw.run().expect("mw.run");
    });

    app.join().expect("application thread panicked");
}
