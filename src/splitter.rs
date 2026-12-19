//! Splitter — children separated by draggable sashes, port of
//! walk's `splitter.go` (HSplitter/VSplitter).
//!
//! The splitter manages its own layout (walk's `SetLayout` is
//! "not supported" there too): children alternate with thin
//! sash children — `[widget, sash, widget, ...]` — and the
//! sash positions *are* the split. The first reposition
//! distributes the space equally (walk's splitterLayout gives
//! every child stretch 1; `SetFixed` children keep their
//! current size), after which repositioning follows the sashes,
//! so a drag's result survives resizes — as walk's handle
//! positions do.
//!
//! The sashes carry the mouse events (walk's `splitterHandle`
//! with `MouseDown`/`MouseMove`/`MouseUp`): a drag moves the
//! sash between its neighbors' minimum sizes and re-lays the
//! container out. The event payload is read after the publish,
//! the usual xui pattern.
//!
//! v1 notes: `SetFixed` children are excluded from the initial
//! distribution (walk also excludes them from layout changes);
//! visibility is not yet considered (walk skips invisible
//! siblings); macOS receives the container but never fires the
//! mouse events (no public AppKit route — documented no-op).

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};

use crate::core::{Container, Core, Kind, Widget};
use crate::geometry::Rectangle;
use crate::layout::{int_from_96dpi, Orientation};
use crate::sys::{self, NativeId};
use crate::widgets::MouseButton;
use crate::Result;

#[derive(Clone)]
struct Drag {
    sash: Weak<Core>,
    start: (i32, i32),
    origin: (i32, i32),
}

/// The mutable state shared by the handle, the registry and the
/// sash handlers — `start_layout` enters through the core only,
/// so this is what the registry upgrades (weakly: the state
/// lives exactly as long as the `Splitter` value).
struct SplitterState {
    orientation: Cell<Orientation>,
    handle_width: Cell<i32>,
    user_children: Cell<usize>,
    fixed: RefCell<HashSet<usize>>,
    drag: RefCell<Option<Drag>>,
    /// The client size the current sash positions were computed
    /// for: a pass made before the splitter had a size (all
    /// zeros) must not be mistaken for a dragged layout.
    laid_out_for: Cell<i32>,
}

impl Default for SplitterState {
    fn default() -> SplitterState {
        // walk's newSplitter defaults to Horizontal.
        SplitterState {
            orientation: Cell::new(Orientation::Horizontal),
            handle_width: Cell::new(5),
            user_children: Cell::new(0),
            fixed: RefCell::new(HashSet::new()),
            drag: RefCell::new(None),
            laid_out_for: Cell::new(0),
        }
    }
}

thread_local! {
    // The live splitters by window id — weak, so a dropped
    // Splitter leaves no residue (like the tray's map).
    static SPLITTERS: RefCell<HashMap<NativeId, Weak<SplitterState>>> =
        RefCell::new(HashMap::new());
}

use std::collections::HashMap;

/// A container of children separated by draggable sashes (walk's
/// `Splitter` / `NewHSplitter` / `NewVSplitter`).
#[derive(Clone)]
pub struct Splitter {
    core: Rc<Core>,
    state: Rc<SplitterState>,
}

impl Splitter {
    /// Creates a splitter under `parent` with walk's default
    /// orientation (horizontal — `NewHSplitter`).
    pub fn new(parent: &dyn Container) -> Result<Splitter> {
        Splitter::with_orientation(parent, Orientation::Horizontal)
    }

    /// Creates a splitter under `parent` (walk's
    /// `NewHSplitter`/`NewVSplitter`).
    pub fn with_orientation(parent: &dyn Container, orientation: Orientation) -> Result<Splitter> {
        let id = sys::create_widget(Kind::Splitter, Some(parent.core().id), "", orientation)?;
        let core = Core::new(id, Kind::Splitter, true);
        core.orientation.set(orientation);
        sys::register(id, &core);
        parent.add_child(&core)?;
        let state = Rc::new(SplitterState {
            orientation: Cell::new(orientation),
            ..Default::default()
        });
        SPLITTERS.with(|map| map.borrow_mut().insert(id, Rc::downgrade(&state)));
        Ok(Splitter { core, state })
    }

    /// The orientation (walk's `Orientation`): horizontal lays
    /// children side by side, vertical stacks them.
    pub fn orientation(&self) -> Orientation {
        self.state.orientation.get()
    }

    /// The sash width in 1/96 inch units (walk's `HandleWidth`,
    /// default 5).
    pub fn handle_width(&self) -> i32 {
        self.state.handle_width.get()
    }

