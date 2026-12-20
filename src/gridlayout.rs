//! A row/column layout with spans and stretch factors, port of
//! walk's `GridLayout`.
//!
//! walk keeps the placement data (cells, spans, stretch factors)
//! on the layout and runs a fresh solver per layout pass
//! (`gridLayoutItem`); xui mirrors that split: [`GridLayout`] is
//! the attached data with walk's `SetRange`/container bookkeeping,
//! and the sizing/packing functions here are the port of
//! `MinSizeForSize`, `sectionSizesForSpace` and `PerformLayout`.
//!
//! v1 differences: height-for-width children are sized at their
//! minimum (walk measures them per spanned width, with goroutines),
//! row/column stretch factors stay at walk's default of 1 (setters
//! come with the features that need them), and the auto-flow cursor
//! walk's declarative builder keeps lives here as
//! [`place_next`](GridLayout::place_next) so direct code can place
//! children row-major the same way.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::core::{Container, Core, Widget};
use crate::widgets::Label;
use crate::error::{Error, Result};
use crate::geometry::{Alignment2D, Margins, Rectangle, Size};
use crate::layout::{
    flags_of, item_ideal_size, item_min_effective, should_layout_item, LayoutCtx, LayoutFlags,
};
use crate::sys;

/// One placed child: its cell anchor and spans (walk's
/// `gridLayoutWidgetInfo`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Range {
    row: usize,
    column: usize,
    span_width: usize,
    span_height: usize,
}

/// The grid data attached to a container, port of walk's
/// `GridLayout`. Cheap handle: the state is interior-mutable like
/// [`BoxLayout`](crate::BoxLayout).
#[derive(Debug)]
pub struct GridLayout {
    /// The flow width for [`place_next`](GridLayout::place_next)
    /// (walk's declarative `Grid.Columns`; walk's builder keeps
    /// it — xui keeps it on the layout so direct code flows too).
    columns: usize,
    margins: Cell<Margins>,
    spacing: Cell<i32>,
    rows: Cell<usize>,
    row_stretches: RefCell<Vec<i32>>,
    column_stretches: RefCell<Vec<i32>>,
    entries: RefCell<std::collections::HashMap<sys::NativeId, Range>>,
    /// Which child sits in each cell (spanned cells repeat their
    /// anchor's child), as walk's `cells` do.
    cells: RefCell<Vec<Vec<Option<sys::NativeId>>>>,
    /// The default alignment of children without their own
    /// (walk's LayoutBase alignment).
    alignment: Cell<Alignment2D>,
    /// Walk's cursor for auto-flow (the builder's row/column);
    /// `None` until the first [`place_next`](Self::place_next).
    cursor: Cell<Option<(usize, usize)>>,
    container: RefCell<Weak<Core>>,
}

impl GridLayout {
    /// A grid of `columns` flow columns, with walk's defaults
    /// (margins 9, spacing 6, all stretch factors 1).
    pub fn new(columns: usize) -> GridLayout {
        GridLayout {
            columns: columns.max(1),
            margins: Cell::new(Margins::new(9, 9, 9, 9)),
            spacing: Cell::new(6),
            rows: Cell::new(0),
            row_stretches: RefCell::new(Vec::new()),
            column_stretches: RefCell::new(Vec::new()),
            entries: RefCell::new(std::collections::HashMap::new()),
            cells: RefCell::new(Vec::new()),
            alignment: Cell::new(Alignment2D::Default),
            cursor: Cell::new(Some((0, 0))),
            container: RefCell::new(Weak::new()),
        }
    }

    /// The margins in 1/96 inch units (walk's `SetMargins`).
    pub fn margins(&self) -> Margins {
        self.margins.get()
    }

    /// Sets the margins in 1/96 inch units and relayouts.
    pub fn set_margins(&self, margins: Margins) {
        self.margins.set(margins);
        self.relayout();
    }

    /// The default alignment for children without their own
    /// (walk's grid alignment).
    pub fn alignment(&self) -> Alignment2D {
        self.alignment.get()
    }

    /// Sets the default alignment and relayouts.
    pub fn set_alignment(&self, alignment: Alignment2D) {
        self.alignment.set(alignment);
        self.relayout();
    }

    /// The spacing between rows and columns in 1/96 inch units
    /// (walk's `SetSpacing`).
    pub fn spacing(&self) -> i32 {
        self.spacing.get()
    }

