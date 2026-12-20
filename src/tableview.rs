//! A multi-column list, port of walk's `TableView`.
//!
//! walk's table view is2744 lines of features (frozen columns,
//! owner-drawn cells, sorting, editing, virtualization); this v1
//! is the read-only subset its example drives: columns with
//! titles/widths/alignment, a row model, checkboxes, multi
//! selection, header reordering on Windows, and refresh after
//! model changes. The example's `StyleCell` (custom-painted cells
//! with gradients, icons and fonts) and alternating backgrounds
//! are not ported — they need cell-level custom draw, recorded as
//! such. walk's model returns typed values that the *column*
//! formats; xui's model returns display strings directly (the
//! formatting lives with the data, as Rust code naturally does).
//!
//! On GTK the rows ride a `TreeView`+`ListStore` — soft-deprecated
//! since GTK 4.10, but still the only flat-list API that needs no
//! custom GObject list model (the `ColumnView` upgrade comes with
//! that machinery); the table code is `allow(deprecated)`-scoped
//! and documented here.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::event::{Event, PayloadEvent};
use crate::geometry::{Alignment1D, HAlign};
use crate::layout::Orientation;
use crate::sys;
use crate::widgets::create_child;

/// The rows a [`TableView`] shows, port of walk's `TableModel`
/// (`RowCount`/`Value`). Object-safe and `Rc`-shared, so the
/// example keeps its handle to mutate the data and calls
/// [`TableView::refresh`] — walk's model publishes `RowsReset`.
pub trait TableModel {
    /// How many rows the table shows (walk's `RowCount`).
    fn row_count(&self) -> usize;

    /// The text for one cell (walk's `Value` plus the column's
    /// `Format` — the example formats its values itself).
    fn cell_text(&self, row: usize, column: usize) -> String;
}

/// One column header, port of walk's `TableViewColumn` (title,
/// alignment, width).
#[derive(Clone, Debug)]
pub struct TableViewColumn {
    title: String,
    width96: i32,
    alignment: Alignment1D,
}

impl TableViewColumn {
    /// A column with walk's default width of 100 (1/96 inch).
    pub fn new(title: impl Into<String>) -> TableViewColumn {
        TableViewColumn {
            title: title.into(),
            width96: 100,
            alignment: Alignment1D::Default,
        }
    }

    /// The column width in 1/96 inch units (walk's `Width`).
    pub fn width(mut self, width96: i32) -> TableViewColumn {
        self.width96 = width96;
        self
    }

    /// The column title (walk's `Title`).
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The header/cell alignment (walk's `Alignment`).
    pub fn alignment(mut self, alignment: Alignment1D) -> TableViewColumn {
        self.alignment = alignment;
        self
    }

    fn seam(&self) -> crate::sys::TableColumnSpec {
        crate::sys::TableColumnSpec {
            title: self.title.clone(),
            width96: self.width96,
            halign: match self.alignment {
                Alignment1D::Center => HAlign::Center,
                Alignment1D::Far => HAlign::Far,
                Alignment1D::Default | Alignment1D::Near => HAlign::Near,
            },
        }
    }
}

/// Everything a table shows, stored on the core (walk keeps these
/// on the view: its column list, model pointer and style flags).
#[derive(Default)]
pub(crate) struct TableState {
    pub columns: Vec<TableViewColumn>,
    pub model: Option<Rc<dyn TableModel>>,
    pub check_boxes: bool,
    pub multi_selection: bool,
    pub columns_orderable: bool,
    /// What the native control currently holds — column signatures
    /// are compared so a row refresh does not rebuild columns
    /// (walk's SetModel refreshes rows only, which is what keeps a
    /// user's dragged widths and order intact).
    built: Option<BuiltColumns>,
    /// Whether saved column state has been applied (walk's
    /// RestoreState runs once, when the window shows).
    restored: bool,
    /// The saved display order (insertion indexes), applied to the
    /// native columns right after the first build.
    pending_order: Option<Vec<usize>>,
}

#[derive(PartialEq, Eq)]
struct BuiltColumns {
    titles: Vec<String>,
    widths: Vec<i32>,
    config: (bool, bool, bool),
}

/// A multi-column list of rows, port of walk's `TableView`.
#[derive(Clone)]
pub struct TableView(pub(crate) Rc<Core>);

impl TableView {
    /// Creates an empty table view as a child of `parent`.
    pub fn new(parent: &dyn Container) -> Result<TableView> {
        let core = create_child(Kind::TableView, parent.core(), Orientation::Horizontal)?;
        parent.add_child(&core)?;
        Ok(TableView(core))
    }

