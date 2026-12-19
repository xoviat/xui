//! Geometry primitives: sizes, points, rectangles, margins, alignment,
//! and DPI scaling helpers.
//!
//! Port of walk's `simpletypes.go` and the `...From96DPI`/`...To96DPI`
//! helpers in `util.go`. Two unit systems are in use, as in walk, and
//! the public API keeps them apart by type: [`Size`], [`Point`] and
//! [`Rectangle`] are *native pixels*, [`Size96`] and [`Margins`] are
//! 1/96 inch units (walk's unit for top-level window sizes and box
//! layout margins). The `...From96DPI`/`...To96DPI` helpers below
//! convert between them.

/// A size in **1/96 inch units** — walk's unit for top-level
/// window sizes ([`MainWindow::set_size`](crate::MainWindow::set_size),
/// `set_client_size` and the declarative `.size`), scaled to the
/// window's DPI at the seam. Deliberately a different type from
/// [`Size`]: passing pixels where 1/96 inch is expected (or the
/// other way round) is now a compile error, not a silent
/// mis-size (REVIEW: unambiguous geometry units).
///
/// [`MainWindow::set_size`]: crate::MainWindow::set_size
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Size96 {
    pub width: i32,
    pub height: i32,
}

impl Size96 {
    /// A size of `width`×`height` in 1/96 inch units.
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }
}

/// A size in **native pixels** — widget bounds, min/max sizes,
/// layout results. Top-level window sizes use [`Size96`] instead,
/// so the two unit systems never mix at a call site (REVIEW:
/// unambiguous geometry units).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

impl Size {
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }

    /// Returns true if both dimensions are zero.
    pub fn is_empty(&self) -> bool {
        self.width == 0 && self.height == 0
    }
}

/// A point in native pixels or 1/96 inch units, depending on context.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// A rectangle in native pixels or 1/96 inch units, depending on context.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rectangle {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rectangle {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }
}

/// Margins in **1/96 inch units** — what `set_margins` takes and
/// `margins()` returns (the layout converts to native pixels
/// internally through `margins_from_96dpi`), walk's unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Margins {
    pub h_near: i32,
    pub v_near: i32,
    pub h_far: i32,
    pub v_far: i32,
}

impl Margins {
    pub const fn new(h_near: i32, v_near: i32, h_far: i32, v_far: i32) -> Self {
        Self {
            h_near,
            v_near,
            h_far,
            v_far,
        }
    }

    pub fn is_zero(&self) -> bool {
        *self == Self::default()
    }
}

/// One-dimensional alignment, port of walk's `Alignment1D`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment1D {
    #[default]
    Default,
    Near,
    Center,
    Far,
}

/// Two-dimensional alignment, port of walk's `Alignment2D`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment2D {
    #[default]
    Default,
    HNearVNear,
    HCenterVNear,
    HFarVNear,
    HNearVCenter,
    HCenterVCenter,
    HFarVCenter,
    HNearVFar,
    HCenterVFar,
    HFarVFar,
}

/// Horizontal part of an [`Alignment2D`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HAlign {
    Near,
    Center,
    Far,
}

/// Vertical part of an [`Alignment2D`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VAlign {
    Near,
    Center,
    Far,
}

impl Alignment2D {
    /// The horizontal part. `Default` maps to `Center`, which reproduces
    /// walk's placement switches: their `default` branch catches both
    /// `AlignHCenter*` and `AlignHVDefault`.
    pub(crate) fn h(self) -> HAlign {
        match self {
            Self::Default | Self::HCenterVNear | Self::HCenterVCenter | Self::HCenterVFar => {
                HAlign::Center
            }
            Self::HNearVNear | Self::HNearVCenter | Self::HNearVFar => HAlign::Near,
            Self::HFarVNear | Self::HFarVCenter | Self::HFarVFar => HAlign::Far,
        }
    }

    /// The vertical part, with the same `Default` to `Center` mapping.
    pub(crate) fn v(self) -> VAlign {
        match self {
            Self::Default | Self::HCenterVCenter | Self::HNearVCenter | Self::HFarVCenter => {
                VAlign::Center
            }
            Self::HNearVNear | Self::HCenterVNear | Self::HFarVNear => VAlign::Near,
            Self::HNearVFar | Self::HCenterVFar | Self::HFarVFar => VAlign::Far,
        }
    }
}

fn scale_int(value: i32, scale: f64) -> i32 {
    (f64::from(value) * scale).round() as i32
}

/// Converts from 1/96 inch units to native pixels.
pub fn int_from_96dpi(value: i32, dpi: u32) -> i32 {
    scale_int(value, f64::from(dpi) / 96.0)
}

/// Converts from native pixels to 1/96 inch units.
pub fn int_to_96dpi(value: i32, dpi: u32) -> i32 {
    scale_int(value, 96.0 / f64::from(dpi))
}

/// Converts from 1/96 inch units to native pixels.
pub fn size_from_96dpi(size: Size96, dpi: u32) -> Size {
    Size::new(
        int_from_96dpi(size.width, dpi),
        int_from_96dpi(size.height, dpi),
    )
}

/// Converts from native pixels to 1/96 inch units.
pub fn size_to_96dpi(size: Size, dpi: u32) -> Size96 {
    Size96::new(
        int_to_96dpi(size.width, dpi),
        int_to_96dpi(size.height, dpi),
    )
}

/// Converts from 1/96 inch units to native pixels.
pub fn margins_from_96dpi(margins: Margins, dpi: u32) -> Margins {
    Margins::new(
        int_from_96dpi(margins.h_near, dpi),
        int_from_96dpi(margins.v_near, dpi),
        int_from_96dpi(margins.h_far, dpi),
        int_from_96dpi(margins.v_far, dpi),
    )
}