    /// Sets the sash width (walk's `SetHandleWidth`, at least 1)
    /// and re-lays out.
    pub fn set_handle_width(&self, width96: i32) -> Result<()> {
        if width96 < 1 {
            return Err(crate::error::Error::Invalid(
                "invalid handle width".into(),
            ));
        }
        if self.state.handle_width.replace(width96) == width96 {
            return Ok(());
        }
        crate::layout::start_layout(&self.core);
        Ok(())
    }

    /// Whether `item` keeps its size in the layout (walk's
    /// `SetFixed`): fixed children are excluded from the
    /// distribution.
    pub fn set_fixed(&self, item: &dyn Widget, fixed: bool) {
        let pointer = Rc::as_ptr(item.core()) as usize;
        if fixed {
            self.state.fixed.borrow_mut().insert(pointer);
        } else {
            self.state.fixed.borrow_mut().remove(&pointer);
        }
        crate::layout::start_layout(&self.core);
    }

    /// Whether `item` is fixed (walk's `Fixed`).
    pub fn is_fixed(&self, item: &dyn Widget) -> bool {
        self.state
            .fixed
            .borrow()
            .contains(&(Rc::as_ptr(item.core()) as usize))
    }
}

impl crate::core::sealed::Sealed for Splitter {}

impl Widget for Splitter {
    fn core(&self) -> &Rc<Core> {
        &self.core
    }
}

impl Container for Splitter {
    /// Adds a child, inserting a sash before it once there are
    /// two children (walk inserts a `splitterHandle` between
    /// every pair, on insertion).
    fn add_child(&self, child: &Rc<Core>) -> Result<()> {
        *child.parent.borrow_mut() = Rc::downgrade(&self.core);
        self.core.children.borrow_mut().push(child.clone());
        self.request_layout();

        let count = self.state.user_children.get() + 1;
        self.state.user_children.set(count);
        if count >= 2 {
            // A sash before the child just added — between it
            // and its predecessor.
            let children = &mut *self.core.children.borrow_mut();
            let index = children.len() - 1;
            let sash = make_sash(&self.core, &self.state)?;
            children.insert(index, sash);
        }
        Ok(())
    }

    /// The splitter lays its children out itself (walk's
    /// `SetLayout` returns "not supported") — the call only
    /// triggers a re-layout.
    fn set_layout(&self, _layout: crate::layout::BoxLayout) {
        self.request_layout();
    }
}

/// A sash: a thin child window with the three drag events
/// attached (walk's `splitterHandle`).
fn make_sash(splitter: &Rc<Core>, state: &Rc<SplitterState>) -> Result<Rc<Core>> {
    let id = sys::create_widget(
        Kind::Sash,
        Some(splitter.id),
        "",
        state.orientation.get(),
    )?;
    let sash = Core::new(id, Kind::Sash, true);
    sys::register(id, &sash);
    // The sash is chrome: a flat line, painted through the
    // stage-34 background on both live backends.
    let background = crate::brush::Background::Solid(crate::color::Color::rgb(160, 160, 160));
    sys::set_background_image(id, Some(&background.render()));

    attach_drag(splitter, state, &sash);
    Ok(sash)
}

/// The sash's drag protocol: down starts it, move slides the
/// sash (clamped by the neighbors' minimum sizes), up commits.
fn attach_drag(splitter: &Rc<Core>, state: &Rc<SplitterState>, sash: &Rc<Core>) {
    let splitter_weak = Rc::downgrade(splitter);
    let state_weak = Rc::downgrade(state);
    let sash_weak = Rc::downgrade(sash);

    sash.mouse_down.clone().attach(move || {
        let (Some(splitter), Some(state), Some(sash)) = (
            splitter_weak.upgrade(),
            state_weak.upgrade(),
            sash_weak.upgrade(),
        ) else {
            return;
        };
        let Some((x, y, button)) = *sash.mouse_event.borrow() else {
            return;
        };
        if button != MouseButton::Left {
            return;
        }
        let origin = {
            let geometry = sash.geometry.borrow();
            (geometry.bounds.x, geometry.bounds.y)
        };
        *state.drag.borrow_mut() = Some(Drag {
            sash: Rc::downgrade(&sash),
            start: (x, y),
            origin,
        });
        let _ = splitter;
    });

    let splitter_weak = Rc::downgrade(splitter);
    let state_weak = Rc::downgrade(state);
    let sash_weak = Rc::downgrade(sash);
    sash.mouse_move.clone().attach(move || {
        let (Some(splitter), Some(state), Some(sash)) = (
            splitter_weak.upgrade(),
            state_weak.upgrade(),
            sash_weak.upgrade(),
        ) else {
            return;
        };
        let Some(drag) = state
            .drag
            .borrow()
            .as_ref()
            .and_then(|drag| drag.clone_handle(&sash))
        else {
            return;
        };
        let Some((x, y, _)) = *sash.mouse_event.borrow() else {
            return;
        };
        slide_sash(&splitter, &state, &sash, &drag, x, y);
    });

    let splitter_weak = Rc::downgrade(splitter);
    let state_weak = Rc::downgrade(state);
    sash.mouse_up.clone().attach(move || {
        let (Some(splitter), Some(state)) = (splitter_weak.upgrade(), state_weak.upgrade()) else {
            return;
        };
        let had = state.drag.borrow_mut().take().is_some();
        if had {
            crate::layout::start_layout(&splitter);
        }
    });
}