    /// Sets the spacing and relayouts.
    pub fn set_spacing(&self, spacing: i32) {
        self.spacing.set(spacing);
        self.relayout();
    }

    /// How many flow columns [`place_next`](Self::place_next)
    /// wraps at (walk's declarative `Grid.Columns`).
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// The next auto-flow cell for a `span_width`-wide child,
    /// advancing walk's builder cursor: row-major, wrapping when
    /// the span would exceed the columns.
    pub fn place_next(&self, span_width: usize) -> (usize, usize) {
        let span_width = span_width.max(1);
        let (mut row, mut column) = self.cursor.get().unwrap_or((0, 0));
        if column + span_width > self.columns {
            row += 1;
            column = 0;
        }
        let placed = (row, column);
        self.cursor.set(Some((row, column + span_width)));
        placed
    }

    /// Places `child` at `row`/`column` spanning `span_width` ×
    /// `span_height` cells (walk's `SetRange`), validating that
    /// the child belongs to the attached container.
    pub fn set_range(
        &self,
        child: &dyn Widget,
        row: usize,
        column: usize,
        span_width: usize,
        span_height: usize,
    ) -> Result<()> {
        if span_width < 1 || span_height < 1 {
            return Err(Error::Invalid(format!(
                "grid span {span_width}x{span_height} must be at least 1x1"
            )));
        }
        let Some(container) = self.container.borrow().upgrade() else {
            return Err(Error::Invalid("grid container required".into()));
        };
        let child_core = child.core();
        if !container
            .children
            .borrow()
            .iter()
            .any(|existing| std::rc::Rc::ptr_eq(existing, child_core))
        {
            return Err(Error::Invalid(
                "widget must be child of the grid container".into(),
            ));
        }
        let range = Range {
            row,
            column,
            span_width,
            span_height,
        };
        self.ensure_size(row + span_height, column + span_width);
        // Clear the child's previous cells, then fill the new
        // range (walk's setWidgetOnCells in SetRange).
        {
            let mut cells = self.cells.borrow_mut();
            for row_cells in cells.iter_mut() {
                for cell in row_cells.iter_mut() {
                    if *cell == Some(child_core.id) {
                        *cell = None;
                    }
                }
            }
            for row_cells in cells
                .iter_mut()
                .take(range.row + range.span_height)
                .skip(range.row)
            {
                row_cells[range.column..range.column + range.span_width]
                    .fill(Some(child_core.id));
            }
        }
        self.entries
            .borrow_mut()
            .insert(child_core.id, range);
        self.relayout();
        Ok(())
    }

    /// The cell range of a placed child (walk's `Range`).
    pub fn range(&self, child: &dyn Widget) -> Option<(usize, usize, usize, usize)> {
        self.entries
            .borrow()
            .get(&child.core().id)
            .map(|range| (range.row, range.column, range.span_width, range.span_height))
    }

    /// Grows the cell matrix (walk's `ensureSufficientSize`) and
    /// pads the stretch factors with walk's default of 1.
    fn ensure_size(&self, rows: usize, columns: usize) {
        if rows > self.rows.get() {
            self.rows.set(rows);
            self.row_stretches.borrow_mut().resize(rows, 1);
        }
        self.column_stretches.borrow_mut().resize(columns, 1);
        let mut cells = self.cells.borrow_mut();
        while cells.len() < rows {
            cells.push(vec![None; columns]);
        }
        for row in cells.iter_mut() {
            if row.len() < columns {
                row.resize(columns, None);
            }
        }
    }

    /// Walk's `RequestLayout` after a change.
    pub(crate) fn relayout(&self) {
        if let Some(container) = self.container.borrow().upgrade() {
            crate::layout::request_layout(&container);
        }
    }

    pub(crate) fn attach(&self, container: &Rc<Core>) {
        *self.container.borrow_mut() = Rc::downgrade(container);
    }

    pub(crate) fn margins96(&self) -> Margins {
        self.margins.get()
    }

    pub(crate) fn spacing96(&self) -> i32 {
        self.spacing.get()
    }

