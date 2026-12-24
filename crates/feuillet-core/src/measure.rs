//! Measurements on drawings and plans: a distance, a perimeter or an area,
//! drawn on the page with its value and saved as an annotation (a stamp
//! whose appearance holds the line and the label, with the value in
//! /Contents so other readers show it as the comment).
//!
//! A [`Scale`] turns PDF points into real units. It comes from the page's
//! viewports (/VP with a /Measure dictionary, which CAD programs write), from
//! a length the user knows, or is the paper itself.

use serde::{Deserialize, Serialize};

use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::ffi::{Annot, Color, PageObject, RawPage};
use crate::geometry::{Point, Rect};
use crate::lowlevel;

/// Points per measurement.
pub const MAX_MEASURE_POINTS: usize = 1000;
/// Label text size, in points.
const LABEL_SIZE: f32 = 9.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MeasureMode {
    /// A straight line between two points.
    Distance,
    /// The length of a line through several points.
    Perimeter,
    /// The area inside a closed shape.
    Area,
}

/// Real units per PDF point, and what they are called: `{ factor:
/// 0.3527777, unit: "mm" }` is the paper at actual size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scale {
    pub factor: f64,
    pub unit: String,
}

impl Scale {
    pub(crate) fn check(&self) -> Result<()> {
        if !(self.factor.is_finite() && self.factor > 0.0 && self.factor < 1e9) {
            return Err(Error::InvalidRequest("the scale must be a positive number".into()));
        }
        let n = self.unit.trim().chars().count();
        if n == 0 || n > 12 || self.unit.chars().any(char::is_control) {
            return Err(Error::InvalidRequest("the unit is 1 to 12 characters".into()));
        }
        Ok(())
    }
}

/// A scale a page declares for part of itself (a viewport).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageScale {
    /// The part of the page it applies to, in PDF space.
    pub rect: Rect,
    pub scale: Scale,
    /// The ratio as written, such as "1 in = 10 ft", when the file has one.
    pub ratio: Option<String>,
    /// The viewport's name, when it has one.
    pub name: Option<String>,
}

/// The measured value of `points` in real units (squared for areas).
pub fn measure(mode: MeasureMode, points: &[Point], scale: &Scale) -> f64 {
    let f = scale.factor;
    let seg = |a: &Point, b: &Point| (f64::from(b.x - a.x)).hypot(f64::from(b.y - a.y));
    match mode {
        MeasureMode::Distance | MeasureMode::Perimeter => {
            points.windows(2).map(|w| seg(&w[0], &w[1])).sum::<f64>() * f
        }
        MeasureMode::Area => {
            // The shoelace formula, closing the shape.
            let n = points.len();
            let twice: f64 = (0..n)
                .map(|i| {
                    let (a, b) = (&points[i], &points[(i + 1) % n]);
                    f64::from(a.x) * f64::from(b.y) - f64::from(b.x) * f64::from(a.y)
                })
                .sum();
            twice.abs() / 2.0 * f * f
        }
    }
}

/// `value` with its unit, as the label shows it: three significant figures
/// at least, two decimals at most past 100.
pub fn format_measure(mode: MeasureMode, value: f64, unit: &str, comma: bool) -> String {
    let decimals = if value >= 100.0 {
        1
    } else if value >= 10.0 {
        2
    } else {
        3
    };
    let mut n = format!("{value:.decimals$}");
    if comma {
        n = n.replace('.', ",");
    }
    let unit = unit.trim();
    match mode {
        MeasureMode::Area => format!("{n} {unit}²"),
        _ => format!("{n} {unit}"),
    }
}

pub(crate) fn check_points(mode: MeasureMode, points: &[Point]) -> Result<()> {
    let least = match mode {
        MeasureMode::Distance => 2,
        MeasureMode::Perimeter => 2,
        MeasureMode::Area => 3,
    };
    if points.len() < least || points.len() > MAX_MEASURE_POINTS {
        return Err(Error::InvalidRequest(format!(
            "this measurement needs {least} to {MAX_MEASURE_POINTS} points"
        )));
    }
    if mode == MeasureMode::Distance && points.len() != 2 {
        return Err(Error::InvalidRequest("a distance has two ends".into()));
    }
    if !points.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
        return Err(Error::InvalidRequest("measurement points must be finite".into()));
    }
    Ok(())
}

