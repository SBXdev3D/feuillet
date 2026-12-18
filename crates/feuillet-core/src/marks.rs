//! Page numbers, headers and footers, and watermarks: text added to every
//! chosen page as part of its content, so it prints and survives flattening.
//!
//! Each object Feuillet adds is marked as an `/Artifact` (so screen readers
//! skip it) with a `FeuilletMark` key. Applying marks again replaces the old
//! ones instead of stacking them, and [`Engine::remove_page_marks`] takes
//! them off.

use std::ffi::c_ulong;

use pdfium_render::raw::*;
use serde::{Deserialize, Serialize};

use crate::annotate::check_text;
use crate::content;
use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::ffi::{Color, RawPage, TextObject};
use crate::geometry::PageGeometry;
use crate::history::Edited;

const KEY: &str = "FeuilletMark";

/// Text at the left, centre and right of a band; empty for none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Band {
    pub left: String,
    pub center: String,
    pub right: String,
}

impl Band {
    fn is_empty(&self) -> bool {
        [&self.left, &self.center, &self.right].iter().all(|s| s.trim().is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watermark {
    pub text: String,
    pub size: f32,
    pub color: Color,
    /// 0 (invisible) to 1 (solid).
    pub opacity: f32,
    /// Degrees, counter-clockwise as the page is shown.
    pub angle: f32,
    /// Drawn under the page's content rather than over it.
    pub behind: bool,
}

/// What to add. In band text, `{page}` becomes the page number and `{pages}`
/// the page count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PageMarks {
    pub header: Band,
    pub footer: Band,
    /// Header and footer text size, in points.
    pub size: f32,
    pub color: Color,
    /// Distance from the page edges, in points.
    pub margin: f32,
    /// The number `{page}` shows on the first chosen page.
    pub first_number: u32,
    pub watermark: Option<Watermark>,
    /// Zero-based pages to mark; empty for all.
    pub pages: Vec<u32>,
}

impl Default for PageMarks {
    fn default() -> Self {
        PageMarks {
            header: Band::default(),
            footer: Band::default(),
            size: 10.0,
            color: Color { r: 0, g: 0, b: 0 },
            margin: 28.0,
            first_number: 1,
            watermark: None,
            pages: Vec::new(),
        }
    }
}

impl Engine {
    /// Adds headers, footers and a watermark to the chosen pages, replacing
    /// any Feuillet added before, as one undo step. Returns how many pages
    /// were marked.
    pub fn add_page_marks(&self, doc: DocId, marks: PageMarks) -> Result<Edited<u32>> {
        for t in [&marks.header, &marks.footer].iter().flat_map(|b| [&b.left, &b.center, &b.right]) {
            check_text(t)?;
        }
        if !(4.0..=200.0).contains(&marks.size) || !(0.0..=300.0).contains(&marks.margin) {
            return Err(Error::InvalidRequest("text size must be 4 to 200 points, margins 0 to 300".into()));
        }
        if let Some(w) = &marks.watermark {
            check_text(&w.text)?;
            if !(4.0..=400.0).contains(&w.size) || !(0.0..=1.0).contains(&w.opacity) || !w.angle.is_finite() {
                return Err(Error::InvalidRequest(
                    "watermark size must be 4 to 400 points, opacity 0 to 1".into(),
                ));
            }
        }
        let watermark = marks.watermark.as_ref().filter(|w| !w.text.trim().is_empty());
        if marks.header.is_empty() && marks.footer.is_empty() && watermark.is_none() {
            return Err(Error::InvalidRequest("nothing to add".into()));
        }
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let count = d.pdf.pages().len() as u32;
                let pages: Vec<u32> =
                    if marks.pages.is_empty() { (0..count).collect() } else { marks.pages.clone() };
                if let Some(&p) = pages.iter().find(|&&p| p >= count) {
                    return Err(Error::PageOutOfRange { page: p, count });
                }
                content::change_pages(d, pdfium, &pages, |page, p, raw| {
                    remove_marks(raw)?;
                    let n = marks.first_number as usize + pages.iter().position(|&x| x == page).unwrap_or(0);
                    mark_page(raw, &PageGeometry::of(p), &marks, n, count)
                })?;
                Ok((pages.len() as u32, Some(pages)))
            })
        })
    }

    /// Removes the headers, footers and watermarks Feuillet added, from every
    /// page. Returns how many objects went.
    pub fn remove_page_marks(&self, doc: DocId) -> Result<Edited<u32>> {
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                // Only pages that have some, so others keep their content as is.
                let count = d.pdf.pages().len() as u32;
                let mut pages = Vec::new();
                for page in 0..count {
                    if crate::annotate::with_raw_page(d, page, |_, raw| Ok(ours(&raw).next().is_some()))? {
                        pages.push(page);
                    }
                }
                let removed: u32 =
                    content::change_pages(d, pdfium, &pages, |_, _, raw| remove_marks(raw))?.iter().sum();
                Ok((removed, Some(pages)))
            })
        })
    }
}

