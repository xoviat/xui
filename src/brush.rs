//! Gradient brushes and widget backgrounds, port of walk's
//! `brush.go` gradient types (`GradientBrush`, `GradientVertex`,
//! `GradientTriangle`, `GradientStop`) and the `Background`
//! property they feed.
//!
//! A brush is a triangle mesh over colored vertexes (walk's
//! `NewGradientBrush`) or a two-color linear gradient built as a
//! strip of them (walk's `NewHorizontalGradientBrush` /
//! `NewVerticalGradientBrush`). Coordinates are normalized
//! (0..1) unless they exceed 1, which walk treats as absolute
//! pixels. [`Background::render`] rasterizes the mesh with
//! barycentric interpolation — walk hands the same mesh to a
//! bitmap brush (`GradientFillRectanglePixels` for the linear
//! case), and the backends stretch the result behind the
//! widget's children.

use crate::color::Color;
use crate::error::{Error, Result};
use image::RgbaImage;

/// One colored point of a gradient mesh (walk's `GradientVertex`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientVertex {
    /// Horizontal position — 0..1 normalized, or pixels when the
    /// mesh is absolute (walk's rule: any coordinate above 1).
    pub x: f64,
    /// Vertical position — same convention as [`x`](Self::x).
    pub y: f64,
    /// The color at this point.
    pub color: Color,
}

/// One triangle of a gradient mesh (walk's `GradientTriangle`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientTriangle {
    /// Index into the vertex list.
    pub vertex1: usize,
    /// Index into the vertex list.
    pub vertex2: usize,
    /// Index into the vertex list.
    pub vertex3: usize,
}

/// One color stop of a linear gradient (walk's `GradientStop`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    /// Position along the gradient, 0..1 (walk's `Offset`).
    pub offset: f64,
    /// The stop's color.
    pub color: Color,
}

/// A gradient mesh brush (walk's `GradientBrush`).
#[derive(Clone, Debug, PartialEq)]
pub struct GradientBrush {
    vertexes: Vec<GradientVertex>,
    triangles: Vec<GradientTriangle>,
}

impl GradientBrush {
    /// A mesh from explicit vertexes and triangles (walk's
    /// `NewGradientBrush`): at least three vertexes and one
    /// triangle.
    pub fn new(vertexes: Vec<GradientVertex>, triangles: Vec<GradientTriangle>) -> Result<GradientBrush> {
        if vertexes.len() < 3 {
            return Err(Error::Invalid("at least 3 vertexes are required".into()));
        }
        if triangles.is_empty() {
            return Err(Error::Invalid("at least 1 triangle is required".into()));
        }
        for triangle in &triangles {
            for index in [triangle.vertex1, triangle.vertex2, triangle.vertex3] {
                if index >= vertexes.len() {
                    return Err(Error::Invalid("triangle vertex out of range".into()));
                }
            }
        }
        Ok(GradientBrush {
            vertexes,
            triangles,
        })
    }

    /// A horizontal two-color-per-stop gradient (walk's
    /// `NewHorizontalGradientBrush`).
    pub fn horizontal(stops: &[GradientStop]) -> Result<GradientBrush> {
        GradientBrush::from_stops(stops, true)
    }

    /// A vertical two-color-per-stop gradient (walk's
    /// `NewVerticalGradientBrush`).
    pub fn vertical(stops: &[GradientStop]) -> Result<GradientBrush> {
        GradientBrush::from_stops(stops, false)
    }

    /// walk's `newGradientBrushWithOrientation`: each stop becomes
    /// two vertexes across the strip, and each pair of stops two
    /// triangles between them.
    fn from_stops(stops: &[GradientStop], horizontal: bool) -> Result<GradientBrush> {
        if stops.len() < 2 {
            return Err(Error::Invalid("at least 2 stops are required".into()));
        }
        let mut vertexes = Vec::new();
        let mut triangles = Vec::new();
        for (i, stop) in stops.iter().enumerate() {
            let (x0, y0, x1, y1) = if horizontal {
                (stop.offset, 0.0, stop.offset, 1.0)
            } else {
                (0.0, stop.offset, 1.0, stop.offset)
            };
            vertexes.push(GradientVertex {
                x: x0,
                y: y0,
                color: stop.color,
            });
            vertexes.push(GradientVertex {
                x: x1,
                y: y1,
                color: stop.color,
            });
            if i > 0 {
                triangles.push(GradientTriangle {
                    vertex1: i * 2 - 2,
                    vertex2: i * 2 + 1,
                    vertex3: i * 2 - 1,
                });
                triangles.push(GradientTriangle {
                    vertex1: i * 2 - 2,
                    vertex2: i * 2,
                    vertex3: i * 2 + 1,
                });
            }
        }
        GradientBrush::new(vertexes, triangles)
    }