    /// Adds a column (walk's `Columns`; columns apply together
    /// with the next [`refresh`](Self::refresh)/model set).
    pub fn add_column(&self, column: TableViewColumn) -> Result<()> {
        self.0.table.borrow_mut().columns.push(column);
        apply(&self.0)
    }

    /// The columns added so far.
    pub fn columns(&self) -> Vec<TableViewColumn> {
        self.0.table.borrow().columns.clone()
    }

    /// Sets the row model (walk's `SetModel`); the view shows its
    /// rows immediately.
    pub fn set_model(&self, model: Rc<dyn TableModel>) -> Result<()> {
        self.0.table.borrow_mut().model = Some(model);
        apply(&self.0)
    }

    /// Re-reads the model and rebuilds the rows (walk's model
    /// publishes `RowsReset` and the view follows; xui asks the
    /// caller to say so).
    pub fn refresh(&self) -> Result<()> {
        apply(&self.0)
    }

    /// Whether each row shows a check box (walk's `CheckBoxes`).
    pub fn set_check_boxes(&self, enabled: bool) -> Result<()> {
        self.0.table.borrow_mut().check_boxes = enabled;
        apply(&self.0)
    }

    /// Whether several rows can be selected (walk's
    /// `MultiSelection`; single selection otherwise).
    pub fn set_multi_selection(&self, enabled: bool) -> Result<()> {
        self.0.table.borrow_mut().multi_selection = enabled;
        apply(&self.0)
    }

    /// Whether headers can be dragged to reorder columns (walk's
    /// `ColumnsOrderable`; Windows only in v1 — GTK's tree view
    /// does not reorder columns).
    pub fn set_columns_orderable(&self, enabled: bool) -> Result<()> {
        self.0.table.borrow_mut().columns_orderable = enabled;
        apply(&self.0)
    }

    /// The selected row indexes, in ascending order (walk's
    /// `SelectedIndexes`).
    pub fn selected_indexes(&self) -> Vec<usize> {
        sys::table_selected(self.0.id)
    }

    /// Selects exactly the given rows (walk's
    /// `SetSelectedIndexes`), replacing the selection.
    pub fn set_selected_indexes(&self, indexes: &[usize]) -> Result<()> {
        sys::table_set_selection(self.0.id, indexes)
    }

    /// The event raised when the selection changes (walk's
    /// `SelectedIndexChanged`/`SelectedIndexesChanged`); read
    /// [`selected_indexes`](Self::selected_indexes) in the
    /// handler.
    pub fn selection_changed(&self) -> Event {
        self.0.table_selection_changed.clone()
    }

    /// Convenience for [`TableView::selection_changed`].
    pub fn on_selection_changed<F: Fn() + 'static>(&self, handler: F) {
        self.0.table_selection_changed.attach(handler);
    }

    /// The row the user activated — double-clicked or opened
    /// with Enter (walk's `ItemActivated`). Typed payload: the
    /// handler receives `&usize`, the row index.
    pub fn item_activated(&self) -> PayloadEvent<usize> {
        self.0.table_item_activated.clone()
    }

    /// Convenience for [`TableView::item_activated`].
    pub fn on_item_activated<F: Fn(&usize) + 'static>(&self, handler: F) {
        self.0.table_item_activated.attach(handler);
    }
}

impl crate::core::sealed::Sealed for TableView {}

