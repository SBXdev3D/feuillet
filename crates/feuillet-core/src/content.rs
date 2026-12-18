//! Content editing: changes to what the page itself draws, as opposed to
//! annotations on top of it. Add text and images, edit a text run in place,
//! move, resize or delete objects, white out an area, and redact.
//!
//! Every edit rewrites the page's content stream (FPDFPage_GenerateContent)
//! and is one undo step.

use std::collections::{HashMap, HashSet};
use std::ffi::{c_int, c_uchar, c_ulong, c_void};

use pdfium_render::prelude::{PdfPage, Pdfium};
use pdfium_render::raw::*;
use serde::Serialize;

use crate::annotate::{check_text, layout_text, with_raw_page};
use crate::colours::{self, Paint};
use crate::engine::{DocId, Engine, OpenDocument, Workspace};
use crate::error::{Error, Result};
use crate::ffi::{Color, ObjectColours, PageObject, RawPage, read_utf16, wide};
use crate::geometry::{PageGeometry, Point, Rect};
use crate::history::Edited;
use crate::lowlevel;

const MIN_SIZE: f32 = 1.0;
const MAX_SIZE: f32 = 500.0;
/// Images larger than this are refused (decoded size, in pixels).
const MAX_PIXELS: u64 = 60_000_000;
/// Largest image file read, in bytes.
const MAX_IMAGE_BYTES: u64 = 100 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ObjectKind {
    Text,
    Image,
}

/// A text run or an image drawn by the page.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentObject {
    /// Index in the page's object list. Changes after edits.
    pub index: u32,
    pub kind: ObjectKind,
    pub rect: Rect,
    /// Text runs: the text, font name, size in points and colour.
    pub text: Option<String>,
    pub font: Option<String>,
    pub size: Option<f32>,
    pub color: Option<Color>,
    /// Images: size in pixels.
    pub pixels: Option<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageContent {
    pub page: u32,
    pub geometry: PageGeometry,
    pub objects: Vec<ContentObject>,
}

/// What a redaction removed, and what it could only cover.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactReport {
    /// Characters of text removed.
    pub characters: u32,
    /// Images, drawings and other objects removed whole.
    pub objects: u32,
    pub annotations: u32,
    /// Images that reach outside the area: covered, not removed.
    pub images_covered: u32,
    /// Form fields removed, with their values.
    pub fields: u32,
}

impl RedactReport {
    pub(crate) fn add(&mut self, other: &RedactReport) {
        self.characters += other.characters;
        self.objects += other.objects;
        self.annotations += other.annotations;
        self.images_covered += other.images_covered;
        self.fields += other.fields;
    }
}

impl Engine {
    pub fn content_objects(&self, doc: DocId, page: u32) -> Result<PageContent> {
        self.call(move |ws| {
            let d = ws.doc(doc)?;
            with_raw_page(d, page, |p, raw| {
                Ok(PageContent { page, geometry: PageGeometry::of(p), objects: list(&raw) })
            })
        })
    }

    /// Adds text with its top-left corner at `at`, upright on the screen.
    /// Returns the box around it.
    pub fn add_text(
        &self,
        doc: DocId,
        page: u32,
        at: Point,
        text: String,
        size: f32,
        color: Color,
    ) -> Result<Edited<Rect>> {
        check_text(&text)?;
        check_size(size)?;
        if text.trim().is_empty() || !at.x.is_finite() || !at.y.is_finite() {
            return Err(Error::InvalidRequest("nothing to add".into()));
        }
        self.content_edit(doc, page, move |raw, geometry| {
            let (objects, rect) = layout_text(raw, at, &text, size, color, geometry.rotation)?;
            for obj in objects {
                raw.insert(obj, None)?;
            }
            Ok(rect)
        })
    }

    /// Changes the text of a run. With `replace_font`, the run is redrawn in
    /// Helvetica or a system font; otherwise it keeps its font, which must
    /// have every new character (`Error::MissingGlyphs` if not).
    pub fn edit_text(
        &self,
        doc: DocId,
        page: u32,
        index: u32,
        text: String,
        replace_font: bool,
    ) -> Result<Edited<()>> {
        check_text(&text)?;
        let text = text.replace(['\r', '\n'], " ");
        self.content_change(doc, page, move |raw| edit_text(raw, index, &text, replace_font))
    }

