//! Redaction across a document: finding what to redact (words, emails, phone
//! numbers, card and account numbers), redacting many areas as one step, and
//! turning a page into an image when its content cannot be removed.

use std::collections::BTreeMap;
use std::ffi::c_int;

use pdfium_render::raw::*;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::annotate::with_raw_page;
use crate::content::{self, RedactReport, TextPage, intersects};
use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::ffi::{PageObject, RawPage};
use crate::geometry::{PageGeometry, Rect};
use crate::history::Edited;
use crate::lowlevel;

/// Stop after this many findings; the UI says there are more.
pub const MAX_FINDINGS: usize = 2000;

/// Resolution of a page turned into an image.
const IMAGE_DPI: f32 = 200.0;

/// What to look for.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Sought {
    #[serde(rename_all = "camelCase")]
    Text {
        query: String,
        #[serde(default)]
        match_case: bool,
        #[serde(default)]
        whole_word: bool,
    },
    Emails,
    Phones,
    /// Payment card numbers that pass the Luhn check.
    CardNumbers,
    /// IBANs that pass their check digits.
    Ibans,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub page: u32,
    /// The text found, as on the page.
    pub text: String,
    /// What it was found as: "text", "email", "phone", "card" or "iban".
    pub kind: &'static str,
    /// One rectangle per line it covers.
    pub rects: Vec<Rect>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Findings {
    /// In page order, then reading order.
    pub findings: Vec<Finding>,
    /// Geometry of every page with a finding.
    pub pages: BTreeMap<u32, PageGeometry>,
    /// True when the search stopped at [`MAX_FINDINGS`].
    pub truncated: bool,
}

/// Areas to redact on one page.
#[derive(Debug, Clone, Deserialize)]
pub struct PageAreas {
    pub page: u32,
    pub rects: Vec<Rect>,
}

impl Engine {
    /// Finds text to redact. Each finding covers one match. Where two kinds
    /// find the same characters, the more specific one keeps them: typed
    /// text, then emails, IBANs, card numbers and phone numbers.
    pub fn find_for_redaction(&self, doc: DocId, sought: Vec<Sought>) -> Result<Findings> {
        let mut patterns = sought.iter().map(pattern).collect::<Result<Vec<_>>>()?;
        let rank = |k: &str| ["text", "email", "iban", "card", "phone"].iter().position(|x| *x == k);
        patterns.sort_by_key(|p| rank(p.kind));
        let count = self.call(move |ws| Ok(ws.doc(doc)?.pdf.pages().len() as u32))?;
        let mut out = Findings { findings: Vec::new(), pages: BTreeMap::new(), truncated: false };
        for page in 0..count {
            let patterns = patterns.clone();
            let (geometry, found) = self.call(move |ws| {
                with_raw_page(ws.doc(doc)?, page, |p, raw| {
                    Ok((PageGeometry::of(p), find_on_page(&raw, &patterns)))
                })
            })?;
            if found.is_empty() {
                continue;
            }
            out.pages.insert(page, geometry);
            for (kind, text, rects) in found {
                if out.findings.len() == MAX_FINDINGS {
                    out.truncated = true;
                    return Ok(out);
                }
                out.findings.push(Finding { page, text, kind, rects });
            }
        }
        Ok(out)
    }