    pub(crate) fn with_cells<R>(&self, f: impl FnOnce(&GridData<'_>) -> R) -> R {
        let entries = self.entries.borrow();
        let cells = self.cells.borrow();
        let row_stretches = self.row_stretches.borrow();
        let column_stretches = self.column_stretches.borrow();
        f(&GridData {
            entries: &entries,
            cells: &cells,
            row_stretches: &row_stretches,
            column_stretches: &column_stretches,
        })
    }
}

/// Borrowed view of the grid data for one solver run.
pub(crate) struct GridData<'a> {
    pub entries: &'a std::collections::HashMap<sys::NativeId, Range>,
    pub cells: &'a Vec<Vec<Option<sys::NativeId>>>,
    pub row_stretches: &'a Vec<i32>,
    pub column_stretches: &'a Vec<i32>,
}

impl GridData<'_> {
    pub fn entry(&self, id: sys::NativeId) -> Option<&Range> {
        self.entries.get(&id)
    }

    pub fn child_at(&self, row: usize, column: usize) -> Option<sys::NativeId> {
        self.cells.get(row).and_then(|cells| cells.get(column)).copied().flatten()
    }

    pub fn dimensions(&self) -> (usize, usize) {
        let rows = self.cells.len();
        let columns = self.cells.first().map_or(0, |row| row.len());
        (rows, columns)
    }

    pub fn row_stretch(&self, row: usize) -> i32 {
        self.row_stretches.get(row).copied().unwrap_or(1)
    }

    pub fn column_stretch(&self, column: usize) -> i32 {
        self.column_stretches.get(column).copied().unwrap_or(1)
    }
}

// ---------------------------------------------------------------------------
// The solver: walk's gridLayoutItem (MinSizeForSize,
// sectionSizesForSpace, PerformLayout) over the GridData view.
// ---------------------------------------------------------------------------

use crate::geometry::margins_from_96dpi;

/// walk's `GridLayout` sizes: the grid's minimum for a given
/// space (its ideal size is the same — walk's
/// `gridLayoutItem.IdealSize` returns `MinSize`). Height-for-width
/// children count at their minimum here (walk measures them per
/// spanned width; v1 notes that difference).
pub(crate) fn grid_min_size_for_size(
    container: &Rc<Core>,
    grid: &crate::GridLayout,
    size: Size,
    ctx: &mut LayoutCtx,
) -> Size {
    let _ = container;
    grid.with_cells(|data| {
        let (rows, columns) = data.dimensions();
        if rows == 0 || columns == 0 {
            return Size::new(0, 0);
        }

        let widths = section_sizes(
            Horizontal::Yes,
            size.width,
            data,
            grid,
            ctx,
        );
        let mut heights = section_sizes(Horizontal::No, size.height, data, grid, ctx);
        // walk recomputes each row's height as the max of its
        // span-1 children's heights (the HeightForWidth part of
        // its loop is the v1 difference noted above).
        for (row, height) in heights.iter_mut().enumerate() {
            let mut max_height = 0i32;
            for column in 0..columns {
                let Some(id) = data.child_at(row, column) else {
                    continue;
                };
                let Some(child) = crate::sys::lookup(id) else {
                    continue;
                };
                if !should_layout_item(&child) {
                    continue;
                }
                let Some(range) = data.entry(id) else {
                    continue;
                };
                if range.span_height == 1 {
                    max_height = max_height.max(item_min_effective(&child, ctx).height);
                }
            }
            *height = max_height;
        }

        let margins = margins_from_96dpi(grid.margins96(), ctx.dpi);
        let spacing = crate::layout::int_from_96dpi(grid.spacing96(), ctx.dpi);

        let mut width = margins.h_near + margins.h_far;
        let mut height = margins.v_near + margins.v_far;
        for (index, value) in widths.iter().enumerate() {
            if *value > 0 {
                if index > 0 {
                    width += spacing;
                }
                width += value;
            }
        }
        for (index, value) in heights.iter().enumerate() {
            if *value > 0 {
                if index > 0 {
                    height += spacing;
                }
                height += value;
            }
        }
        Size::new(width.max(0), height.max(0))
    })
}

/// Which axis the section solver is running for (walk's
/// `orientation` parameter).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Horizontal {
    Yes,
    No,
}