    /// Moves and scales an object so its bounds become `rect`.
    pub fn move_object(&self, doc: DocId, page: u32, index: u32, rect: Rect) -> Result<Edited<()>> {
        let rect = rect.normalized();
        if !rect.is_finite() || rect.right - rect.left < 1.0 || rect.top - rect.bottom < 1.0 {
            return Err(Error::InvalidRequest("objects must be at least 1 point wide and high".into()));
        }
        self.content_change(doc, page, move |raw| {
            let obj = object(raw, index)?;
            let old = bounds(raw, obj).ok_or_else(|| Error::Pdfium("the object has no bounds".into()))?;
            let (w, h) = (old.right - old.left, old.top - old.bottom);
            let sx = if w > 0.01 { (rect.right - rect.left) / w } else { 1.0 };
            let sy = if h > 0.01 { (rect.top - rect.bottom) / h } else { 1.0 };
            let (e, f) = (rect.left - old.left * sx, rect.bottom - old.bottom * sy);
            unsafe { raw.b.FPDFPageObj_Transform(obj, sx as f64, 0.0, 0.0, sy as f64, e as f64, f as f64) };
            Ok(())
        })
    }

    pub fn delete_object(&self, doc: DocId, page: u32, index: u32) -> Result<Edited<()>> {
        self.content_change(doc, page, move |raw| {
            let obj = object(raw, index)?;
            remove(raw, obj)
        })
    }

    /// Places an image (PNG, JPEG, GIF or WebP) centred in `rect`, as large as
    /// fits without distortion, upright on the screen. Returns where it went.
    pub fn add_image(
        &self,
        doc: DocId,
        page: u32,
        path: impl AsRef<std::path::Path>,
        rect: Rect,
    ) -> Result<Edited<Rect>> {
        let path = path.as_ref();
        if std::fs::metadata(path)?.len() > MAX_IMAGE_BYTES {
            return Err(Error::InvalidRequest("images are limited to 100 MB".into()));
        }
        self.add_image_bytes(doc, page, std::fs::read(path)?, rect)
    }

    pub fn add_image_bytes(&self, doc: DocId, page: u32, bytes: Vec<u8>, rect: Rect) -> Result<Edited<Rect>> {
        let rect = rect.normalized();
        if !rect.is_finite() || rect.right - rect.left < 1.0 || rect.top - rect.bottom < 1.0 {
            return Err(Error::InvalidRequest(
                "the image needs an area at least 1 point wide and high".into(),
            ));
        }
        let format = image::guess_format(&bytes)
            .map_err(|_| Error::InvalidRequest("this file is not a PNG, JPEG, GIF or WebP image".into()))?;
        // Decode before touching the document, so a bad file changes nothing.
        let decoded = match format {
            image::ImageFormat::Jpeg => None,
            _ => Some(decode(&bytes, format)?),
        };
        self.content_edit(doc, page, move |raw, geometry| {
            let obj = PageObject::adopt(raw.b, unsafe { raw.b.FPDFPageObj_NewImageObj(raw.doc) });
            let (pw, ph) = match &decoded {
                None => load_jpeg(raw, &obj, &bytes)?,
                Some(img) => set_bitmap(raw, &obj, img)?,
            };
            let placed = place_image(obj.raw(), raw, rect, geometry.rotation, pw, ph);
            raw.insert(obj, None)?;
            Ok(placed)
        })
    }

    /// Paints a white rectangle over an area. What is underneath stays in the
    /// file; use redact to remove it.
    pub fn whiteout(&self, doc: DocId, page: u32, rect: Rect) -> Result<Edited<()>> {
        let rect = check_area(rect)?;
        self.content_edit(doc, page, move |raw, _| filled_rect(raw, rect, Color { r: 255, g: 255, b: 255 }))
    }

    /// Removes the text in an area (character by character), the images and
    /// drawings entirely inside it and the annotations over it, then paints it
    /// black. The saved file is checked: if any text is still there, nothing
    /// changes and an error says so.
    pub fn redact(&self, doc: DocId, page: u32, rect: Rect) -> Result<Edited<RedactReport>> {
        self.redact_areas(doc, vec![crate::redaction::PageAreas { page, rects: vec![rect] }])
    }

    fn content_edit<R: Send + 'static>(
        &self,
        doc: DocId,
        page: u32,
        f: impl for<'a> FnOnce(&RawPage<'a>, &PageGeometry) -> Result<R> + Send + 'static,
    ) -> Result<Edited<R>> {
        self.call(move |ws: &mut Workspace<'_>| {
            ws.edit(doc, move |d| {
                let value = with_raw_page(d, page, |p, raw| {
                    let value = f(&raw, &PageGeometry::of(p))?;
                    raw.generate_content()?;
                    Ok(value)
                })?;
                Ok((value, Some(vec![page])))
            })
        })
    }

    /// Like `content_edit`, for edits that change objects already on the
    /// page: keeps their colours (see [`change_page`]).
    fn content_change<R: Send + 'static>(
        &self,
        doc: DocId,
        page: u32,
        f: impl for<'a> FnOnce(&RawPage<'a>) -> Result<R> + Send + 'static,
    ) -> Result<Edited<R>> {
        self.call(move |ws: &mut Workspace<'_>| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let value = change_page(d, pdfium, page, |_, raw| f(raw))?;
                Ok((value, Some(vec![page])))
            })
        })
    }
}

