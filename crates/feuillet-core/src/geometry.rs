//! Page coordinate spaces.
//!
//! - **PDF space**: points, origin at the bottom left of the page's
//!   *unrotated* user space, as stored in the file. The command API uses it.
//! - **View space**: points, origin at the top left of the page *as
//!   displayed*: cropped to the CropBox and turned by /Rotate. Multiply by the
//!   zoom to get CSS pixels.

use pdfium_render::prelude::{PdfPage, PdfPageRenderRotation, PdfRect};
use serde::{Deserialize, Serialize};

/// An axis-aligned rectangle in PDF space.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
}

/// A point in PDF space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Rect {
    /// The same rectangle with left ≤ right and bottom ≤ top.
    pub fn normalized(self) -> Rect {
        Rect {
            left: self.left.min(self.right),
            bottom: self.bottom.min(self.top),
            right: self.left.max(self.right),
            top: self.bottom.max(self.top),
        }
    }

    /// The smallest rectangle holding every point; `None` when there are none.
    pub fn around(points: impl IntoIterator<Item = Point>) -> Option<Rect> {
        points.into_iter().fold(None, |acc: Option<Rect>, p| {
            Some(match acc {
                None => Rect { left: p.x, bottom: p.y, right: p.x, top: p.y },
                Some(r) => Rect {
                    left: r.left.min(p.x),
                    bottom: r.bottom.min(p.y),
                    right: r.right.max(p.x),
                    top: r.top.max(p.y),
                },
            })
        })
    }

    pub fn union(self, other: Rect) -> Rect {
        Rect {
            left: self.left.min(other.left),
            bottom: self.bottom.min(other.bottom),
            right: self.right.max(other.right),
            top: self.top.max(other.top),
        }
    }

    pub fn inflate(self, by: f32) -> Rect {
        Rect { left: self.left - by, bottom: self.bottom - by, right: self.right + by, top: self.top + by }
    }

    pub fn translate(self, dx: f32, dy: f32) -> Rect {
        Rect { left: self.left + dx, bottom: self.bottom + dy, right: self.right + dx, top: self.top + dy }
    }

    pub fn is_finite(&self) -> bool {
        [self.left, self.bottom, self.right, self.top].iter().all(|v| v.is_finite())
    }
}

impl Point {
    pub fn translate(self, dx: f32, dy: f32) -> Point {
        Point { x: self.x + dx, y: self.y + dy }
    }
}

impl From<PdfRect> for Rect {
    fn from(r: PdfRect) -> Self {
        Rect { left: r.left().value, bottom: r.bottom().value, right: r.right().value, top: r.top().value }
    }
}

/// An axis-aligned rectangle in view space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Everything needed to map between PDF space and view space for one page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PageGeometry {
    /// Displayed size in points, after rotation.
    pub width: f32,
    pub height: f32,
    /// Clockwise: 0, 90, 180 or 270.
    pub rotation: u16,
    /// The CropBox in PDF space: the visible part of the page.
    pub crop: Rect,
}

impl PageGeometry {
    pub(crate) fn of(page: &PdfPage<'_>) -> PageGeometry {
        let crop: Rect = page
            .boundaries()
            .crop()
            .or_else(|_| page.boundaries().media())
            .map(|b| b.bounds.into())
            .unwrap_or(Rect { left: 0.0, bottom: 0.0, right: page.width().value, top: page.height().value });
        let rotation = match page.rotation() {
            Ok(PdfPageRenderRotation::Degrees90) => 90,
            Ok(PdfPageRenderRotation::Degrees180) => 180,
            Ok(PdfPageRenderRotation::Degrees270) => 270,
            _ => 0,
        };
        Self::new(crop, rotation)
    }

    pub fn new(crop: Rect, rotation: u16) -> PageGeometry {
        let (w, h) = ((crop.right - crop.left).abs(), (crop.top - crop.bottom).abs());
        let (width, height) = if rotation % 180 == 90 { (h, w) } else { (w, h) };
        PageGeometry { width, height, rotation, crop }
    }

    /// Maps a point from PDF space to view space.
    pub fn to_view(&self, x: f32, y: f32) -> (f32, f32) {
        let c = &self.crop;
        let (u, v) = (x - c.left, c.top - y); // unrotated, top-left origin
        let (w, h) = (c.right - c.left, c.top - c.bottom);
        match self.rotation {
            90 => (h - v, u),
            180 => (w - u, h - v),
            270 => (v, w - u),
            _ => (u, v),
        }
    }

    /// Maps a point from view space back to PDF space.
    pub fn to_pdf(&self, vx: f32, vy: f32) -> (f32, f32) {
        let c = &self.crop;
        let (w, h) = (c.right - c.left, c.top - c.bottom);
        let (u, v) = match self.rotation {
            90 => (vy, h - vx),
            180 => (w - vx, h - vy),
            270 => (w - vy, vx),
            _ => (vx, vy),
        };
        (u + c.left, c.top - v)
    }

    pub fn rect_to_view(&self, r: &Rect) -> ViewRect {
        let (x1, y1) = self.to_view(r.left, r.bottom);
        let (x2, y2) = self.to_view(r.right, r.top);
        ViewRect { x: x1.min(x2), y: y1.min(y2), width: (x2 - x1).abs(), height: (y2 - y1).abs() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    #[test]
    fn view_space_for_each_rotation() {
        // A 200 × 100 crop box that does not start at the origin.
        let crop = Rect { left: 10.0, bottom: 20.0, right: 210.0, top: 120.0 };
        // PDF point near the crop box's top-left corner: 5 right, 2 down.
        let p = (15.0, 118.0);

        let g = PageGeometry::new(crop, 0);
        assert_eq!((g.width, g.height), (200.0, 100.0));
        assert!(close(g.to_view(p.0, p.1), (5.0, 2.0)));

        // Turned clockwise, the top-left corner moves to the top right.
        let g = PageGeometry::new(crop, 90);
        assert_eq!((g.width, g.height), (100.0, 200.0));
        assert!(close(g.to_view(p.0, p.1), (98.0, 5.0)));

        let g = PageGeometry::new(crop, 180);
        assert!(close(g.to_view(p.0, p.1), (195.0, 98.0)));

        let g = PageGeometry::new(crop, 270);
        assert!(close(g.to_view(p.0, p.1), (2.0, 195.0)));

        for rotation in [0, 90, 180, 270] {
            let g = PageGeometry::new(crop, rotation);
            let (vx, vy) = g.to_view(p.0, p.1);
            assert!(close(g.to_pdf(vx, vy), p), "round trip at {rotation}°");
        }
    }

    #[test]
    fn rects_normalise_after_rotation() {
        let g = PageGeometry::new(Rect { left: 0.0, bottom: 0.0, right: 100.0, top: 200.0 }, 90);
        let r = g.rect_to_view(&Rect { left: 10.0, bottom: 150.0, right: 30.0, top: 160.0 });
        // Displayed 200 wide: PDF y=150..160 (40..50 from the top) lands at x=150..160.
        assert_eq!(r, ViewRect { x: 150.0, y: 10.0, width: 10.0, height: 20.0 });
    }
}