/// Draws a measurement into stamp annotation `a`: the line or shape, ticks
/// at a distance's ends, and the label upright as the page is shown.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    raw: &RawPage<'_>,
    a: &Annot<'_>,
    mode: MeasureMode,
    points: &[Point],
    label: &str,
    color: Color,
    width: f32,
    rotation: u16,
) -> Result<()> {
    let b = raw.b;
    let (r, g, bl) = (color.r as u32, color.g as u32, color.b as u32);
    let mut extent: Vec<Point> = points.to_vec();
    // The box must be set before objects go in: PDFium sizes the
    // appearance to it as each is added.
    let mut objects = Vec::new();

    // The line, or the shape filled lightly.
    let path = PageObject::adopt(b, unsafe { b.FPDFPageObj_CreateNewPath(points[0].x, points[0].y) });
    for p in &points[1..] {
        unsafe { b.FPDFPath_LineTo(path.raw(), p.x, p.y) };
    }
    let area = mode == MeasureMode::Area;
    unsafe {
        if area {
            b.FPDFPath_Close(path.raw());
            b.FPDFPageObj_SetFillColor(path.raw(), r, g, bl, 40);
        }
        b.FPDFPageObj_SetStrokeColor(path.raw(), r, g, bl, 255);
        b.FPDFPageObj_SetStrokeWidth(path.raw(), width);
        b.FPDFPageObj_SetLineJoin(path.raw(), 1);
        b.FPDFPageObj_SetLineCap(path.raw(), 1);
        b.FPDFPath_SetDrawMode(path.raw(), if area { 1 } else { 0 }, 1);
    }
    objects.push(path);

    // Ticks across both ends of a distance.
    if mode == MeasureMode::Distance {
        let (p, q) = (points[0], points[1]);
        let len = (q.x - p.x).hypot(q.y - p.y).max(1e-3);
        let half = 4.0 + width * 1.5;
        let (nx, ny) = (-(q.y - p.y) / len * half, (q.x - p.x) / len * half);
        for end in [p, q] {
            let tick = PageObject::adopt(b, unsafe { b.FPDFPageObj_CreateNewPath(end.x - nx, end.y - ny) });
            unsafe {
                b.FPDFPath_LineTo(tick.raw(), end.x + nx, end.y + ny);
                b.FPDFPageObj_SetStrokeColor(tick.raw(), r, g, bl, 255);
                b.FPDFPageObj_SetStrokeWidth(tick.raw(), width);
                b.FPDFPath_SetDrawMode(tick.raw(), 0, 1);
            }
            extent.extend([Point { x: end.x - nx, y: end.y - ny }, Point { x: end.x + nx, y: end.y + ny }]);
            objects.push(tick);
        }
    }

    // The label, centred on its anchor, on a white card.
    let anchor = label_anchor(mode, points);
    // Helvetica Bold when the label is in WinAnsi; otherwise an installed
    // font that has its characters (a unit in Japanese, say).
    let text = match crate::fonts::pick(label)? {
        crate::fonts::FontChoice::Standard => raw.new_text("Helvetica-Bold", LABEL_SIZE, label, color)?,
        choice => raw.new_text_in(&raw.font(&choice)?, LABEL_SIZE, label, color)?,
    };
    let tw = text.bounds().map_or(LABEL_SIZE * label.len() as f32 * 0.55, |b| b.right - b.left);
    let (pad_x, pad_y) = (3.0, 2.0);
    let (w, h) = (tw + 2.0 * pad_x, LABEL_SIZE * 0.72 + 2.0 * pad_y);
    let theta = (rotation as f32).to_radians();
    let (cos, sin) = (theta.cos().round(), theta.sin().round());
    // Upright label space: origin at the anchor, y up; the card spans
    // (-w/2, -h/2) to (w/2, h/2).
    let place = |x: f32, y: f32| Point { x: anchor.x + x * cos - y * sin, y: anchor.y + x * sin + y * cos };
    let card = PageObject::adopt(b, unsafe { b.FPDFPageObj_CreateNewRect(-w / 2.0, -h / 2.0, w, h) });
    unsafe {
        b.FPDFPageObj_SetFillColor(card.raw(), 255, 255, 255, 225);
        b.FPDFPageObj_SetStrokeColor(card.raw(), r, g, bl, 255);
        b.FPDFPageObj_SetStrokeWidth(card.raw(), 0.6);
        b.FPDFPath_SetDrawMode(card.raw(), 1, 1);
    }
    card.transform([cos, sin, -sin, cos, anchor.x, anchor.y]);
    objects.push(card);
    let base = place(-w / 2.0 + pad_x, -h / 2.0 + pad_y);
    text.transform([cos, sin, -sin, cos, base.x, base.y]);
    objects.push(text);
    extent.extend([
        place(-w / 2.0, -h / 2.0),
        place(w / 2.0, -h / 2.0),
        place(-w / 2.0, h / 2.0),
        place(w / 2.0, h / 2.0),
    ]);

    let pad = width / 2.0 + 1.0;
    let rect = Rect::around(extent).expect("points");
    a.set_rect(Rect {
        left: rect.left - pad,
        bottom: rect.bottom - pad,
        right: rect.right + pad,
        top: rect.top + pad,
    })?;
    for obj in objects {
        a.append_object(obj)?;
    }
    Ok(())
}