/// walk's `sectionSizesForSpace`: the sizes of each row/column for
/// the available `space`, distributed by walk's three greedy
/// classes (greedy non-spacers first, then greedy spacers, then
/// the rest — each class sharing its excess space by stretch
/// factor, clamped to min/max).
fn section_sizes(
    axis: Horizontal,
    space: i32,
    data: &GridData<'_>,
    grid: &crate::GridLayout,
    ctx: &mut LayoutCtx,
) -> Vec<i32> {
    let (rows, columns) = data.dimensions();
    let (section_count, other_count) = match axis {
        Horizontal::Yes => (columns, rows),
        Horizontal::No => (rows, columns),
    };
    if section_count == 0 {
        return Vec::new();
    }

    let mut greedy_non_spacer = vec![false; section_count];
    let mut greedy_spacer = vec![false; section_count];
    let mut min_sizes = vec![0i32; section_count];
    let mut max_sizes = vec![0i32; section_count];

    for section in 0..section_count {
        for other in 0..other_count {
            let id = match axis {
                Horizontal::Yes => data.child_at(other, section),
                Horizontal::No => data.child_at(section, other),
            };
            let Some(id) = id else { continue };
            let Some(child) = crate::sys::lookup(id) else {
                continue;
            };
            if !should_layout_item(&child) {
                continue;
            }
            let Some(range) = data.entry(id) else {
                continue;
            };
            let flags = flags_of(&child);
            let geometry = *child.geometry.borrow();
            let preferred = item_ideal_size(&child, ctx);
            let unspanned = match axis {
                Horizontal::Yes => range.span_width == 1,
                Horizontal::No => range.span_height == 1,
            };

            match axis {
                Horizontal::Yes => {
                    if unspanned {
                        min_sizes[section] =
                            min_sizes[section].max(item_min_effective(&child, ctx).width);
                    }
                    if geometry.max_size.width > 0 {
                        max_sizes[section] = max_sizes[section].max(geometry.max_size.width);
                    } else if preferred.width > 0 && !flags.contains(LayoutFlags::GROWABLE_HORZ) {
                        max_sizes[section] = max_sizes[section].max(preferred.width);
                    } else {
                        max_sizes[section] = 32768;
                    }
                    if unspanned && flags.contains(LayoutFlags::GREEDY_HORZ) {
                        if child.kind == crate::core::Kind::Spacer {
                            greedy_spacer[section] = true;
                        } else {
                            greedy_non_spacer[section] = true;
                        }
                    }
                }
                Horizontal::No => {
                    if unspanned {
                        min_sizes[section] =
                            min_sizes[section].max(item_min_effective(&child, ctx).height);
                    }
                    if geometry.max_size.height > 0 {
                        max_sizes[section] = max_sizes[section].max(geometry.max_size.height);
                    } else if preferred.height > 0 && !flags.contains(LayoutFlags::GROWABLE_VERT) {
                        max_sizes[section] = max_sizes[section].max(preferred.height);
                    } else {
                        max_sizes[section] = 32768;
                    }
                    if unspanned && flags.contains(LayoutFlags::GREEDY_VERT) {
                        if child.kind == crate::core::Kind::Spacer {
                            greedy_spacer[section] = true;
                        } else {
                            greedy_non_spacer[section] = true;
                        }
                    }
                }
            }
        }
    }

    // walk's gridLayoutSectionInfoList sort: greedy non-spacers
    // first, then greedy spacers, then the rest — within a class
    // by min descending, then by max/stretch ascending; stable.
    let mut order: Vec<usize> = (0..section_count).collect();
    let stretch_at = |section: usize| match axis {
        Horizontal::Yes => data.column_stretch(section),
        Horizontal::No => data.row_stretch(section),
    };
    let less = |a: usize, b: usize| -> bool {
        let (a_non, b_non) = (greedy_non_spacer[a], greedy_non_spacer[b]);
        let (a_spacer, b_spacer) = (greedy_spacer[a], greedy_spacer[b]);
        if a_non == b_non {
            if a_spacer == b_spacer {
                let min_diff = min_sizes[a] - min_sizes[b];
                if min_diff == 0 {
                    let a_stretch = stretch_at(a).max(1);
                    let b_stretch = stretch_at(b).max(1);
                    return max_sizes[a] / a_stretch < max_sizes[b] / b_stretch;
                }
                return min_diff > 0;
            }
            return a_spacer;
        }
        a_non
    };
    order.sort_by(|a, b| {
        if less(*a, *b) {
            std::cmp::Ordering::Less
        } else if less(*b, *a) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });

    let mut total_stretch = [0i32; 3];
    let mut counts = [0usize; 3];
    let mut min_sizes_remaining = min_sizes.iter().sum::<i32>();
    for section in 0..section_count {
        let class = if greedy_non_spacer[section] {
            0
        } else if greedy_spacer[section] {
            1
        } else {
            2
        };
        total_stretch[class] += stretch_at(section);
        counts[class] += 1;
    }

    let margins = margins_from_96dpi(grid.margins96(), ctx.dpi);
    let spacing = crate::layout::int_from_96dpi(grid.spacing96(), ctx.dpi);
    let mut space = match axis {
        Horizontal::Yes => space - margins.h_near - margins.h_far,
        Horizontal::No => space - margins.v_near - margins.v_far,
    };

    let mut spacing_remaining = 0i32;
    for max in &max_sizes {
        if *max > 0 {
            spacing_remaining += spacing;
        }
    }
    if spacing_remaining > 0 {
        spacing_remaining -= spacing;
    }

    let mut sizes = vec![0i32; section_count];
    let mut offset = 0usize;
    for class in 0..3 {
        let mut stretch_remaining = total_stretch[class];
        for _ in 0..counts[class] {
            let section = order[offset];
            offset += 1;
            let stretch = stretch_at(section).max(1);
            let min = min_sizes[section];
            let max = max_sizes[section];
            let mut size = min;

            if min < max && stretch_remaining > 0 {
                let excess = f64::from(space - min_sizes_remaining - spacing_remaining);
                size += (excess * f64::from(stretch) / f64::from(stretch_remaining)) as i32;
                size = size.clamp(min, max);
            }

            sizes[section] = size;
            min_sizes_remaining -= min;
            stretch_remaining -= stretch;
            space -= size + spacing;
            spacing_remaining -= spacing;
        }
    }
    sizes
}