/// Runs `f`, which changes objects already on `page`, then writes the page
/// again. PDFium writes every colour of a changed page as RGB; the colours
/// objects had are put back afterwards (see `colours`). If that cannot be
/// done, the RGB stays: the page looks the same.
pub(crate) fn change_page<'p, R>(
    d: &mut OpenDocument<'p>,
    pdfium: &'p Pdfium,
    page: u32,
    f: impl FnOnce(&PdfPage<'_>, &RawPage<'_>) -> Result<R>,
) -> Result<R> {
    let mut f = Some(f);
    let mut out = change_pages(d, pdfium, &[page], |_, p, raw| (f.take().expect("called once"))(p, raw))?;
    Ok(out.remove(0))
}

/// [`change_page`] for several pages at once, reading and rewriting the file
/// once rather than once per page.
pub(crate) fn change_pages<'p, R>(
    d: &mut OpenDocument<'p>,
    pdfium: &'p Pdfium,
    pages: &[u32],
    mut f: impl FnMut(u32, &PdfPage<'_>, &RawPage<'_>) -> Result<R>,
) -> Result<Vec<R>> {
    let low = d.pdf.save_to_bytes().ok().and_then(|bytes| lowlevel::load(&bytes, d.password.as_deref()).ok());
    let mut values = Vec::with_capacity(pages.len());
    let mut restore: Vec<(u32, Vec<Option<Paint>>)> = Vec::new();
    for &page in pages {
        let original = low.as_ref().and_then(|l| colours::read(l, page).ok().flatten());
        let (value, paints) = with_raw_page(d, page, |p, raw| {
            let before = raw.object_colours();
            // Colours PDFium cannot write come out black unless read back first.
            raw.normalize_colors();
            let value = f(page, p, &raw)?;
            raw.generate_content()?;
            let paints = original.filter(|o| o.len() == before.len()).map(|original| {
                let known: HashMap<usize, (ObjectColours, Paint)> =
                    before.into_iter().zip(original).map(|(c, p)| (c.handle, (c, p))).collect();
                raw.object_colours()
                    .into_iter()
                    .map(|now| {
                        let (was, paint) = known.get(&now.handle)?;
                        // A new object may reuse a removed one's handle: it
                        // must also look the same.
                        (was.kind == now.kind && was.fill == now.fill && was.stroke == now.stroke)
                            .then(|| paint.clone())
                    })
                    .collect::<Vec<_>>()
            });
            Ok((value, paints))
        })?;
        values.push(value);
        if let Some(paints) = paints
            && paints.iter().any(Option::is_some)
        {
            restore.push((page, paints));
        }
    }
    if !restore.is_empty() {
        // Best effort: on failure the document is left as PDFium wrote it.
        let _ = lowlevel::apply(d, pdfium, |l| {
            for (page, paints) in &restore {
                colours::restore(l, *page, paints)?;
            }
            Ok(())
        });
    }
    Ok(values)
}

fn check_size(size: f32) -> Result<()> {
    if !(MIN_SIZE..=MAX_SIZE).contains(&size) {
        return Err(Error::InvalidRequest(format!("text size must be {MIN_SIZE} to {MAX_SIZE} points")));
    }
    Ok(())
}

pub(crate) fn check_area(rect: Rect) -> Result<Rect> {
    let rect = rect.normalized();
    if !rect.is_finite() || rect.right - rect.left < 0.5 || rect.top - rect.bottom < 0.5 {
        return Err(Error::InvalidRequest("the area is empty".into()));
    }
    Ok(rect)
}

pub(crate) fn intersects(a: &Rect, b: &Rect) -> bool {
    a.left < b.right && b.left < a.right && a.bottom < b.top && b.bottom < a.top
}

fn contains(outer: &Rect, inner: &Rect) -> bool {
    inner.left >= outer.left
        && inner.right <= outer.right
        && inner.bottom >= outer.bottom
        && inner.top <= outer.top
}

// ---- Reading objects ----------------------------------------------------------------