/// Where the label goes: a line's middle, the middle of a path's longest
/// segment, or a shape's centre.
fn label_anchor(mode: MeasureMode, points: &[Point]) -> Point {
    let mid = |a: Point, b: Point| Point { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 };
    match mode {
        MeasureMode::Distance => mid(points[0], points[1]),
        MeasureMode::Perimeter => {
            let w = points
                .windows(2)
                .max_by(|a, b| {
                    let l = |w: &[Point]| (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
                    l(a).total_cmp(&l(b))
                })
                .expect("two points");
            mid(w[0], w[1])
        }
        MeasureMode::Area => {
            // The centroid; the average of the corners when the shape has no area.
            let n = points.len();
            let (mut a2, mut cx, mut cy) = (0.0f64, 0.0f64, 0.0f64);
            for i in 0..n {
                let (p, q) = (points[i], points[(i + 1) % n]);
                let cross = f64::from(p.x) * f64::from(q.y) - f64::from(q.x) * f64::from(p.y);
                a2 += cross;
                cx += (f64::from(p.x) + f64::from(q.x)) * cross;
                cy += (f64::from(p.y) + f64::from(q.y)) * cross;
            }
            if a2.abs() < 1e-6 {
                let (sx, sy) = points.iter().fold((0.0, 0.0), |(x, y), p| (x + p.x, y + p.y));
                return Point { x: sx / n as f32, y: sy / n as f32 };
            }
            Point { x: (cx / (3.0 * a2)) as f32, y: (cy / (3.0 * a2)) as f32 }
        }
    }
}

impl Engine {
    /// The scales page `page` declares for its viewports (CAD drawings and
    /// maps often have them), largest viewport first. Empty when it has none.
    pub fn page_scales(&self, doc: DocId, page: u32) -> Result<Vec<PageScale>> {
        self.call(move |ws| {
            let d = ws.doc(doc)?;
            let count = d.pdf.pages().len() as u32;
            if page >= count {
                return Err(Error::PageOutOfRange { page, count });
            }
            let bytes = d.pdf.save_to_bytes()?;
            let low = lowlevel::load(&bytes, d.password.as_deref())?;
            let id = lowlevel::page_id(&low, page)?;
            Ok(viewport_scales(&low, id))
        })
    }
}

fn viewport_scales(doc: &lopdf::Document, page: lopdf::ObjectId) -> Vec<PageScale> {
    use lopdf::Object;
    let num = |o: &Object| match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(f64::from(*r)),
        _ => None,
    };
    let text = |o: Option<&Object>| match o {
        Some(o @ Object::String(s, _)) => {
            Some(lopdf::decode_text_string(o).unwrap_or_else(|_| String::from_utf8_lossy(s).into_owned()))
        }
        _ => None,
    };
    let dict = |o: &Object| lowlevel::deref_dict(doc, o);
    let Ok(page) = doc.get_dictionary(page) else { return Vec::new() };
    let vps = match page.get(b"VP") {
        Ok(Object::Array(a)) => a.clone(),
        Ok(Object::Reference(id)) => match doc.get_object(*id) {
            Ok(Object::Array(a)) => a.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let mut out: Vec<PageScale> = vps
        .iter()
        .filter_map(|vp| {
            let vp = dict(vp)?;
            let bbox: Vec<f64> = match vp.get(b"BBox").ok()? {
                Object::Array(a) => a.iter().filter_map(num).collect(),
                _ => return None,
            };
            let [x1, y1, x2, y2] = bbox[..] else { return None };
            let measure = dict(vp.get(b"Measure").ok()?)?;
            // Only rectilinear measures (/Subtype /RL, the default).
            if measure.get(b"Subtype").ok().and_then(|s| s.as_name().ok()).is_some_and(|s| s != b"RL") {
                return None;
            }
            let x = match measure.get(b"X").ok()? {
                Object::Array(a) => dict(a.first()?)?,
                other => match doc.dereference(other).ok()?.1 {
                    Object::Array(a) => dict(a.first()?)?,
                    _ => return None,
                },
            };
            let factor = num(x.get(b"C").ok()?)?;
            let unit = text(x.get(b"U").ok())?;
            let scale = Scale { factor, unit: unit.trim().to_string() };
            scale.check().ok()?;
            Some(PageScale {
                rect: Rect {
                    left: x1.min(x2) as f32,
                    bottom: y1.min(y2) as f32,
                    right: x1.max(x2) as f32,
                    top: y1.max(y2) as f32,
                },
                scale,
                ratio: text(measure.get(b"R").ok()).filter(|r| !r.trim().is_empty()),
                name: text(vp.get(b"Name").ok()).filter(|n| !n.trim().is_empty()),
            })
        })
        .collect();
    let area = |r: &Rect| (r.right - r.left) * (r.top - r.bottom);
    out.sort_by(|a, b| area(&b.rect).total_cmp(&area(&a.rect)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(v: &[(f32, f32)]) -> Vec<Point> {
        v.iter().map(|&(x, y)| Point { x, y }).collect()
    }

    #[test]
    fn measures_and_formats() {
        let paper = Scale { factor: 25.4 / 72.0, unit: "mm".into() };
        let d = measure(MeasureMode::Distance, &pts(&[(0.0, 0.0), (72.0, 0.0)]), &paper);
        assert!((d - 25.4).abs() < 1e-9);
        let feet = Scale { factor: 0.5, unit: "ft".into() };
        let p = measure(MeasureMode::Perimeter, &pts(&[(0.0, 0.0), (30.0, 40.0), (30.0, 0.0)]), &feet);
        assert!((p - 45.0).abs() < 1e-9, "{p}");
        let a =
            measure(MeasureMode::Area, &pts(&[(0.0, 0.0), (100.0, 0.0), (100.0, 50.0), (0.0, 50.0)]), &feet);
        assert!((a - 1250.0).abs() < 1e-9, "{a}");
        assert_eq!(format_measure(MeasureMode::Distance, 25.4, "mm", false), "25.40 mm");
        assert_eq!(format_measure(MeasureMode::Area, 1250.0, "ft", true), "1250,0 ft²");
        assert_eq!(format_measure(MeasureMode::Perimeter, 3.45678, "m", false), "3.457 m");
        assert!(check_points(MeasureMode::Distance, &pts(&[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)])).is_err());
        assert!(check_points(MeasureMode::Area, &pts(&[(0.0, 0.0), (1.0, 1.0)])).is_err());
        assert!(Scale { factor: 0.0, unit: "m".into() }.check().is_err());
        assert!(Scale { factor: 1.0, unit: " ".into() }.check().is_err());
    }

    #[test]
    fn label_sits_inside_shapes() {
        let c = label_anchor(MeasureMode::Area, &pts(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]));
        assert!((c.x - 5.0).abs() < 1e-4 && (c.y - 5.0).abs() < 1e-4);
        let m = label_anchor(MeasureMode::Perimeter, &pts(&[(0.0, 0.0), (2.0, 0.0), (2.0, 20.0)]));
        assert_eq!((m.x, m.y), (2.0, 10.0));
    }
}
