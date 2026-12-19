//! Settings lifecycle test for the Windows backend: the walk flow
//! end-to-end — a seeded store installed on the app thread before
//! the window exists (walk: anywhere, since `App()` is global;
//! xui: the single UI thread, documented on `set_settings`),
//! geometry and table column order restored when the window runs
//! (FormBase.Show), written back before teardown (FormBase.close),
//! expiring keys pruned by the store's save.

#![cfg(target_os = "windows")]

mod support;

use std::rc::Rc;
use std::thread;
use std::time::Duration;

use support::{MemoryStore, UiTestLock};
use xui::settings::{set_settings, SettingsStore};
use xui::{
    Alignment1D, BoxLayout, Container, MainWindow, Size, TableModel, TableView, TableViewColumn,
    Widget,
};

struct Model;

impl TableModel for Model {
    fn row_count(&self) -> usize {
        2
    }

    fn cell_text(&self, row: usize, column: usize) -> String {
        format!("r{row}c{column}")
    }
}

/// The view's bounds, polled until they match what the store was
/// seeded with (the restore happens before the window shows).
fn bounds_matching(
    window: &support::Window,
    expected: (i32, i32, i32, i32),
) -> Option<(i32, i32, i32, i32)> {
    for _ in 0..100 {
        let bounds = window.screen_bounds();
        if bounds == expected {
            return Some(bounds);
        }
        thread::sleep(Duration::from_millis(20));
    }
    None
}

#[test]
fn geometry_and_columns_survive_a_run() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // Seeds travel as plain data: the store itself installs and
    // lives on the app thread, like walk's process-global App().
    let seeds: Vec<(&str, &str, Option<i64>)> = vec![
        ("mainWindow", "100 50 640 480", None),
        // The table's column state (display-ordered titles, then
        // the 1/96-inch widths by insertion: #, Bar, Baz, Quux).
        (
            "tableView",
            "Quux\u{1e}Baz\u{1e}Bar\u{1e}#\u{1f}88,133,55,177",
            None,
        ),
        // An expired key: 999 days old, one-day window.
        ("stale", "old", Some(1)),
    ];
    let expire = Duration::from_secs(86_400);

    let app = thread::spawn(move || {
        let store = MemoryStore::new();
        store.set_expire_duration(expire);
        for (key, value, day) in seeds {
            store.seed(key, value, day);
        }
        set_settings(store.clone());

        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_name("mainWindow");
        // The restored size (640x480) is above the minimum.
        mw.set_min_max_size(Size::new(320, 240), Size::default());
        mw.set_title("xui settings test").expect("set_title");
        let layout = BoxLayout::vertical();
        layout.set_margins(xui::Margins::new(0, 0, 0, 0));
        mw.set_layout(layout);

        let view = TableView::new(&mw).expect("TableView::new");
        view.set_name("tableView");
        view.add_column(TableViewColumn::new("#")).expect("column");
        view.add_column(TableViewColumn::new("Bar")).expect("column");
        view.add_column(TableViewColumn::new("Baz").alignment(Alignment1D::Far))
            .expect("column");
        view.add_column(TableViewColumn::new("Quux").width(150))
            .expect("column");
        view.set_model(Rc::new(Model)).expect("model");

        mw.run().expect("mw.run");

        // walk's example: Save() after the window's state was
        // written by Run (prunes the expired key).
        store.save().expect("save");
        store.dump()
    });

    let window = support::Window::wait_for_title("xui settings test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));

    // The seeded geometry was applied before the window showed.
    assert_eq!(
        bounds_matching(&window, (100, 50, 640, 480)),
        Some((100, 50, 640, 480)),
        "the stored geometry was not restored"
    );

    window.close();
    let saved = app.join().expect("application thread panicked");

    // walk's FormBase.close wrote the state back before the window
    // went away: the same placement, the table's display order —
    // and the expired key is gone after Save.
    let geometry = saved
        .iter()
        .find(|(key, _)| key == "mainWindow")
        .map(|(_, value)| value.clone())
        .expect("geometry saved");
    let numbers: Vec<i32> = geometry
        .split_whitespace()
        .map(|part| part.parse().expect("numeric geometry"))
        .collect();
    assert_eq!(numbers, vec![100, 50, 640, 480], "saved placement");

    let table = saved
        .iter()
        .find(|(key, _)| key == "tableView")
        .map(|(_, value)| value.clone())
        .expect("table saved");
    assert!(
        table.starts_with("Quux\u{1e}Baz\u{1e}Bar\u{1e}#\u{1f}"),
        "restored column order was saved back: {table:?}"
    );
    assert!(
        !saved.iter().any(|(key, _)| key == "stale"),
        "expired record pruned at save"
    );
}