pub(crate) fn object(raw: &RawPage<'_>, index: u32) -> Result<FPDF_PAGEOBJECT> {
    let count = unsafe { raw.b.FPDFPage_CountObjects(raw.page) }.max(0) as u32;
    let obj = if index < count {
        unsafe { raw.b.FPDFPage_GetObject(raw.page, index as i32) }
    } else {
        std::ptr::null_mut()
    };
    if obj.is_null() {
        return Err(Error::InvalidRequest(format!("no object {index} on this page")));
    }
    Ok(obj)
}

pub(crate) fn bounds(raw: &RawPage<'_>, obj: FPDF_PAGEOBJECT) -> Option<Rect> {
    let (mut l, mut b, mut r, mut t) = (0.0, 0.0, 0.0, 0.0);
    (unsafe { raw.b.FPDFPageObj_GetBounds(obj, &mut l, &mut b, &mut r, &mut t) } != 0).then_some(Rect {
        left: l,
        bottom: b,
        right: r,
        top: t,
    })
}

pub(crate) fn matrix(raw: &RawPage<'_>, obj: FPDF_PAGEOBJECT) -> FS_MATRIX {
    let mut m = FS_MATRIX { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    unsafe { raw.b.FPDFPageObj_GetMatrix(obj, &mut m) };
    m
}

pub(crate) fn fill_color(raw: &RawPage<'_>, obj: FPDF_PAGEOBJECT) -> Color {
    let (mut r, mut g, mut b, mut a) = (0, 0, 0, 0);
    unsafe { raw.b.FPDFPageObj_GetFillColor(obj, &mut r, &mut g, &mut b, &mut a) };
    Color { r: r as u8, g: g as u8, b: b as u8 }
}

/// The font size as set in the text state, before the text matrix scales it.
/// (This is what FPDFTextObj_GetFontSize reports.)
pub(crate) fn state_font_size(raw: &RawPage<'_>, obj: FPDF_PAGEOBJECT) -> f32 {
    let mut size = 0.0;
    unsafe { raw.b.FPDFTextObj_GetFontSize(obj, &mut size) };
    size
}

/// The size a reader sees, in points: the state size scaled by the matrix.
pub(crate) fn shown_font_size(raw: &RawPage<'_>, obj: FPDF_PAGEOBJECT) -> f32 {
    let m = matrix(raw, obj);
    state_font_size(raw, obj) * (m.c * m.c + m.d * m.d).sqrt()
}

fn font_name(raw: &RawPage<'_>, obj: FPDF_PAGEOBJECT) -> Option<String> {
    let font = unsafe { raw.b.FPDFTextObj_GetFont(obj) };
    if font.is_null() {
        return None;
    }
    let len = unsafe { raw.b.FPDFFont_GetBaseFontName(font, std::ptr::null_mut(), 0) };
    if len <= 1 {
        return None;
    }
    let mut buf = vec![0u8; len];
    unsafe { raw.b.FPDFFont_GetBaseFontName(font, buf.as_mut_ptr() as *mut _, len) };
    let name = String::from_utf8_lossy(&buf[..len - 1]).into_owned();
    // Drop a subset prefix such as "ABCDEF+".
    Some(match name.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 && tag.chars().all(|c| c.is_ascii_uppercase()) => {
            rest.to_string()
        }
        _ => name,
    })
}

/// A text page for reading object text; closed on drop.
pub(crate) struct TextPage<'a> {
    raw: &'a RawPage<'a>,
    pub(crate) h: FPDF_TEXTPAGE,
}

impl<'a> TextPage<'a> {
    pub(crate) fn load(raw: &'a RawPage<'a>) -> TextPage<'a> {
        TextPage { raw, h: unsafe { raw.b.FPDFText_LoadPage(raw.page) } }
    }

    pub(crate) fn text_of(&self, obj: FPDF_PAGEOBJECT) -> String {
        if self.h.is_null() {
            return String::new();
        }
        read_utf16(|buf, len| unsafe { self.raw.b.FPDFTextObj_GetText(obj, self.h, buf, len) })
    }
}

impl Drop for TextPage<'_> {
    fn drop(&mut self) {
        if !self.h.is_null() {
            unsafe { self.raw.b.FPDFText_ClosePage(self.h) }
        }
    }
}

