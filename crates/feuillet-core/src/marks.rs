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

/// A Bates number: `prefix`, a counter padded with zeros to `digits`, then
/// `suffix`, as in ABC000123. The counter starts at `start` on the first
/// page marked and goes up by one per page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Bates {
    pub prefix: String,
    pub suffix: String,
    pub digits: u8,
    pub start: u64,
}

impl Default for Bates {
    fn default() -> Self {
        Bates { prefix: String::new(), suffix: String::new(), digits: 6, start: 1 }
    }
}

impl Bates {
    /// The Bates number of the `index`-th page marked (from 0).
    pub fn label(&self, index: u64) -> String {
        format!("{}{:0width$}{}", self.prefix, self.start + index, self.suffix, width = self.digits as usize)
    }

    fn check(&self) -> Result<()> {
        if !(1..=12).contains(&self.digits) {
            return Err(Error::InvalidRequest("Bates numbers have 1 to 12 digits".into()));
        }
        if self.prefix.chars().count() > 40 || self.suffix.chars().count() > 40 {
            return Err(Error::InvalidRequest(
                "the Bates prefix and suffix are at most 40 characters".into(),
            ));
        }
        check_text(&self.prefix)?;
        check_text(&self.suffix)?;
        if self.start > 999_999_999_999 {
            return Err(Error::InvalidRequest("the Bates number is too large".into()));
        }
        Ok(())
    }
}

/// What to add. In band text, `{page}` becomes the page number, `{pages}`
/// the page count and `{bates}` the Bates number.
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
    /// What `{bates}` shows.
    pub bates: Option<Bates>,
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
            bates: None,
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
        let bands = [&marks.header, &marks.footer];
        if bands.iter().flat_map(|b| [&b.left, &b.center, &b.right]).any(|t| t.contains("{bates}")) {
            marks
                .bates
                .as_ref()
                .ok_or_else(|| Error::InvalidRequest("{bates} needs a Bates number".into()))?
                .check()?;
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
                    let index = pages.iter().position(|&x| x == page).unwrap_or(0);
                    let n = marks.first_number as usize + index;
                    let bates = marks.bates.as_ref().map(|b| b.label(index as u64)).unwrap_or_default();
                    mark_page(raw, &PageGeometry::of(p), &marks, n, count, &bates)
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
    bates: &str,
) -> Result<()> {
    let fill = |s: &str| {
        s.replace("{page}", &number.to_string())
            .replace("{pages}", &count.to_string())
            .replace("{bates}", bates)
    };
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

/// One file to Bates-number: read from `input` (with `password` if it has
/// one), written to `output`, which must not exist yet.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BatesJob {
    pub input: std::path::PathBuf,
    pub output: std::path::PathBuf,
    pub password: Option<String>,
}

/// The numbers one file got.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BatesDone {
    pub output: String,
    pub first: String,
    pub last: String,
    pub pages: u32,
}

impl Engine {
    /// Numbers `jobs` in order (`{file}` in the bands becomes each file's
    /// name), the counter running on from one file to the
    /// next, with `marks` on every page (its `bates` gives the first number).
    /// `progress` is called before each file. Files written before a
    /// failure stay; the error names the file that failed.
    pub fn bates_files(
        &self,
        jobs: Vec<BatesJob>,
        marks: PageMarks,
        progress: impl Fn(usize),
    ) -> Result<Vec<BatesDone>> {
        let mut bates =
            marks.bates.clone().ok_or_else(|| Error::InvalidRequest("no Bates number given".into()))?;
        bates.check()?;
        if jobs.is_empty() {
            return Err(Error::InvalidRequest("no files to number".into()));
        }
        let mut done = Vec::with_capacity(jobs.len());
        for (i, job) in jobs.into_iter().enumerate() {
            progress(i);
            let name = job.input.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let named = |e: Error| match e {
                Error::InvalidRequest(m) => Error::InvalidRequest(format!("{name}: {m}")),
                other => other,
            };
            if job.output.exists() {
                return Err(Error::InvalidRequest(format!("{} already exists", job.output.display())));
            }
            let info = self.open(&job.input, job.password.clone()).map_err(named)?;
            let result = (|| {
                let mut m = marks.clone();
                m.pages = Vec::new();
                // {file} is each file's own name.
                let stem =
                    job.input.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                for band in [&mut m.header, &mut m.footer] {
                    for t in [&mut band.left, &mut band.center, &mut band.right] {
                        *t = t.replace("{file}", &stem);
                    }
                }
                m.bates = Some(bates.clone());
                self.add_page_marks(info.id, m)?;
                self.save_as(info.id, &job.output)?;
                Ok(())
            })();
            let _ = self.close(info.id);
            result.map_err(named)?;
            let pages = info.page_count;
            done.push(BatesDone {
                output: job.output.display().to_string(),
                first: bates.label(0),
                last: bates.label(u64::from(pages.max(1)) - 1),
                pages,
            });
            bates.start += u64::from(pages);
        }
        Ok(done)
    }
}