    /// Rasterizes the mesh into an RGBA image of `width` ×
    /// `height` — barycentric interpolation across each triangle
    /// (walk renders the same mesh into a bitmap brush).
    pub fn render(&self, width: usize, height: usize) -> RgbaImage {
        let width = width.max(1);
        let height = height.max(1);
        let mut image = RgbaImage::new(width as u32, height as u32);

        // walk's absolute rule: any coordinate above 1 means the
        // mesh is in pixels; otherwise it is normalized to the
        // bounds.
        let absolute = self
            .vertexes
            .iter()
            .any(|vertex| vertex.x > 1.0 || vertex.y > 1.0);
        let scale_x = if absolute { 1.0 } else { (width - 1) as f64 };
        let scale_y = if absolute { 1.0 } else { (height - 1) as f64 };
        let points: Vec<(f64, f64, Color)> = self
            .vertexes
            .iter()
            .map(|vertex| (vertex.x * scale_x, vertex.y * scale_y, vertex.color))
            .collect();

        for triangle in &self.triangles {
            let a = points[triangle.vertex1];
            let b = points[triangle.vertex2];
            let c = points[triangle.vertex3];
            let min_x = a.0.min(b.0).min(c.0).floor().max(0.0) as usize;
            let max_x = a.0.max(b.0).max(c.0).ceil().min((width - 1) as f64) as usize;
            let min_y = a.1.min(b.1).min(c.1).floor().max(0.0) as usize;
            let max_y = a.1.max(b.1).max(c.1).ceil().min((height - 1) as f64) as usize;

            let area = edge((a.0, a.1), (b.0, b.1), (c.0, c.1));
            if area.abs() < f64::EPSILON {
                continue;
            }
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let p = (x as f64, y as f64);
                    let w1 = edge((b.0, b.1), (c.0, c.1), p) / area;
                    let w2 = edge((c.0, c.1), (a.0, a.1), p) / area;
                    let w3 = 1.0 - w1 - w2;
                    // A small epsilon keeps shared edges covered
                    // exactly once without gaps.
                    if w1 >= -1e-6 && w2 >= -1e-6 && w3 >= -1e-6 {
                        let mix = |c1: u8, c2: u8, c3: u8| {
                            (w1 * c1 as f64 + w2 * c2 as f64 + w3 * c3 as f64)
                                .round()
                                .clamp(0.0, 255.0) as u8
                        };
                        image.put_pixel(
                            x as u32,
                            y as u32,
                            image::Rgba([
                                mix(a.2.r, b.2.r, c.2.r),
                                mix(a.2.g, b.2.g, c.2.g),
                                mix(a.2.b, b.2.b, c.2.b),
                                255,
                            ]),
                        );
                    }
                }
            }
        }
        image
    }
}