fn list(raw: &RawPage<'_>) -> Vec<ContentObject> {
    let tp = TextPage::load(raw);
    let count = unsafe { raw.b.FPDFPage_CountObjects(raw.page) }.max(0) as u32;
    let mut out = Vec::new();
    for index in 0..count {
        let obj = unsafe { raw.b.FPDFPage_GetObject(raw.page, index as i32) };
        if obj.is_null() {
            continue;
        }
        let Some(rect) = bounds(raw, obj) else { continue };
        match unsafe { raw.b.FPDFPageObj_GetType(obj) } as u32 {
            FPDF_PAGEOBJ_TEXT => {
                let text = tp.text_of(obj);
                if text.trim().is_empty() {
                    continue;
                }
                out.push(ContentObject {
                    index,
                    kind: ObjectKind::Text,
                    rect,
                    text: Some(text),
                    font: font_name(raw, obj),
                    size: Some(shown_font_size(raw, obj)),
                    color: Some(fill_color(raw, obj)),
                    pixels: None,
                });
            }
            FPDF_PAGEOBJ_IMAGE => {
                let (mut w, mut h) = (0, 0);
                unsafe { raw.b.FPDFImageObj_GetImagePixelSize(obj, &mut w, &mut h) };
                out.push(ContentObject {
                    index,
                    kind: ObjectKind::Image,
                    rect,
                    text: None,
                    font: None,
                    size: None,
                    color: None,
                    pixels: Some((w, h)),
                });
            }
            _ => {}
        }
    }
    out
}

// ---- Changing objects ----------------------------------------------------------------

/// Takes a top-level object off the page and frees it.
pub(crate) fn remove(raw: &RawPage<'_>, obj: FPDF_PAGEOBJECT) -> Result<()> {
    if unsafe { raw.b.FPDFPage_RemoveObject(raw.page, obj) } == 0 {
        return Err(Error::Pdfium("could not remove the object".into()));
    }
    unsafe { raw.b.FPDFPageObj_Destroy(obj) };
    Ok(())
}

fn edit_text(raw: &RawPage<'_>, index: u32, text: &str, replace_font: bool) -> Result<()> {
    let obj = object(raw, index)?;
    if unsafe { raw.b.FPDFPageObj_GetType(obj) } as u32 != FPDF_PAGEOBJ_TEXT {
        return Err(Error::InvalidRequest(format!("object {index} is not text")));
    }
    if text.trim().is_empty() {
        return remove(raw, obj);
    }
    if replace_font {
        let m = matrix(raw, obj);
        let size = state_font_size(raw, obj);
        let color = fill_color(raw, obj);
        let font = raw.font(&crate::fonts::pick(text)?)?;
        let new = raw.new_text_in(&font, size, text, color)?;
        unsafe { raw.b.FPDFPageObj_SetMatrix(new.raw(), &m) };
        remove(raw, obj)?;
        return raw.insert(new, Some(index as usize));
    }

    let font = unsafe { raw.b.FPDFTextObj_GetFont(obj) };
    let missing: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .filter(|&c| unsafe { raw.b.FPDFFont_GetGlyphPath(font, c as u32, 12.0) }.is_null())
        .collect();
    if !missing.is_empty() {
        return Err(Error::MissingGlyphs { chars: dedup(&missing) });
    }
    let w = wide(text);
    if unsafe { raw.b.FPDFText_SetText(obj, w.as_ptr()) } == 0 {
        return Err(Error::Pdfium("could not set the text".into()));
    }
    // Fonts without a way back from Unicode drop characters silently; compare.
    let back = TextPage::load(raw).text_of(obj);
    let squash = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    if squash(&back) != squash(text) {
        let lost: String = text.chars().filter(|&c| !c.is_whitespace() && !back.contains(c)).collect();
        return Err(Error::MissingGlyphs { chars: dedup(if lost.is_empty() { text } else { &lost }) });
    }
    Ok(())
}

pub(crate) fn dedup(s: &str) -> String {
    let mut seen = Vec::new();
    for c in s.chars() {
        if !seen.contains(&c) {
            seen.push(c);
        }
    }
    seen.into_iter().take(12).collect()
}

fn filled_rect(raw: &RawPage<'_>, rect: Rect, color: Color) -> Result<()> {
    let b = raw.b;
    let h = unsafe {
        b.FPDFPageObj_CreateNewRect(rect.left, rect.bottom, rect.right - rect.left, rect.top - rect.bottom)
    };
    if h.is_null() {
        return Err(Error::Pdfium("could not create the rectangle".into()));
    }
    let obj = PageObject::adopt(b, h);
    unsafe {
        b.FPDFPageObj_SetFillColor(h, color.r as u32, color.g as u32, color.b as u32, 255);
        b.FPDFPath_SetDrawMode(h, FPDF_FILLMODE_WINDING as c_int, 0);
    }
    raw.insert(obj, None)
}