impl Drag {
    /// The drag only applies while its sash is the one moving.
    fn clone_handle(&self, sash: &Rc<Core>) -> Option<Drag> {
        let current = self.sash.upgrade()?;
        if Rc::ptr_eq(&current, sash) {
            Some(self.clone())
        } else {
            None
        }
    }
}

/// Move the sash to the cursor position, clamped so both
/// neighbors keep their minimum size — walk's MouseMove clamp
/// with `minSizeEffective`.
fn slide_sash(
    splitter: &Rc<Core>,
    state: &SplitterState,
    sash: &Rc<Core>,
    drag: &Drag,
    x: i32,
    y: i32,
) {
    let horizontal = state.orientation.get() == Orientation::Horizontal;
    let cursor = if horizontal { x } else { y };
    let start = if horizontal { drag.start.0 } else { drag.start.1 };
    let origin = if horizontal { drag.origin.0 } else { drag.origin.1 };
    let mut target = origin + (cursor - start);

    let children: Vec<Rc<Core>> = splitter.children.borrow().clone();
    let Some(sash_index) = children.iter().position(|c| Rc::ptr_eq(c, sash)) else {
        return;
    };
    let handle = int_from_96dpi(state.handle_width.get(), sys::dpi(splitter.id));

    let axis_of = |core: &Rc<Core>| {
        let geometry = core.geometry.borrow();
        if horizontal {
            (geometry.bounds.x, geometry.bounds.width)
        } else {
            (geometry.bounds.y, geometry.bounds.height)
        }
    };
    let min_of = |core: &Rc<Core>| {
        let size = sys::measure(core);
        if horizontal {
            size.min.width
        } else {
            size.min.height
        }
    };

    if let Some(prev) = children[..sash_index].iter().rev().find(|c| c.kind != Kind::Sash) {
        let (pos, size) = axis_of(prev);
        let min = min_of(prev);
        target = target.max(pos + size.max(min));
    }
    if let Some(next) = children[sash_index + 1..].iter().find(|c| c.kind != Kind::Sash) {
        let (pos, _) = axis_of(next);
        let min = min_of(next);
        target = target.min(pos - min - handle);
    }

    {
        let mut geometry = sash.geometry.borrow_mut();
        if horizontal {
            geometry.bounds.x = target;
        } else {
            geometry.bounds.y = target;
        }
    }
    sys::set_bounds(sash.id, sash.geometry.borrow().bounds);
    crate::layout::start_layout(splitter);
}

