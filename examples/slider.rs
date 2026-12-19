//! Port of walk's slider example: a vertical and a horizontal
//! slider wired to three number edits in a three-column grid.
//!
//! Deviations: walk builds the page declaratively — `Grid{
//! Columns: 3}` with `ColumnSpan` and `VSpacer` — and its builder
//! computes the row-major cell flow; xui's direct builder calls
//! [`GridLayout::place_next`], the same flow algorithm, before
//! each `set_range`. The button prints to stdout (walk logs
//! through Go's builtin `log`).

use std::cell::Cell;
use std::rc::Rc;

use xui::{
    BoxLayout, Composite, Container, GridLayout, Label, MainWindow, NumberEdit, Orientation,
    PushButton, Size, Slider, VSpacer, Widget,
};

fn main() -> xui::Result<()> {
    // walk's shared `data` struct, behind cells for the handlers.
    let min = Rc::new(Cell::new(0i32));
    let max = Rc::new(Cell::new(100i32));
    let value = Rc::new(Cell::new(30i32));

    let mw = MainWindow::new()?;
    mw.set_title("Walk Slider Example")?;
    mw.set_min_max_size(Size::new(320, 240), Size::default());
    mw.set_layout(BoxLayout::horizontal());

    // walk: the vertical slider in the main HBox.
    let slv = Slider::with_orientation(&mw, Orientation::Vertical)?;
    slv.set_range(0, 100);
    slv.set_value(30);

    // walk: Composite{Layout: Grid{Columns: 3}, StretchFactor: 4}
    let grid_composite = Composite::new(&mw)?;
    mw.layout()
        .expect("main layout")
        .set_stretch_factor(&grid_composite, 4)?;
    grid_composite.set_grid_layout(GridLayout::new(3));
    let grid = grid_composite.grid_layout().expect("grid attached");

    // walk's declarative children, in order, through the builder's
    // flow: three labels, three edits, the spanning slider, the
    // vertical spacer, the spanning button.
    let mut labels = Vec::new();
    for text in ["Min value", "Value", "Max value"] {
        let label = Label::new(&grid_composite)?;
        label.set_text(text)?;
        let (row, column) = grid.place_next(1);
        grid.set_range(&label, row, column, 1, 1)?;
        labels.push(label);
    }

    let min_edit = NumberEdit::new(&grid_composite)?;
    min_edit.set_value(f64::from(min.get()))?;
    let (row, column) = grid.place_next(1);
    grid.set_range(&min_edit, row, column, 1, 1)?;

    let value_edit = NumberEdit::new(&grid_composite)?;
    value_edit.set_value(f64::from(value.get()))?;
    let (row, column) = grid.place_next(1);
    grid.set_range(&value_edit, row, column, 1, 1)?;

    let max_edit = NumberEdit::new(&grid_composite)?;
    max_edit.set_value(f64::from(max.get()))?;
    let (row, column) = grid.place_next(1);
    grid.set_range(&max_edit, row, column, 1, 1)?;

    let slh = Slider::new(&grid_composite)?;
    slh.set_range(0, 100);
    slh.set_value(30);
    let (row, column) = grid.place_next(3);
    grid.set_range(&slh, row, column, 3, 1)?;

    let spacer = VSpacer::new(&grid_composite)?;
    let (row, column) = grid.place_next(1);
    grid.set_range(&spacer, row, column, 1, 1)?;

    let button = PushButton::new(&grid_composite)?;
    button.set_text("Print state")?;
    let (row, column) = grid.place_next(3);
    grid.set_range(&button, row, column, 3, 1)?;

    // walk's handlers, wired the same way — the sliders sync
    // through the value edit, as in walk's example.
    {
        let value = value.clone();
        let watched = slv.clone();
        let value_edit = value_edit.clone();
        slv.on_value_changed(move || {
            value.set(watched.value());
            let _ = value_edit.set_value(f64::from(value.get()));
        });
    }
    {
        let value = value.clone();
        let watched = slh.clone();
        let value_edit = value_edit.clone();
        slh.on_value_changed(move || {
            value.set(watched.value());
            let _ = value_edit.set_value(f64::from(value.get()));
        });
    }
    {
        let min = min.clone();
        let max = max.clone();
        let slh = slh.clone();
        let slv = slv.clone();
        let watched = min_edit.clone();
        min_edit.on_value_changed(move || {
            min.set(watched.value() as i32);
            slh.set_range(min.get(), max.get());
            slv.set_range(min.get(), max.get());
        });
    }
    {
        let min = min.clone();
        let max = max.clone();
        let slh = slh.clone();
        let slv = slv.clone();
        let watched = max_edit.clone();
        max_edit.on_value_changed(move || {
            max.set(watched.value() as i32);
            slh.set_range(min.get(), max.get());
            slv.set_range(min.get(), max.get());
        });
    }
    {
        let value = value.clone();
        let slh = slh.clone();
        let slv = slv.clone();
        let watched = value_edit.clone();
        value_edit.on_value_changed(move || {
            value.set(watched.value() as i32);
            slh.set_value(value.get());
            slv.set_value(value.get());
        });
    }
    {
        let min = min.clone();
        let max = max.clone();
        let value = value.clone();
        let slh = slh.clone();
        let slv = slv.clone();
        button.on_clicked(move || {
            println!(
                "H: < {} | {} | {} >",
                slh.min_value(),
                slh.value(),
                slh.max_value()
            );
            println!(
                "V: < {} | {} | {} >",
                slv.min_value(),
                slv.value(),
                slv.max_value()
            );
            let _ = (min.get(), max.get(), value.get());
        });
    }
    let _ = labels;

    mw.run()?;
    Ok(())
}