    /// Redacts every area as one undo step, like [`Engine::redact`] does for one.
    pub fn redact_areas(&self, doc: DocId, areas: Vec<PageAreas>) -> Result<Edited<RedactReport>> {
        let mut by_page: BTreeMap<u32, Vec<Rect>> = BTreeMap::new();
        for a in areas {
            for r in a.rects {
                by_page.entry(a.page).or_default().push(content::check_area(r)?);
            }
        }
        if by_page.is_empty() {
            return Err(Error::InvalidRequest("nothing to redact".into()));
        }
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                // Text drawn by form XObjects: copy those forms into their
                // pages first, all in one rewrite.
                let mut nested = Vec::new();
                for (&page, rects) in &by_page {
                    if with_raw_page(d, page, |_, raw| {
                        Ok(rects.iter().any(|&r| content::nested_hits(&raw, r)))
                    })? {
                        nested.push(page);
                    }
                }
                if !nested.is_empty() {
                    lowlevel::apply(d, pdfium, |l| {
                        for &page in &nested {
                            lowlevel::inline_text_forms(l, page)?;
                        }
                        Ok(())
                    })?;
                }
                let mut report = RedactReport::default();
                for (&page, rects) in &by_page {
                    with_raw_page(d, page, |_, raw| {
                        raw.normalize_colors();
                        for &r in rects {
                            report.add(&content::redact(&raw, r)?);
                        }
                        raw.generate_content()
                    })?;
                }
                report.fields += lowlevel::apply(d, pdfium, |l| {
                    let mut n = 0;
                    for (&page, rects) in &by_page {
                        for &r in rects {
                            n += lowlevel::remove_fields(l, page, r)?;
                        }
                    }
                    Ok(n)
                })?;
                for (&page, rects) in &by_page {
                    verify(d, page, rects)?;
                }
                Ok((report, Some(by_page.keys().copied().collect())))
            })
        })
    }

    /// Turns `page` into an image with black boxes over `rects`: for content
    /// that cannot be removed object by object, such as text inside pictures
    /// or drawings that reach outside the area. The page's text is no longer
    /// selectable or searchable afterwards. Annotations and form fields over
    /// the areas are removed; others stay.
    pub fn redact_as_image(&self, doc: DocId, page: u32, rects: Vec<Rect>) -> Result<Edited<RedactReport>> {
        let rects = rects.into_iter().map(content::check_area).collect::<Result<Vec<_>>>()?;
        if rects.is_empty() {
            return Err(Error::InvalidRequest("nothing to redact".into()));
        }
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let mut report = with_raw_page(d, page, |_, raw| {
                    let mut report =
                        RedactReport { annotations: remove_annots_over(&raw, &rects)?, ..Default::default() };
                    report.objects = flatten_to_image(&raw, &rects)?;
                    report.characters = 0;
                    raw.generate_content()?;
                    Ok(report)
                })?;
                report.fields = lowlevel::apply(d, pdfium, |l| {
                    let mut n = 0;
                    for &r in &rects {
                        n += lowlevel::remove_fields(l, page, r)?;
                    }
                    Ok(n)
                })?;
                verify(d, page, &rects)?;
                Ok((report, Some(vec![page])))
            })
        })
    }
}

/// Fails if any character or form field is still in one of `rects`.
fn verify(d: &crate::engine::OpenDocument<'_>, page: u32, rects: &[Rect]) -> Result<()> {
    let (left, widgets) = with_raw_page(d, page, |_, raw| {
        Ok(rects
            .iter()
            .fold((0, 0), |(c, w), &r| (c + content::chars_in(&raw, r), w + content::widgets_over(&raw, r))))
    })?;
    if left > 0 {
        return Err(Error::Unremovable(format!(
            "{left} characters under the box are drawn in a way Feuillet cannot remove; nothing was redacted"
        )));
    }
    if widgets > 0 {
        return Err(Error::Unremovable(
            "a form field under the box could not be removed; nothing was redacted".into(),
        ));
    }
    Ok(())
}

// ---- Finding ------------------------------------------------------------------

#[derive(Clone)]
struct Pattern {
    kind: &'static str,
    regex: Regex,
    check: fn(&str) -> bool,
}

fn pattern(s: &Sought) -> Result<Pattern> {
    let any = |_: &str| true;
    let (kind, source, check): (&'static str, String, fn(&str) -> bool) = match s {
        Sought::Text { query, match_case, whole_word } => {
            let q = query.trim();
            if q.is_empty() {
                return Err(Error::InvalidRequest("type something to find".into()));
            }
            let mut p = regex::escape(q).replace(r"\ ", r"\s+").replace(' ', r"\s+");
            if *whole_word {
                p = format!(r"\b{p}\b");
            }
            if !match_case {
                p = format!("(?i){p}");
            }
            ("text", p, any)
        }
        Sought::Emails => {
            ("email", r"(?i)[a-z0-9._%+\-]+@[a-z0-9\-]+(?:\.[a-z0-9\-]+)*\.[a-z]{2,}".into(), any)
        }
        Sought::Phones => ("phone", r"\+?\(?\d[\d \u{a0}().\-/]{6,}\d".into(), phone_like),
        Sought::CardNumbers => ("card", r"\b\d(?:[ \-]?\d){12,18}\b".into(), luhn),
        Sought::Ibans => ("iban", r"\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]){11,30}\b".into(), iban_valid),
    };
    let regex = Regex::new(&source).map_err(|e| Error::InvalidRequest(format!("bad pattern: {e}")))?;
    Ok(Pattern { kind, regex, check })
}