impl Widget for TableView {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

/// Rebuilds the native table from the portable state — walk's
/// `SetModel` + column updates + style application in one, since
/// v1 rebuilds content wholesale.
pub(crate) fn apply(core: &Rc<Core>) -> Result<()> {
    let mut state = core.table.borrow_mut();

    let built = BuiltColumns {
        titles: state
            .columns
            .iter()
            .map(|column| column.title.clone())
            .collect(),
        widths: state.columns.iter().map(|column| column.width96).collect(),
        config: (
            state.check_boxes,
            state.multi_selection,
            state.columns_orderable,
        ),
    };
    // Rows rebuild always; columns only when they changed (walk's
    // SetModel leaves them alone — user drags survive a refresh —
    // and a restore, which rewrites widths, counts as a change).
    let rebuild_columns = state.built.as_ref() != Some(&built);
    let pending_order = state.pending_order.take();
    let spec = crate::sys::TableContentSpec {
        columns: if rebuild_columns {
            state.columns.iter().map(|column| column.seam()).collect()
        } else {
            Vec::new()
        },
        column_count: state.columns.len(),
        check_boxes: state.check_boxes,
        multi_selection: state.multi_selection,
        columns_orderable: state.columns_orderable,
        rows: match state.model.as_ref() {
            Some(model) => (0..model.row_count())
                .map(|row| {
                    (0..state.columns.len())
                        .map(|column| model.cell_text(row, column))
                        .collect()
                })
                .collect(),
            None => Vec::new(),
        },
        skip_columns: !rebuild_columns,
    };
    state.built = Some(built);
    drop(state);
    sys::table_set_content(core.id, &spec)?;
    if let Some(order) = pending_order {
        sys::table_apply_order(core.id, &order)?;
    }
    Ok(())
}

/// Restores the saved column state under the widget's name —
/// walk's `TableView.RestoreState`, called from the window's
/// Show-time walk (all columns exist by then, unlike a lazy first
/// apply).
pub(crate) fn restore_state(core: &Rc<Core>) -> Result<()> {
    {
        let mut state = core.table.borrow_mut();
        if state.restored {
            return Ok(());
        }
        state.restored = true;
        let name = core.name.borrow().clone();
        if name.is_empty() {
            return Ok(());
        }
        let Some(store) = crate::settings::current() else {
            return Ok(());
        };
        let Some(encoded) = store.get(&name) else {
            return Ok(());
        };
        let Some((order_titles, widths)) = decode_state(&encoded) else {
                return Ok(());
        };
        // Widths were saved in 1/96 inch units (the column's own
        // unit); the saved titles map to insertion indexes for the
        // native order apply.
        for (index, width) in widths.into_iter().enumerate() {
            if let Some(column) = state.columns.get_mut(index) {
                column.width96 = width;
            }
        }
        let insertion: Vec<usize> = order_titles
            .iter()
            .filter_map(|title| {
                state
                    .columns
                    .iter()
                    .position(|column| &column.title == title)
            })
            .collect();
        state.pending_order = Some(insertion);
    }
    apply(core)
}

/// The column state under the widget's name — walk's
/// `TableView.SaveState` (its JSON: widths, display order, ...).
/// One value: display-ordered titles, then the 1/96-inch widths
/// by insertion order; std has no JSON, so the encoding is two
/// separator-joined lists (titles never carry the separators).
pub(crate) fn save_state(core: &Rc<Core>) -> Option<String> {
    let store = crate::settings::current()?;
    let name = core.name.borrow().clone();
    if name.is_empty() {
        return None;
    }
    // The loop can end after the window was destroyed — queries
    // against the dead control would fabricate a state of zeros;
    // skip instead (walk saves before dispose).
    sys::window_frame(core.id)?;
    let live = sys::table_live_state(core.id, core.table.borrow().columns.len());
    if live.is_empty() {
        return None;
    }
    let dpi = sys::dpi(core.id);
    let state = core.table.borrow();
    let titles: Vec<String> = state.columns.iter().map(|column| column.title.clone()).collect();
    // live: (insertion, width-px) in display order — flip to
    // (display position) per insertion for the width list, and
    // titles in display order for the order list.
    let mut widths = vec![0i32; titles.len()];
    let mut order = Vec::with_capacity(titles.len());
    for (display_position, (insertion, width_px)) in live.iter().enumerate() {
        if let Some(width) = widths.get_mut(*insertion) {
            *width = to_96dpi(*width_px, dpi);
        }
        if let Some(title) = titles.get(*insertion) {
            order.push((display_position, title.clone()));
        }
    }
    order.sort_by_key(|(position, _)| *position);
    let encoded = format!(
        "{}{}{}",
        order
            .into_iter()
            .map(|(_, title)| title)
            .collect::<Vec<_>>()
            .join("\u{1e}"),
        '\u{1f}',
        widths
            .iter()
            .map(|width| width.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    store.put_expiring(&name, &encoded).ok()?;
    Some(encoded)
}

/// A native pixel width back into the column's 1/96 inch unit
/// (the inverse of `geometry::int_from_96dpi`).
fn to_96dpi(value: i32, dpi: u32) -> i32 {
    if dpi == 0 {
        return value;
    }
    (value * 96 + dpi as i32 / 2) / dpi as i32
}

/// The inverse of [`save_state`]: display-ordered titles and
/// 1/96-inch widths by insertion order.
fn decode_state(value: &str) -> Option<(Vec<String>, Vec<i32>)> {
    let (order, widths) = value.split_once('\u{1f}')?;
    let order = order.split('\u{1e}').map(str::to_string).collect();
    let widths = widths
        .split(',')
        .filter(|part| !part.is_empty())
        .map(|part| part.parse::<i32>().ok())
        .collect::<Option<Vec<i32>>>()?;
    Some((order, widths))
}