/// The signed edge product used for both the triangle area and
/// the barycentric weights.
fn edge(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> f64 {
    (p.0 - a.0) * (b.1 - a.1) - (p.1 - a.1) * (b.0 - a.0)
}

/// What a widget paints behind its children (walk's `Background`
/// property — the brushes `SetBackground` accepts: solid and
/// gradient for now, where walk also has bitmap brushes).
#[derive(Clone, Debug, PartialEq)]
pub enum Background {
    /// A flat fill (walk's `NewSolidColorBrush`).
    Solid(Color),
    /// A gradient mesh (walk's `GradientBrush`).
    Gradient(GradientBrush),
}

/// The canonical raster size backgrounds are rendered at — the
/// backends stretch it to the widget (walk's linear brush is a
/// one-pixel strip stretched the same way).
pub(crate) const BACKGROUND_SIZE: usize = 256;

impl Background {
    /// The background as an RGBA image at the canonical size
    /// (solids are a 1×1 pixel — stretching keeps them flat).
    pub(crate) fn render(&self) -> RgbaImage {
        match self {
            Background::Solid(color) => {
                let mut pixel = RgbaImage::new(1, 1);
                pixel.put_pixel(0, 0, image::Rgba([color.r, color.g, color.b, 255]));
                pixel
            }
            Background::Gradient(brush) => brush.render(BACKGROUND_SIZE, BACKGROUND_SIZE),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_gradients_run_from_first_stop_to_last() {
        let stops = [
            GradientStop {
                offset: 0.0,
                color: Color::rgb(255, 0, 0),
            },
            GradientStop {
                offset: 1.0,
                color: Color::rgb(0, 0, 255),
            },
        ];
        let vertical = GradientBrush::vertical(&stops).expect("vertical");
        let image = vertical.render(8, 8);
        assert_eq!(image.get_pixel(4, 0).0[..3], [255, 0, 0], "top is color1");
        assert_eq!(image.get_pixel(4, 7).0[..3], [0, 0, 255], "bottom is color2");

        let horizontal = GradientBrush::horizontal(&stops).expect("horizontal");
        let image = horizontal.render(8, 8);
        assert_eq!(image.get_pixel(0, 4).0[..3], [255, 0, 0], "left is color1");
        assert_eq!(image.get_pixel(7, 4).0[..3], [0, 0, 255], "right is color2");
    }

    #[test]
    fn a_single_color_stops_fills_the_area() {
        // Two identical stops: every covered pixel is that color.
        let stops = [
            GradientStop {
                offset: 0.0,
                color: Color::rgb(10, 20, 30),
            },
            GradientStop {
                offset: 1.0,
                color: Color::rgb(10, 20, 30),
            },
        ];
        let image = GradientBrush::vertical(&stops)
            .expect("brush")
            .render(6, 6);
        for pixel in image.pixels() {
            assert_eq!(pixel.0[..3], [10, 20, 30]);
        }
    }

    #[test]
    fn brush_validation_matches_walk() {
        assert!(GradientBrush::new(vec![], vec![]).is_err(), "no vertexes");
        assert!(
            GradientBrush::new(
                vec![
                    GradientVertex { x: 0.0, y: 0.0, color: Color::BLACK },
                    GradientVertex { x: 1.0, y: 0.0, color: Color::BLACK },
                    GradientVertex { x: 0.0, y: 1.0, color: Color::BLACK },
                ],
                vec![],
            )
            .is_err(),
            "no triangles"
        );
        assert!(
            GradientBrush::new(
                vec![
                    GradientVertex { x: 0.0, y: 0.0, color: Color::BLACK },
                    GradientVertex { x: 1.0, y: 0.0, color: Color::BLACK },
                    GradientVertex { x: 0.0, y: 1.0, color: Color::BLACK },
                ],
                vec![GradientTriangle { vertex1: 0, vertex2: 1, vertex3: 7 }],
            )
            .is_err(),
            "vertex out of range"
        );
        assert!(GradientBrush::vertical(&[GradientStop { offset: 0.0, color: Color::BLACK }]).is_err(), "one stop");
    }

    #[test]
    fn absolute_meshes_use_pixel_coordinates() {
        // Coordinates above 1 mean pixels (walk's rule): a quad
        // covering the top-left 4x4 of an 8x8 target.
        let brush = GradientBrush::new(
            vec![
                GradientVertex { x: 0.0, y: 0.0, color: Color::rgb(1, 2, 3) },
                GradientVertex { x: 4.0, y: 0.0, color: Color::rgb(1, 2, 3) },
                GradientVertex { x: 0.0, y: 4.0, color: Color::rgb(1, 2, 3) },
            ],
            vec![GradientTriangle { vertex1: 0, vertex2: 1, vertex3: 2 }],
        )
        .expect("brush");
        let image = brush.render(8, 8);
        assert_eq!(image.get_pixel(1, 1).0[..3], [1, 2, 3], "inside");
        assert_eq!(image.get_pixel(7, 7).0[3], 0, "outside stays transparent");
    }
}
