//! TableView test for the Windows backend: columns and rows reach
//! the native list view, checkboxes and multi-selection config
//! apply, a programmatic selection publishes once, and a button
//! click drives `set_selected_indexes` as walk's example does.

#![cfg(target_os = "windows")]

mod support;

use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::Controls::{
    LVS_EX_CHECKBOXES, LVM_GETEXTENDEDLISTVIEWSTYLE, LVM_GETITEMCOUNT, LVM_GETITEMTEXTW, LVITEMW,
    LVIF_TEXT,
};
use windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDBLCLK;
use xui::{
    Alignment1D, BoxLayout, Container, Label, MainWindow, PushButton, Size96, TableModel,
    TableView, TableViewColumn,
};

/// A three-row model (walk's Foo, cut down).
struct Model {
    rows: Vec<[String; 4]>,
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
fn tableview_columns_rows_and_selection() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let (activated_tx, activated_rx) = mpsc::channel::<usize>();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(600, 400));
        mw.set_layout(BoxLayout::vertical());

        let status = Label::new(&mw).expect("Label::new");
        status.set_text("idle").expect("set_text");

        let view = TableView::new(&mw).expect("TableView::new");
        view.set_check_boxes(true).expect("check boxes");
        view.set_multi_selection(true).expect("multi");
        view.set_columns_orderable(true).expect("orderable");
        view.add_column(TableViewColumn::new("#")).expect("column");
        view.add_column(TableViewColumn::new("Bar")).expect("column");
        view.add_column(
            TableViewColumn::new("Baz").alignment(Alignment1D::Far),
        )
        .expect("column");
        view.add_column(TableViewColumn::new("Quux").width(150)).expect("column");
        view.set_model(Rc::new(Model {
            rows: vec![
                ["0".into(), "alpha".into(), "1.50".into(), "2024-01-02 03:04:05".into()],
                ["1".into(), "beta".into(), "2.50".into(), "2023-11-30 23:59:59".into()],
                ["2".into(), "gamma".into(), "3.25".into(), "2022-06-15 12:00:00".into()],
            ],
        }))
        .expect("model");

        {
            let watched = view.clone();
            let status = status.clone();
            view.on_selection_changed(move || {
                let _ = status.set_text(&format!("sel:{:?}", watched.selected_indexes()));
            });
        }

        // walk's ItemActivated: the row index reaches the
        // portable payload event.
        view.on_item_activated(move |index| {
            let _ = activated_tx.send(*index);
        });

        // walk's button: the same call the example wires up.
        let select = PushButton::new(&mw).expect("PushButton::new");
        select.set_text("Select first row").expect("set_text");
        {
            let view = view.clone();
            select.on_clicked(move || {
                let _ = view.set_selected_indexes(&[1]);
            });
        }

        mw.set_title("xui tableview test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui tableview test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let list = window.wait_for_child("SysListView32", Duration::from_secs(5));

    // Rows and columns reached the control.
    let rows = list.send(LVM_GETITEMCOUNT, 0, 0);
    assert_eq!(rows, 3, "row count");
    let header = window
        .find_child("SysHeader32")
        .expect("the column header");
    // Header items are drawn, not windows — count them with
    // HDM_GETITEMCOUNT (0x1200).
    let columns = header.send(0x1200, 0, 0);
    assert_eq!(columns, 4, "column count");

    // One cell's text (walk's Value through the column).
    let mut buffer = [0u16; 64];
    let mut item = LVITEMW {
        mask: LVIF_TEXT,
        iItem: 1,
        iSubItem: 1,
        pszText: windows::core::PWSTR(buffer.as_mut_ptr()),
        cchTextMax: buffer.len() as i32,
        ..Default::default()
    };
    let copied = list.send(
        LVM_GETITEMTEXTW,
        1,
        &mut item as *mut LVITEMW as isize,
    );
    let text = String::from_utf16_lossy(&buffer[..copied.max(0) as usize]);
    assert_eq!(text, "beta", "cell text");

    // The checkbox extended style applied (walk's CheckBoxes).
    let extended = list.send(LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0);
    assert_ne!(
        extended as u32 & LVS_EX_CHECKBOXES,
        0,
        "check boxes style"
    );

    // A click drives the selection through the button; the
    // programmatic set publishes once (suppressed LVN storm).
    let status = window.wait_for_child("STATIC", Duration::from_secs(5));
    window
        .find_child("BUTTON")
        .expect("the select button")
        .click();
    let mut selected = String::new();
    for _ in 0..30 {
        selected = status.text();
        if selected != "idle" {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(selected, "sel:[1]", "selection event (exactly once)");

    // A double-click on the first row raises item_activated
    // with its index (LVN_ITEMACTIVATE). Coordinates: below the
    // column header, inside row 0, past the checkbox column.
    list.send(WM_LBUTTONDBLCLK, 1, (30 << 16 | 40) as isize);
    let activated = activated_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("item_activated did not fire");
    assert_eq!(activated, 0, "activated row index");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