/// walk's `PerformLayout`: the cells' bounds — margins, spacing,
/// spans, the ideal-size clamp for non-growable children and
/// alignment — then `apply_bounds` plus the same container
/// recursion the box pass does.
pub(crate) fn layout_grid_container(
    container: &Rc<Core>,
    grid: &crate::GridLayout,
    size: Size,
    ctx: &mut LayoutCtx,
) {
    container.geometry.borrow_mut().client_size = size;

    let (rows, columns) = grid.with_cells(|data| data.dimensions());
    if rows == 0 || columns == 0 {
        return;
    }

    let widths = grid.with_cells(|data| section_sizes(Horizontal::Yes, size.width, data, grid, ctx));
    let heights = grid.with_cells(|data| {
        section_sizes(Horizontal::No, size.height, data, grid, ctx)
    });

    let margins = margins_from_96dpi(grid.margins96(), ctx.dpi);
    let spacing = crate::layout::int_from_96dpi(grid.spacing96(), ctx.dpi);
    let default_alignment = grid.alignment();

    // walk iterates its item map; ours iterates entries (order
    // affects only paint order, not geometry).
    let placements: Vec<(sys::NativeId, Range)> = grid.with_cells(|data| {
        data.entries
            .iter()
            .map(|(id, range)| (*id, *range))
            .collect()
    });
    for (id, range) in placements {
        let Some(child) = crate::sys::lookup(id) else {
            continue;
        };
        if !should_layout_item(&child) {
            continue;
        }

        let mut x = margins.h_near;
        for column in 0..range.column {
            if let Some(width) = widths.get(column)
                && *width > 0
            {
                x += width + spacing;
            }
        }
        let mut y = margins.v_near;
        for row in 0..range.row {
            if let Some(height) = heights.get(row)
                && *height > 0
            {
                y += height + spacing;
            }
        }

        let width = spanned_size(&widths, range.column, range.span_width, spacing);
        let height = spanned_size(&heights, range.row, range.span_height, spacing);

        let flags = flags_of(&child);
        let geometry = *child.geometry.borrow();
        let mut cell_width = width;
        let mut cell_height = height;

        if !flags.contains(LayoutFlags::GROWABLE_HORZ)
            || !flags.contains(LayoutFlags::GROWABLE_VERT)
        {
            let ideal = item_ideal_size(&child, ctx);
            if !flags.contains(LayoutFlags::GROWABLE_HORZ) {
                let mut preferred = ideal.width;
                if geometry.max_size.width > 0 && preferred > geometry.max_size.width {
                    preferred = geometry.max_size.width;
                }
                cell_width = preferred.min(width);
            }
            if !flags.contains(LayoutFlags::GROWABLE_VERT) {
                let mut preferred = ideal.height;
                if geometry.max_size.height > 0 && preferred > geometry.max_size.height {
                    preferred = geometry.max_size.height;
                }
                cell_height = preferred.min(height);
            }
        }

        // walk: a child without its own alignment takes the
        // layout's — and a grid without one behaves like walk's
        // AlignHVDefault falling through its switch: no offset,
        // i.e. near.
        let alignment = if geometry.alignment == Alignment2D::Default {
            if default_alignment == Alignment2D::Default {
                Alignment2D::HNearVNear
            } else {
                default_alignment
            }
        } else {
            geometry.alignment
        };
        match alignment.h() {
            crate::geometry::HAlign::Near => {}
            crate::geometry::HAlign::Center => x += (width - cell_width) / 2,
            crate::geometry::HAlign::Far => x += width - cell_width,
        }
        match alignment.v() {
            crate::geometry::VAlign::Near => {}
            crate::geometry::VAlign::Center => y += (height - cell_height) / 2,
            crate::geometry::VAlign::Far => y += height - cell_height,
        }

        crate::core::apply_bounds(
            &child,
            Rectangle::new(x, y, cell_width.max(0), cell_height.max(0)),
        );
        // Walk recurses into every laid-out container; the same
        // here for both layout kinds.
        crate::layout::layout_child_recursively(&child, Size::new(cell_width, cell_height), ctx);
    }
}