// ---- Images ----------------------------------------------------------------------------

pub(crate) fn decode(bytes: &[u8], format: image::ImageFormat) -> Result<image::RgbaImage> {
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| Error::InvalidRequest(format!("could not read the image: {e}")))?;
    if img.width() as u64 * img.height() as u64 > MAX_PIXELS {
        return Err(Error::InvalidRequest("the image has too many pixels".into()));
    }
    Ok(img.to_rgba8())
}

/// JPEG goes in as is (DCTDecode), without re-encoding.
fn load_jpeg(raw: &RawPage<'_>, obj: &PageObject<'_>, bytes: &[u8]) -> Result<(u32, u32)> {
    unsafe extern "C" fn get_block(
        param: *mut c_void,
        position: c_ulong,
        buf: *mut c_uchar,
        size: c_ulong,
    ) -> c_int {
        let data = unsafe { &*(param as *const &[u8]) };
        let (start, len) = (position as usize, size as usize);
        match data.get(start..start + len) {
            Some(chunk) => {
                unsafe { std::ptr::copy_nonoverlapping(chunk.as_ptr(), buf, len) };
                1
            }
            None => 0,
        }
    }
    let mut data: &[u8] = bytes;
    let mut access = FPDF_FILEACCESS {
        m_FileLen: bytes.len() as c_ulong,
        m_GetBlock: Some(get_block),
        m_Param: &mut data as *mut &[u8] as *mut c_void,
    };
    let ok =
        unsafe { raw.b.FPDFImageObj_LoadJpegFileInline(std::ptr::null_mut(), 0, obj.raw(), &mut access) };
    let (mut w, mut h) = (0, 0);
    unsafe { raw.b.FPDFImageObj_GetImagePixelSize(obj.raw(), &mut w, &mut h) };
    if ok == 0 || w == 0 || h == 0 {
        return Err(Error::InvalidRequest("could not read the JPEG image".into()));
    }
    Ok((w, h))
}

pub(crate) fn set_bitmap(
    raw: &RawPage<'_>,
    obj: &PageObject<'_>,
    img: &image::RgbaImage,
) -> Result<(u32, u32)> {
    let (w, h) = img.dimensions();
    let opaque = img.pixels().all(|p| p.0[3] == 255);
    let b = raw.b;
    let bitmap = unsafe { b.FPDFBitmap_Create(w as c_int, h as c_int, if opaque { 0 } else { 1 }) };
    if bitmap.is_null() {
        return Err(Error::Pdfium("could not allocate the image".into()));
    }
    let stride = unsafe { b.FPDFBitmap_GetStride(bitmap) } as usize;
    let buffer = unsafe { b.FPDFBitmap_GetBuffer(bitmap) } as *mut u8;
    for (y, row) in img.rows().enumerate() {
        let line = unsafe { std::slice::from_raw_parts_mut(buffer.add(y * stride), w as usize * 4) };
        for (px, out) in row.zip(line.chunks_exact_mut(4)) {
            let [r, g, bl, a] = px.0;
            out.copy_from_slice(&[bl, g, r, a]);
        }
    }
    let ok = unsafe { b.FPDFImageObj_SetBitmap(std::ptr::null_mut(), 0, obj.raw(), bitmap) };
    unsafe { b.FPDFBitmap_Destroy(bitmap) };
    if ok == 0 {
        return Err(Error::Pdfium("could not set the image".into()));
    }
    Ok((w, h))
}

/// Sets the image matrix so it sits centred in `rect`, keeps its aspect ratio
/// and reads upright on a page turned by `rotation`. Returns its bounds.
pub(crate) fn place_image(
    obj: FPDF_PAGEOBJECT,
    raw: &RawPage<'_>,
    rect: Rect,
    rotation: u16,
    pw: u32,
    ph: u32,
) -> Rect {
    let turned = rotation % 180 == 90;
    // The box as the reader sees it.
    let (bw, bh) = if turned {
        (rect.top - rect.bottom, rect.right - rect.left)
    } else {
        (rect.right - rect.left, rect.top - rect.bottom)
    };
    let aspect = pw as f32 / ph as f32;
    let (w, h) = if bw / bh > aspect { (bh * aspect, bh) } else { (bw, bw / aspect) };
    let theta = (rotation as f32).to_radians();
    let (cos, sin) = (theta.cos().round(), theta.sin().round());
    let x_axis = (cos * w, sin * w);
    let y_axis = (-sin * h, cos * h);
    let centre = ((rect.left + rect.right) / 2.0, (rect.bottom + rect.top) / 2.0);
    let origin = (centre.0 - (x_axis.0 + y_axis.0) / 2.0, centre.1 - (x_axis.1 + y_axis.1) / 2.0);
    let m = FS_MATRIX { a: x_axis.0, b: x_axis.1, c: y_axis.0, d: y_axis.1, e: origin.0, f: origin.1 };
    unsafe { raw.b.FPDFPageObj_SetMatrix(obj, &m) };
    let corners = [
        Point { x: origin.0, y: origin.1 },
        Point { x: origin.0 + x_axis.0, y: origin.1 + x_axis.1 },
        Point { x: origin.0 + y_axis.0, y: origin.1 + y_axis.1 },
        Point { x: origin.0 + x_axis.0 + y_axis.0, y: origin.1 + x_axis.1 + y_axis.1 },
    ];
    Rect::around(corners).expect("four corners")
}

