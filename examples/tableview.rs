//! Port of walk's tableview example: a model-backed table with
//! columns, checkboxes, multi-selection, row resets and selection
//! driving a print-out.
//!
//! Deviations: walk's `StyleCell` (gradient bar drawings,
//! per-cell colors/icons and bold fonts) and alternating row
//! backgrounds need cell-level custom draw, which is not ported —
//! nor is walk's `SorterBase` (rows show in model order; walk's
//! example sorts by the index column, which is its insertion
//! order anyway). Timestamps are formatted with `jiff`, the
//! ecosystem stand-in for Go's builtin `time` (dev-dependency),
//! and the random data comes from a small fixed-seed generator
//! instead of `math/rand` (deterministic, which the tests like).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use xui::{
    Alignment1D, BoxLayout, Container, MainWindow, PushButton, Size96, TableModel, TableView,
    TableViewColumn,
};

/// walk's `Foo`.
struct Foo {
    index: usize,
    bar: String,
    baz: f64,
    /// Unix seconds — walk stores a `time.Time`; the model
    /// formats it per the column, as walk's `Format` would.
    quux: i64,
}

struct FooModel {
    items: RefCell<Vec<Foo>>,
    /// A xorshift generator in place of walk's `math/rand`.
    seed: Cell<u64>,
}

impl FooModel {
    fn new() -> FooModel {
        let model = FooModel {
            items: RefCell::new(Vec::new()),
            seed: Cell::new(0x2545_F491_4F6C_DD1D),
        };
        model.reset_rows();
        model
    }

    fn next_random(&self) -> u64 {
        let mut value = self.seed.get();
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.seed.set(value);
        value
    }

    /// walk's `ResetRows`: fresh data for every row (the caller
    /// refreshes the view — walk's model publishes `RowsReset`).
    fn reset_rows(&self) {
        let mut items = Vec::with_capacity(1000);
        for index in 0..1000 {
            let star_count = (self.next_random() % 5 + 1) as usize;
            // The locals keep walk's field names out of clippy's
            // placeholder-name list; the fields are walk's own.
            let baz_value = f64::from((self.next_random() % 100_000) as f32) / 100.0;
            let quux_time = (self.next_random() % 1_500_000_000) as i64;
            items.push(Foo {
                index,
                bar: "*".repeat(star_count),
                baz: baz_value,
                quux: quux_time,
            });
        }
        *self.items.borrow_mut() = items;
    }
}

impl TableModel for FooModel {
    fn row_count(&self) -> usize {
        self.items.borrow().len()
    }

    fn cell_text(&self, row: usize, column: usize) -> String {
        let items = self.items.borrow();
        let Some(item) = items.get(row) else {
            return String::new();
        };
        match column {
            0 => item.index.to_string(),
            1 => item.bar.clone(),
            2 => format!("{}", item.baz),
            // walk's column Format "2006-01-02 15:04:05", on the
            // Quux timestamps.
            3 => format_quux(item.quux),
            _ => String::new(),
        }
    }
}

/// jiff stands in for Go's time here (walk's column format).
fn format_quux(unix_seconds: i64) -> String {
    let Ok(timestamp) = jiff::Timestamp::from_second(unix_seconds) else {
        return String::new();
    };
    let zoned = timestamp.to_zoned_datetime(jiff::tz::TimeZone::system());
    jiff::fmt::strtime::format("%Y-%m-%d %H:%M:%S", &zoned).unwrap_or_default()
}

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk TableView Example")?;
    mw.set_size(Size96::new(800, 600));
    let layout = BoxLayout::vertical();
    layout.set_margins(xui::Margins::new(0, 0, 0, 0));
    mw.set_layout(layout);

    let model = Rc::new(FooModel::new());
    let view = TableView::new(&mw)?;

    // walk's TableView config: checkboxes, multi-selection and
    // orderable headers (alternating row backgrounds and StyleCell
    // are not ported — see the example header).
    view.set_check_boxes(true)?;
    view.set_multi_selection(true)?;
    view.set_columns_orderable(true)?;
    view.add_column(TableViewColumn::new("#"))?;
    view.add_column(TableViewColumn::new("Bar"))?;
    view.add_column(TableViewColumn::new("Baz").alignment(Alignment1D::Far))?;
    view.add_column(TableViewColumn::new("Quux").width(150))?;
    view.set_model(model.clone())?;
    {
        let watched = view.clone();
        view.on_selection_changed(move || {
            println!("SelectedIndexes: {:?}", watched.selected_indexes());
        });
    }

    // walk's two buttons.
    let reset = PushButton::new(&mw)?;
    reset.set_text("Reset Rows")?;
    {
        let model = model.clone();
        let view = view.clone();
        reset.on_clicked(move || {
            model.reset_rows();
            let _ = view.refresh();
        });
    }
    let select = PushButton::new(&mw)?;
    select.set_text("Select first 5 even Rows")?;
    {
        let view = view.clone();
        select.on_clicked(move || {
            let _ = view.set_selected_indexes(&[0, 2, 4, 6, 8]);
        });
    }

    mw.run()?;
    Ok(())
}