fn digits(s: &str) -> Vec<u32> {
    s.chars().filter_map(|c| c.to_digit(10)).collect()
}

/// 9 to 15 digits, as phone numbers have; shorter runs are usually amounts or dates.
fn phone_like(s: &str) -> bool {
    (9..=15).contains(&digits(s).len())
}

fn luhn(s: &str) -> bool {
    let d = digits(s);
    if !(13..=19).contains(&d.len()) {
        return false;
    }
    let sum: u32 = d
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &x)| if i % 2 == 1 { if x * 2 > 9 { x * 2 - 9 } else { x * 2 } } else { x })
        .sum();
    sum % 10 == 0
}

fn iban_valid(s: &str) -> bool {
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !(15..=34).contains(&compact.len()) {
        return false;
    }
    let (head, tail) = compact.split_at(4);
    let mut rem: u64 = 0;
    for c in tail.chars().chain(head.chars()) {
        let v = match c.to_digit(36) {
            Some(v) => v as u64,
            None => return false,
        };
        rem = if v >= 10 { (rem * 100 + v) % 97 } else { (rem * 10 + v) % 97 };
    }
    rem == 1
}

/// Matches on one page: kind, text, and one rect per line.
fn find_on_page(raw: &RawPage<'_>, patterns: &[Pattern]) -> Vec<(&'static str, String, Vec<Rect>)> {
    let b = raw.b;
    let tp = TextPage::load(raw);
    if tp.h.is_null() {
        return Vec::new();
    }
    let n = unsafe { b.FPDFText_CountChars(tp.h) }.max(0);
    // The page's text, and for each char of it the PDFium character index.
    let mut text = String::new();
    let mut index_at: Vec<(usize, c_int)> = Vec::new(); // (byte offset, char index)
    for i in 0..n {
        let c = char::from_u32(unsafe { b.FPDFText_GetUnicode(tp.h, i) }).unwrap_or('\u{fffd}');
        index_at.push((text.len(), i));
        text.push(if c == '\0' { ' ' } else { c });
    }
    let char_of = |byte: usize| index_at.partition_point(|&(at, _)| at < byte);

    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut out: Vec<(usize, &'static str, String, Vec<Rect>)> = Vec::new();
    for p in patterns {
        for m in p.regex.find_iter(&text) {
            if !(p.check)(m.as_str()) {
                continue;
            }
            let (start, end) = (char_of(m.start()), char_of(m.end()));
            if end <= start || taken.iter().any(|&(s, e)| start < e && s < end) {
                continue;
            }
            taken.push((start, end));
            let first = index_at[start].1;
            let count = (end - start) as c_int;
            let rects_n = unsafe { b.FPDFText_CountRects(tp.h, first, count) }.max(0);
            let rects: Vec<Rect> = (0..rects_n)
                .filter_map(|r| {
                    let (mut l, mut t, mut rt, mut bo) = (0.0, 0.0, 0.0, 0.0);
                    (unsafe { b.FPDFText_GetRect(tp.h, r, &mut l, &mut t, &mut rt, &mut bo) } != 0).then(
                        || {
                            Rect { left: l as f32, bottom: bo as f32, right: rt as f32, top: t as f32 }
                                .normalized()
                        },
                    )
                })
                .filter(|r| r.right - r.left > 0.1 && r.top - r.bottom > 0.1)
                .collect();
            if !rects.is_empty() {
                out.push((start, p.kind, m.as_str().split_whitespace().collect::<Vec<_>>().join(" "), rects));
            }
        }
    }
    out.sort_by_key(|f| f.0);
    out.into_iter().map(|(_, k, t, r)| (k, t, r)).collect()
}

// ---- Turning a page into an image ---------------------------------------------

/// Annotations (other than form fields) over any of `rects`.
fn remove_annots_over(raw: &RawPage<'_>, rects: &[Rect]) -> Result<u32> {
    let mut removed = 0;
    let mut a = raw.annot_count();
    while a > 0 {
        a -= 1;
        let Ok(annot) = raw.annot(a) else { continue };
        let widget = matches!(annot.subtype(), FPDF_ANNOT_WIDGET | FPDF_ANNOT_XFAWIDGET);
        let over = annot.rect().is_some_and(|r| rects.iter().any(|x| intersects(x, &r.normalized())));
        drop(annot);
        if over && !widget {
            raw.remove_annot(a)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Renders the page's content (not its annotations) to an image with black
/// boxes over `rects`, and makes that image the page's only content. Returns
/// how many objects were replaced.
fn flatten_to_image(raw: &RawPage<'_>, rects: &[Rect]) -> Result<u32> {
    let b = raw.b;
    let mut bx = FS_RECTF { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };
    if unsafe { b.FPDF_GetPageBoundingBox(raw.page, &mut bx) } == 0 {
        return Err(Error::Pdfium("could not read the page size".into()));
    }
    let (w_pt, h_pt) = ((bx.right - bx.left).abs(), (bx.top - bx.bottom).abs());
    let (left, bottom) = (bx.left.min(bx.right), bx.bottom.min(bx.top));
    let scale = IMAGE_DPI / 72.0;
    let (w, h) = ((w_pt * scale).round().max(1.0) as c_int, (h_pt * scale).round().max(1.0) as c_int);

    // Render upright in the page's own coordinates: the image then sits in
    // the unrotated page box, and the page keeps its rotation.
    let rotation = unsafe { b.FPDFPage_GetRotation(raw.page) };
    unsafe { b.FPDFPage_SetRotation(raw.page, 0) };
    let bitmap = unsafe { b.FPDFBitmap_Create(w, h, 0) };
    if bitmap.is_null() {
        unsafe { b.FPDFPage_SetRotation(raw.page, rotation) };
        return Err(Error::Pdfium("the page is too large to turn into an image".into()));
    }
    unsafe {
        b.FPDFBitmap_FillRect(bitmap, 0, 0, w, h, 0xFFFF_FFFF);
        b.FPDF_RenderPageBitmap(bitmap, raw.page, 0, 0, w, h, 0, FPDF_PRINTING as c_int);
        b.FPDFPage_SetRotation(raw.page, rotation);
    }
    for r in rects {
        let x0 = (((r.left - left) * scale).floor() as c_int).clamp(0, w);
        let x1 = (((r.right - left) * scale).ceil() as c_int).clamp(0, w);
        let y0 = (((bottom + h_pt - r.top) * scale).floor() as c_int).clamp(0, h);
        let y1 = (((bottom + h_pt - r.bottom) * scale).ceil() as c_int).clamp(0, h);
        if x1 > x0 && y1 > y0 {
            unsafe { b.FPDFBitmap_FillRect(bitmap, x0, y0, x1 - x0, y1 - y0, 0xFF00_0000) };
        }
    }

    let image = PageObject::adopt(b, unsafe { b.FPDFPageObj_NewImageObj(raw.doc) });
    let ok = unsafe { b.FPDFImageObj_SetBitmap(std::ptr::null_mut(), 0, image.raw(), bitmap) };
    unsafe { b.FPDFBitmap_Destroy(bitmap) };
    if ok == 0 {
        return Err(Error::Pdfium("could not make the page image".into()));
    }
    let m = FS_MATRIX { a: w_pt, b: 0.0, c: 0.0, d: h_pt, e: left, f: bottom };
    unsafe { b.FPDFPageObj_SetMatrix(image.raw(), &m) };

    let mut removed = 0;
    let mut i = unsafe { b.FPDFPage_CountObjects(raw.page) }.max(0);
    while i > 0 {
        i -= 1;
        let obj = unsafe { b.FPDFPage_GetObject(raw.page, i) };
        content::remove(raw, obj)?;
        removed += 1;
    }
    raw.insert(image, None)?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_digits() {
        assert!(luhn("4111 1111 1111 1111"));
        assert!(!luhn("4111 1111 1111 1112"));
        assert!(iban_valid("FR14 2004 1010 0505 0001 3M02 606"));
        assert!(iban_valid("GB82WEST12345698765432"));
        assert!(!iban_valid("GB82WEST12345698765433"));
        assert!(phone_like("+33 1 23 45 67 89") && !phone_like("12.50"));
    }
}