// ---- Redaction ---------------------------------------------------------------------------

struct Glyph {
    c: char,
    origin: (f32, f32),
    hit: bool,
}

/// Characters of the page's text that touch `rect`.
pub(crate) fn chars_in(raw: &RawPage<'_>, rect: Rect) -> u32 {
    let tp = TextPage::load(raw);
    if tp.h.is_null() {
        return 0;
    }
    let b = raw.b;
    let n = unsafe { b.FPDFText_CountChars(tp.h) }.max(0);
    (0..n)
        .filter(|&i| unsafe { b.FPDFText_IsGenerated(tp.h, i) } != 1)
        .filter(|&i| {
            char::from_u32(unsafe { b.FPDFText_GetUnicode(tp.h, i) }).is_some_and(|c| !c.is_whitespace())
        })
        .filter(|&i| char_hit(raw, &tp, i, &rect))
        .count() as u32
}

fn char_hit(raw: &RawPage<'_>, tp: &TextPage<'_>, i: c_int, rect: &Rect) -> bool {
    let b = raw.b;
    let (mut l, mut r, mut bo, mut t) = (0.0, 0.0, 0.0, 0.0);
    // A character belongs to the area when its centre does, so tall letters
    // on the next line, whose boxes just reach in, stay.
    if unsafe { b.FPDFText_GetCharBox(tp.h, i, &mut l, &mut r, &mut bo, &mut t) } != 0 && r > l && t > bo {
        let (cx, cy) = (((l + r) / 2.0) as f32, ((bo + t) / 2.0) as f32);
        return cx >= rect.left && cx <= rect.right && cy >= rect.bottom && cy <= rect.top;
    }
    let (mut x, mut y) = (0.0, 0.0);
    unsafe { b.FPDFText_GetCharOrigin(tp.h, i, &mut x, &mut y) };
    let (x, y) = (x as f32, y as f32);
    x >= rect.left && x <= rect.right && y >= rect.bottom && y <= rect.top
}