/// The layout entry — `start_layout` routes here for a splitter
/// (walk's `splitterLayout.PerformLayout`): the first pass
/// distributes the space (fixed children keep their size),
/// later passes follow the sash positions.
pub(crate) fn reposition(form: &Rc<Core>) {
    let Some(state) = SPLITTERS
        .with(|map| map.borrow().get(&form.id).and_then(|weak| weak.upgrade()))
    else {
        return;
    };
    let horizontal = state.orientation.get() == Orientation::Horizontal;
    let dpi = sys::dpi(form.id);
    let handle = int_from_96dpi(state.handle_width.get(), dpi);
    let client = sys::client_size(form.id);
    let total = if horizontal { client.width } else { client.height };

    let children: Vec<Rc<Core>> = form.children.borrow().clone();
    if children.is_empty() {
        return;
    }
    let sashes: Vec<usize> = children
        .iter()
        .enumerate()
        .filter(|(_, child)| child.kind == Kind::Sash)
        .map(|(index, _)| index)
        .collect();
    if sashes.is_empty() {
        return;
    }

    // Walked from the sashes when they carry positions (a drag
    // or a previous pass at THIS size), distributed when not —
    // a pass that ran before the splitter was sized left all
    // zeros and must not be mistaken for one.
    let sized_before = state.laid_out_for.get() == total;
    let positioned = sized_before
        && sashes.iter().any(|index| {
            let geometry = children[*index].geometry.borrow();
            if horizontal {
                geometry.bounds.width > 0
            } else {
                geometry.bounds.height > 0
            }
        });

    let mut cursor = 0i32;
    if positioned {
        // [w0][sash][w1][sash][w2] — each widget spans from the
        // previous sash's end to the next sash's start.
        let mut pending: Vec<Rc<Core>> = Vec::new();
        for child in &children {
            if child.kind == Kind::Sash {
                flush_widgets(&mut pending, axis_origin(child, horizontal), &mut cursor, horizontal);
                set_axis(child, cursor, handle, horizontal);
                cursor += handle;
            } else {
                pending.push(child.clone());
            }
        }
        flush_widgets(&mut pending, total, &mut cursor, horizontal);
    } else {
        // Initial distribution: fixed children keep their size,
        // the rest share what is left (walk's stretch 1 each).
        let widgets: Vec<&Rc<Core>> = children
            .iter()
            .filter(|child| child.kind != Kind::Sash)
            .collect();
        let movable: Vec<&Rc<Core>> = widgets
            .iter()
            .copied()
            .filter(|child| !is_fixed(state.as_ref(), child))
            .collect();
        let handle_total = handle * sashes.len() as i32;
        let fixed_total: i32 = widgets
            .iter()
            .filter(|child| is_fixed(state.as_ref(), child))
            .map(|child| axis_size(child, horizontal))
            .sum();
        let mut remaining = total - handle_total - fixed_total;
        let share = remaining / (movable.len().max(1) as i32);
        let share = if share < 1 { 1 } else { share };
        let mut movable_done = 0usize;
        for child in &children {
            if child.kind == Kind::Sash {
                set_axis(child, cursor, handle, horizontal);
                cursor += handle;
            } else if is_fixed(state.as_ref(), child) {
                let size = axis_size(child, horizontal).max(1);
                set_axis(child, cursor, size, horizontal);
                cursor += size;
            } else {
                // The last movable takes the remainder so the
                // row always lands exactly on the edge.
                movable_done += 1;
                let size = if movable_done == movable.len() {
                    remaining.max(1)
                } else {
                    share
                };
                set_axis(child, cursor, size, horizontal);
                cursor += size;
                remaining -= size;
            }
        }
    }
    state.laid_out_for.set(total);
}

fn is_fixed(state: &SplitterState, core: &Rc<Core>) -> bool {
    state.fixed.borrow().contains(&(Rc::as_ptr(core) as usize))
}

/// Give the widgets collected since the last sash their span,
/// dividing it evenly (the last takes the remainder).
fn flush_widgets(pending: &mut Vec<Rc<Core>>, end: i32, cursor: &mut i32, horizontal: bool) {
    let n = pending.len();
    if n == 0 {
        return;
    }
    let span = end - *cursor;
    let mut used = 0;
    for (i, child) in pending.iter().enumerate() {
        let width = if i + 1 == n { span - used } else { span / n as i32 };
        set_axis(child, *cursor, width, horizontal);
        *cursor += width;
        used += width;
    }
    pending.clear();
}

fn axis_origin(core: &Rc<Core>, horizontal: bool) -> i32 {
    let geometry = core.geometry.borrow();
    if horizontal {
        geometry.bounds.x
    } else {
        geometry.bounds.y
    }
}

fn axis_size(core: &Rc<Core>, horizontal: bool) -> i32 {
    let geometry = core.geometry.borrow();
    if horizontal {
        geometry.bounds.width
    } else {
        geometry.bounds.height
    }
}

fn set_axis(core: &Rc<Core>, position: i32, size: i32, horizontal: bool) {
    let (x, y, width, height) = {
        let geometry = core.geometry.borrow();
        (
            geometry.bounds.x,
            geometry.bounds.y,
            geometry.bounds.width,
            geometry.bounds.height,
        )
    };
    let bounds = if horizontal {
        Rectangle::new(position, y, size.max(1), height.max(1))
    } else {
        Rectangle::new(x, position, width.max(1), size.max(1))
    };
    core.geometry.borrow_mut().bounds = bounds;
    sys::set_bounds(core.id, bounds);
}