/// The objects on the page Feuillet added as marks.
fn ours<'r>(raw: &'r RawPage<'_>) -> impl Iterator<Item = FPDF_PAGEOBJECT> + 'r {
    let b = raw.b;
    let n = unsafe { b.FPDFPage_CountObjects(raw.page) }.max(0);
    (0..n).map(move |i| unsafe { b.FPDFPage_GetObject(raw.page, i) }).filter(move |&obj| {
        !obj.is_null()
            && (0..unsafe { b.FPDFPageObj_CountMarks(obj) }.max(0)).any(|m| {
                let mark = unsafe { b.FPDFPageObj_GetMark(obj, m as c_ulong) };
                let mut len: c_ulong = 0;
                !mark.is_null()
                    && unsafe {
                        b.FPDFPageObjMark_GetParamStringValue(mark, KEY, std::ptr::null_mut(), 0, &mut len)
                    } != 0
            })
    })
}

fn remove_marks(raw: &RawPage<'_>) -> Result<u32> {
    let found: Vec<FPDF_PAGEOBJECT> = ours(raw).collect();
    for &obj in &found {
        content::remove(raw, obj)?;
    }
    Ok(found.len() as u32)
}

fn mark_page(
    raw: &RawPage<'_>,
    g: &PageGeometry,
    marks: &PageMarks,
    number: usize,
    count: u32,
) -> Result<()> {
    let fill = |s: &str| s.replace("{page}", &number.to_string()).replace("{pages}", &count.to_string());
    let (w, h) = (g.width, g.height);
    let m = marks.margin;
    let bands = [(&marks.header, "Header", m + marks.size * 0.8), (&marks.footer, "Footer", h - m)];
    for (band, kind, baseline) in bands {
        for (text, align) in [(&band.left, 0), (&band.center, 1), (&band.right, 2)] {
            let text = fill(text.trim());
            if text.is_empty() {
                continue;
            }
            let obj = make(raw, &text, marks.size, marks.color, 255)?;
            let width = obj.bounds().map_or(0.0, |b| b.right - b.left);
            let x = match align {
                0 => m,
                1 => (w - width) / 2.0,
                _ => w - m - width,
            };
            place(&obj, g, x, baseline, 0.0, (0.0, 0.0));
            tag(raw, &obj, kind)?;
            raw.insert(obj, None)?;
        }
    }
    if let Some(wm) = marks.watermark.as_ref().filter(|w| !w.text.trim().is_empty()) {
        let alpha = (wm.opacity * 255.0).round() as u32;
        let obj = make(raw, &fill(wm.text.trim()), wm.size, wm.color, alpha)?;
        let width = obj.bounds().map_or(0.0, |b| b.right - b.left);
        // Centred on the page: the middle of the text, half a cap height up.
        place(&obj, g, w / 2.0, h / 2.0, wm.angle, (width / 2.0, wm.size * 0.35));
        tag(raw, &obj, "Watermark")?;
        raw.insert(obj, wm.behind.then_some(0))?;
    }
    Ok(())
}

fn make<'a>(raw: &RawPage<'a>, text: &str, size: f32, color: Color, alpha: u32) -> Result<TextObject<'a>> {
    let font = raw.font(&crate::fonts::pick(text)?)?;
    let obj = raw.new_text_in(&font, size, text, color)?;
    unsafe {
        raw.b.FPDFPageObj_SetFillColor(obj.raw(), color.r as u32, color.g as u32, color.b as u32, alpha)
    };
    Ok(obj)
}

/// Moves a fresh text object so that its point `anchor` (in its own upright
/// coordinates) lands at `(vx, vy)` as the page is shown, turned `angle`
/// degrees counter-clockwise, reading upright on a rotated page.
fn place(obj: &TextObject<'_>, g: &PageGeometry, vx: f32, vy: f32, angle: f32, anchor: (f32, f32)) {
    let theta = (g.rotation as f32 + angle).to_radians();
    let (cos, sin) = (theta.cos(), theta.sin());
    let (px, py) = g.to_pdf(vx, vy);
    let (ax, ay) = anchor;
    let e = px - (ax * cos - ay * sin);
    let f = py - (ax * sin + ay * cos);
    obj.transform([cos, sin, -sin, cos, e, f]);
}

fn tag(raw: &RawPage<'_>, obj: &TextObject<'_>, kind: &str) -> Result<()> {
    let b = raw.b;
    let mark = unsafe { b.FPDFPageObj_AddMark(obj.raw(), "Artifact") };
    let ok = !mark.is_null()
        && unsafe { b.FPDFPageObjMark_SetStringParam(raw.doc, obj.raw(), mark, "Subtype", kind) } != 0
        && unsafe { b.FPDFPageObjMark_SetStringParam(raw.doc, obj.raw(), mark, KEY, "1") } != 0;
    if !ok {
        return Err(Error::Pdfium("could not mark the added text".into()));
    }
    Ok(())
}