pub(crate) fn redact(raw: &RawPage<'_>, rect: Rect) -> Result<RedactReport> {
    let b = raw.b;
    let mut report = RedactReport::default();

    // 1. Each text object's characters, and which ones the area touches.
    let mut runs: Vec<(FPDF_PAGEOBJECT, Vec<Glyph>)> = Vec::new();
    {
        let tp = TextPage::load(raw);
        if !tp.h.is_null() {
            let mut at: HashMap<usize, usize> = HashMap::new();
            let n = unsafe { b.FPDFText_CountChars(tp.h) }.max(0);
            for i in 0..n {
                if unsafe { b.FPDFText_IsGenerated(tp.h, i) } == 1 {
                    continue;
                }
                let obj = unsafe { b.FPDFText_GetTextObject(tp.h, i) };
                let Some(c) = char::from_u32(unsafe { b.FPDFText_GetUnicode(tp.h, i) }) else { continue };
                if obj.is_null() {
                    continue;
                }
                let (mut x, mut y) = (0.0, 0.0);
                unsafe { b.FPDFText_GetCharOrigin(tp.h, i, &mut x, &mut y) };
                let hit = !c.is_whitespace() && char_hit(raw, &tp, i, &rect);
                let slot = *at.entry(obj as usize).or_insert_with(|| {
                    runs.push((obj, Vec::new()));
                    runs.len() - 1
                });
                runs[slot].1.push(Glyph { c, origin: (x as f32, y as f32), hit });
            }
        }
    } // The text page must be closed before objects are removed.

    let top_level = |obj: FPDF_PAGEOBJECT| -> Option<usize> {
        let n = unsafe { b.FPDFPage_CountObjects(raw.page) }.max(0);
        (0..n).find(|&i| unsafe { b.FPDFPage_GetObject(raw.page, i) } == obj).map(|i| i as usize)
    };

    for (obj, glyphs) in runs.iter().filter(|(_, g)| g.iter().any(|g| g.hit)) {
        let obj = *obj;
        report.characters += glyphs.iter().filter(|g| g.hit).count() as u32;
        match top_level(obj) {
            Some(index) => {
                // Keep the untouched characters as new runs in the same font,
                // created before the original goes so the font stays alive.
                let m = matrix(raw, obj);
                let size = state_font_size(raw, obj);
                let color = fill_color(raw, obj);
                let font = unsafe { b.FPDFTextObj_GetFont(obj) };
                let mut kept = Vec::new();
                for part in glyphs.split(|g| g.hit) {
                    let text: String = part.iter().map(|g| g.c).collect();
                    if text.trim().is_empty() {
                        continue;
                    }
                    let first = part.iter().find(|g| !g.c.is_whitespace()).expect("non-blank");
                    let trimmed = text.trim_start();
                    let new = raw.text_with_handle(font, size, trimmed, color)?;
                    let at = FS_MATRIX { e: first.origin.0, f: first.origin.1, ..m };
                    unsafe { b.FPDFPageObj_SetMatrix(new.raw(), &at) };
                    kept.push(new);
                }
                remove(raw, obj)?;
                for (i, new) in kept.into_iter().enumerate() {
                    raw.insert(new, Some(index + i))?;
                }
            }
            None => {
                // Still inside a form XObject (see `nested_hits`): PDFium
                // would not write the change to the form's stream.
                return Err(Error::Unremovable(
                    "some text under the box is drawn in a way Feuillet cannot remove".into(),
                ));
            }
        }
    }

    // 2. Other objects entirely inside the area go; images reaching outside it
    // are covered.
    let mut i = unsafe { b.FPDFPage_CountObjects(raw.page) }.max(0);
    while i > 0 {
        i -= 1;
        let obj = unsafe { b.FPDFPage_GetObject(raw.page, i) };
        let kind = unsafe { b.FPDFPageObj_GetType(obj) } as u32;
        if obj.is_null() || kind == FPDF_PAGEOBJ_TEXT {
            continue;
        }
        let Some(ob) = bounds(raw, obj) else { continue };
        if contains(&rect, &ob) {
            remove(raw, obj)?;
            report.objects += 1;
        } else if kind == FPDF_PAGEOBJ_IMAGE && intersects(&rect, &ob) {
            report.images_covered += 1;
        }
    }

    // 3. Annotations over the area, except form fields.
    let mut a = raw.annot_count();
    while a > 0 {
        a -= 1;
        let Ok(annot) = raw.annot(a) else { continue };
        let skip = matches!(annot.subtype(), FPDF_ANNOT_WIDGET | FPDF_ANNOT_XFAWIDGET);
        let over = annot.rect().is_some_and(|r| intersects(&rect, &r.normalized()));
        drop(annot);
        if over && !skip {
            raw.remove_annot(a)?;
            report.annotations += 1;
        }
    }

    // 4. The black box.
    filled_rect(raw, rect, Color { r: 0, g: 0, b: 0 })?;
    Ok(report)
}

/// Whether any character in `rect` is drawn by a form XObject rather than
/// by the page itself.
pub(crate) fn nested_hits(raw: &RawPage<'_>, rect: Rect) -> bool {
    let b = raw.b;
    let tp = TextPage::load(raw);
    if tp.h.is_null() {
        return false;
    }
    let n = unsafe { b.FPDFPage_CountObjects(raw.page) }.max(0);
    let top: HashSet<usize> = (0..n).map(|i| unsafe { b.FPDFPage_GetObject(raw.page, i) } as usize).collect();
    (0..unsafe { b.FPDFText_CountChars(tp.h) }.max(0)).any(|i| {
        let obj = unsafe { b.FPDFText_GetTextObject(tp.h, i) };
        !obj.is_null() && !top.contains(&(obj as usize)) && char_hit(raw, &tp, i, &rect)
    })
}

/// Form field widgets over `rect`.
pub(crate) fn widgets_over(raw: &RawPage<'_>, rect: Rect) -> u32 {
    (0..raw.annot_count())
        .filter_map(|i| raw.annot(i).ok())
        .filter(|a| matches!(a.subtype(), FPDF_ANNOT_WIDGET | FPDF_ANNOT_XFAWIDGET))
        .filter(|a| a.rect().is_some_and(|r| intersects(&rect, &r.normalized())))
        .count() as u32
}