/// The combined size of `count` sections starting at `from`
/// (walk's spannedWidth/spannedHeight).
fn spanned_size(sizes: &[i32], from: usize, count: usize, spacing: i32) -> i32 {
    let mut total = 0i32;
    for index in from..from + count {
        if let Some(size) = sizes.get(index)
            && *size > 0
        {
            if index > from {
                total += spacing;
            }
            total += size;
        }
    }
    total
}

/// A form-style row builder over a container's [`GridLayout`]:
/// one call places a label and its control (walk's `Form` with
/// `LayoutStrategy`, without the reflection — gh-10).
///
/// [`Form::new`] attaches a `columns`-wide grid; [`row`](Form::row)
/// puts the caption in the first column and the control across
/// the rest, advancing one row per call — the same flow the
/// manual `place_next`/`set_range` sequence produces, minus the
/// boilerplate every port used to write.
pub struct Form<'a> {
    container: &'a dyn Container,
    grid: Rc<GridLayout>,
}

impl<'a> Form<'a> {
    /// Attaches a `columns`-wide grid layout to `container` and
    /// returns a form over it (walk's `Form`, label-then-control
    /// rows). Two columns is the minimum: one for the caption,
    /// one for the control.
    pub fn new(container: &'a dyn Container, columns: usize) -> Result<Form<'a>> {
        if columns < 2 {
            return Err(Error::Invalid(format!(
                "a form needs at least two columns, got {columns}"
            )));
        }
        container.set_grid_layout(GridLayout::new(columns));
        let grid = container.grid_layout().ok_or_else(|| {
            Error::Invalid("grid layout missing after attach".into())
        })?;
        Ok(Form { container, grid })
    }

    /// Adds a labeled control row: the caption in the first
    /// column, `control` spanning the rest, one row advanced
    /// (walk's Form row). The control must be a child of the
    /// form's container — [`set_range`](GridLayout::set_range)
    /// validates that.
    pub fn row(&self, label: &str, control: &dyn Widget) -> Result<()> {
        let (label_row, label_column) = self.grid.place_next(1);
        let caption = Label::new(self.container)?;
        caption.set_text(label)?;
        self.grid
            .set_range(&caption, label_row, label_column, 1, 1)?;

        let (row, column) = self.grid.place_next(1);
        let span = self.grid.columns().saturating_sub(1).max(1);
        self.grid.set_range(control, row, column, span, 1)?;
        Ok(())
    }

    /// The grid the form drives — placement introspection
    /// (`range`) and further manual calls.
    pub fn grid(&self) -> &Rc<GridLayout> {
        &self.grid
    }
}
