//! Safe wrappers over the PDFium calls pdfium-render does not cover.
//!
//! Every function here runs on the engine thread, on a page or document the
//! caller keeps alive for the duration of the call.

use pdfium_render::prelude::{PdfDocument, PdfPage, PdfiumLibraryBindings};
use pdfium_render::raw::{self, *};

use crate::error::{Error, Result};
use crate::geometry::{Point, Rect};

/// An RGB colour. Travels as `"#rrggbb"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const BLACK: Color = Color { r: 0, g: 0, b: 0 };

    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn parse(s: &str) -> Option<Color> {
        let h = s.strip_prefix('#')?;
        if h.len() != 6 || !h.is_ascii() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        Some(Color { r: byte(0)?, g: byte(2)?, b: byte(4)? })
    }
}

impl serde::Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}

impl<'de> serde::Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Color::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("not a #rrggbb colour: {s}")))
    }
}

/// See [`RawPage::object_colours`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ObjectColours {
    pub handle: usize,
    pub kind: i32,
    pub fill: [u32; 4],
    pub stroke: [u32; 4],
}

/// The raw handles for one loaded page.
pub(crate) struct RawPage<'a> {
    pub(crate) b: &'a dyn PdfiumLibraryBindings,
    pub(crate) doc: FPDF_DOCUMENT,
    pub(crate) page: FPDF_PAGE,
}

impl<'a> RawPage<'a> {
    pub(crate) fn new(pdf: &PdfDocument<'a>, page: &PdfPage<'_>) -> RawPage<'a> {
        RawPage { b: raw::bindings(pdf), doc: raw::document(pdf), page: raw::page(page) }
    }

    pub(crate) fn annot_count(&self) -> u32 {
        unsafe { self.b.FPDFPage_GetAnnotCount(self.page) }.max(0) as u32
    }

    pub(crate) fn annot(&self, index: u32) -> Result<Annot<'a>> {
        let h = unsafe { self.b.FPDFPage_GetAnnot(self.page, index as i32) };
        if h.is_null() {
            return Err(Error::InvalidRequest(format!("no annotation {index} on this page")));
        }
        Ok(Annot { b: self.b, h })
    }

    pub(crate) fn create_annot(&self, subtype: u32) -> Result<Annot<'a>> {
        let h = unsafe { self.b.FPDFPage_CreateAnnot(self.page, subtype as FPDF_ANNOTATION_SUBTYPE) };
        if h.is_null() {
            return Err(Error::Pdfium("could not create the annotation".into()));
        }
        Ok(Annot { b: self.b, h })
    }

    /// The index of the annotation `annot` refers to under `key` (such as
    /// "IRT", the one it replies to), if it is on this page.
    pub(crate) fn linked_index(&self, annot: &Annot<'_>, key: &str) -> Option<u32> {
        let h = unsafe { self.b.FPDFAnnot_GetLinkedAnnot(annot.raw(), key) };
        if h.is_null() {
            return None;
        }
        let linked = Annot { b: self.b, h };
        let i = unsafe { self.b.FPDFPage_GetAnnotIndex(self.page, linked.raw()) };
        (i >= 0).then_some(i as u32)
    }

    pub(crate) fn remove_annot(&self, index: u32) -> Result<()> {
        if unsafe { self.b.FPDFPage_RemoveAnnot(self.page, index as i32) } == 0 {
            return Err(Error::InvalidRequest(format!("no annotation {index} on this page")));
        }
        Ok(())
    }

    /// Loads the font `choice` names into the document. The standard font needs
    /// no loading.
    pub(crate) fn font(&self, choice: &crate::fonts::FontChoice) -> Result<Font<'a>> {
        match choice {
            crate::fonts::FontChoice::Standard => Ok(Font { b: self.b, h: None, shaping: None }),
            crate::fonts::FontChoice::System { family, data, shaping } => {
                let h = unsafe {
                    self.b.FPDFText_LoadFont(
                        self.doc,
                        data.as_ptr(),
                        data.len() as u32,
                        FPDF_FONT_TRUETYPE as i32,
                        1,
                    )
                };
                if h.is_null() {
                    return Err(Error::Pdfium(format!("could not load the font {family}")));
                }
                Ok(Font { b: self.b, h: Some(h), shaping: shaping.clone() })
            }
        }
    }

    /// A new text object in `font`.
    pub(crate) fn new_text_in(
        &self,
        font: &Font<'_>,
        size: f32,
        text: &str,
        color: Color,
    ) -> Result<TextObject<'a>> {
        let Some(h) = font.h else { return self.new_text(crate::fonts::STANDARD_FONT, size, text, color) };
        if let Some(codes) =
            font.shaping.as_ref().filter(|_| crate::shape::needs_shaping(text)).and_then(|s| s.codes(text))
        {
            return self.shaped_text(h, size, &codes, color);
        }
        self.text_with_handle(h, size, text, color)
    }

    /// A new text object drawing the glyphs `codes` of `font`, already shaped
    /// and in display order.
    fn shaped_text(&self, font: FPDF_FONT, size: f32, codes: &[u32], color: Color) -> Result<TextObject<'a>> {
        let h = unsafe { self.b.FPDFPageObj_CreateTextObj(self.doc, font, size) };
        if h.is_null() {
            return Err(Error::Pdfium("could not create text".into()));
        }
        let obj = TextObject { b: self.b, h, owned: true };
        unsafe {
            if self.b.FPDFText_SetCharcodes(h, codes.as_ptr(), codes.len()) == 0 {
                return Err(Error::Pdfium("could not set the text".into()));
            }
            self.b.FPDFPageObj_SetFillColor(h, color.r as u32, color.g as u32, color.b as u32, 255);
        }
        Ok(obj)
    }

    /// A new text object in a font the document already has.
    pub(crate) fn text_with_handle(
        &self,
        font: FPDF_FONT,
        size: f32,
        text: &str,
        color: Color,
    ) -> Result<TextObject<'a>> {
        let h = unsafe { self.b.FPDFPageObj_CreateTextObj(self.doc, font, size) };
        if h.is_null() {
            return Err(Error::Pdfium("could not create text".into()));
        }
        let obj = TextObject { b: self.b, h, owned: true };
        let wide = wide(text);
        unsafe {
            self.b.FPDFText_SetText(h, wide.as_ptr());
            self.b.FPDFPageObj_SetFillColor(h, color.r as u32, color.g as u32, color.b as u32, 255);
        }
        Ok(obj)
    }

    /// Adds `obj` to the page, on top or at `index`.
    pub(crate) fn insert(&self, mut obj: TextObject<'_>, index: Option<usize>) -> Result<()> {
        let ok = unsafe {
            match index {
                Some(i) => self.b.FPDFPage_InsertObjectAtIndex(self.page, obj.h, i),
                None => {
                    self.b.FPDFPage_InsertObject(self.page, obj.h);
                    1
                }
            }
        };
        if ok == 0 {
            return Err(Error::Pdfium("could not add to the page".into()));
        }
        obj.owned = false;
        Ok(())
    }

    /// Re-sets every top-level object's fill and stroke colour as DeviceRGB.
    /// PDFium's content writer drops colours in other spaces (ICCBased,
    /// CalRGB, Separation…) and the object turns black, so call this before
    /// `generate_content` whenever existing objects were changed or removed.
    /// Reading the colour converts it to RGB, so the page looks the same.
    pub(crate) fn normalize_colors(&self) {
        let b = self.b;
        let n = unsafe { b.FPDFPage_CountObjects(self.page) }.max(0);
        for i in 0..n {
            let obj = unsafe { b.FPDFPage_GetObject(self.page, i) };
            if obj.is_null() {
                continue;
            }
            let (mut r, mut g, mut bl, mut a) = (0, 0, 0, 0);
            unsafe {
                if b.FPDFPageObj_GetFillColor(obj, &mut r, &mut g, &mut bl, &mut a) != 0 {
                    b.FPDFPageObj_SetFillColor(obj, r, g, bl, a);
                }
                if b.FPDFPageObj_GetStrokeColor(obj, &mut r, &mut g, &mut bl, &mut a) != 0 {
                    b.FPDFPageObj_SetStrokeColor(obj, r, g, bl, a);
                }
            }
        }
    }

    /// Each object's handle, type and colours as PDFium shows them, in page
    /// order. Used to recognise objects across an edit.
    pub(crate) fn object_colours(&self) -> Vec<ObjectColours> {
        let b = self.b;
        let n = unsafe { b.FPDFPage_CountObjects(self.page) }.max(0);
        (0..n)
            .map(|i| {
                let obj = unsafe { b.FPDFPage_GetObject(self.page, i) };
                let mut fill = [0u32; 4];
                let mut stroke = [0u32; 4];
                unsafe {
                    if obj.is_null()
                        || b.FPDFPageObj_GetFillColor(
                            obj,
                            &mut fill[0],
                            &mut fill[1],
                            &mut fill[2],
                            &mut fill[3],
                        ) == 0
                    {
                        fill = [u32::MAX; 4];
                    }
                    if obj.is_null()
                        || b.FPDFPageObj_GetStrokeColor(
                            obj,
                            &mut stroke[0],
                            &mut stroke[1],
                            &mut stroke[2],
                            &mut stroke[3],
                        ) == 0
                    {
                        stroke = [u32::MAX; 4];
                    }
                }
                let kind = if obj.is_null() { -1 } else { unsafe { b.FPDFPageObj_GetType(obj) } };
                ObjectColours { handle: obj as usize, kind, fill, stroke }
            })
            .collect()
    }

    /// Writes the page's objects back into its content stream.
    pub(crate) fn generate_content(&self) -> Result<()> {
        if unsafe { self.b.FPDFPage_GenerateContent(self.page) } == 0 {
            return Err(Error::Pdfium("could not write the page content".into()));
        }
        Ok(())
    }

    /// A new text object in one of the 14 standard fonts. It belongs to the
    /// caller until it is handed to a page or an annotation.
    pub(crate) fn new_text(&self, font: &str, size: f32, text: &str, color: Color) -> Result<TextObject<'a>> {
        let h = unsafe { self.b.FPDFPageObj_NewTextObj(self.doc, font, size) };
        if h.is_null() {
            return Err(Error::Pdfium(format!("could not create text in {font}")));
        }
        let obj = TextObject { b: self.b, h, owned: true };
        unsafe {
            self.b.FPDFText_SetText_str(h, text);
            self.b.FPDFPageObj_SetFillColor(h, color.r as u32, color.g as u32, color.b as u32, 255);
        }
        Ok(obj)
    }
}

/// An open annotation handle, closed on drop.
pub(crate) struct Annot<'a> {
    b: &'a dyn PdfiumLibraryBindings,
    h: FPDF_ANNOTATION,
}

impl Drop for Annot<'_> {
    fn drop(&mut self) {
        unsafe { self.b.FPDFPage_CloseAnnot(self.h) }
    }
}

impl<'a> Annot<'a> {
    pub(crate) fn raw(&self) -> FPDF_ANNOTATION {
        self.h
    }

    pub(crate) fn subtype(&self) -> u32 {
        unsafe { self.b.FPDFAnnot_GetSubtype(self.h) as u32 }
    }

    pub(crate) fn rect(&self) -> Option<Rect> {
        let mut r = FS_RECTF { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };
        (unsafe { self.b.FPDFAnnot_GetRect(self.h, &mut r) } != 0)
            .then(|| Rect { left: r.left, bottom: r.bottom, right: r.right, top: r.top }.normalized())
    }

    pub(crate) fn set_rect(&self, r: Rect) -> Result<()> {
        let r = FS_RECTF { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
        self.check(unsafe { self.b.FPDFAnnot_SetRect(self.h, &r) }, "set the annotation's rectangle")
    }

    /// The stroke colour. PDFium only reports it while the annotation has no
    /// appearance stream yet.
    pub(crate) fn color(&self) -> Option<Color> {
        let (mut r, mut g, mut b, mut a) = (0, 0, 0, 0);
        let ok = unsafe {
            self.b.FPDFAnnot_GetColor(
                self.h,
                FPDFANNOT_COLORTYPE_FPDFANNOT_COLORTYPE_Color,
                &mut r,
                &mut g,
                &mut b,
                &mut a,
            )
        };
        (ok != 0).then_some(Color { r: r as u8, g: g as u8, b: b as u8 })
    }

    pub(crate) fn set_color(&self, c: Color) -> Result<()> {
        let ok = unsafe {
            self.b.FPDFAnnot_SetColor(
                self.h,
                FPDFANNOT_COLORTYPE_FPDFANNOT_COLORTYPE_Color,
                c.r as u32,
                c.g as u32,
                c.b as u32,
                255,
            )
        };
        self.check(ok, "set the annotation's colour")
    }

    pub(crate) fn set_border_width(&self, width: f32) -> Result<()> {
        self.check(unsafe { self.b.FPDFAnnot_SetBorder(self.h, 0.0, 0.0, width) }, "set the border width")
    }

    pub(crate) fn set_flags(&self, flags: i32) -> Result<()> {
        self.check(unsafe { self.b.FPDFAnnot_SetFlags(self.h, flags) }, "set the annotation's flags")
    }

    pub(crate) fn string(&self, key: &str) -> Option<String> {
        let len = unsafe { self.b.FPDFAnnot_GetStringValue(self.h, key, std::ptr::null_mut(), 0) };
        if len <= 2 {
            return None;
        }
        let mut buf = vec![0u16; len as usize / 2];
        unsafe { self.b.FPDFAnnot_GetStringValue(self.h, key, buf.as_mut_ptr(), len) };
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end])).filter(|s| !s.is_empty())
    }

    pub(crate) fn set_string(&self, key: &str, value: &str) -> Result<()> {
        self.check(unsafe { self.b.FPDFAnnot_SetStringValue_str(self.h, key, value) }, "set a text value")
    }

    pub(crate) fn add_ink_stroke(&self, points: &[Point]) -> Result<()> {
        let pts: Vec<FS_POINTF> = points.iter().map(|p| FS_POINTF { x: p.x, y: p.y }).collect();
        let index = unsafe { self.b.FPDFAnnot_AddInkStroke(self.h, pts.as_ptr(), pts.len()) };
        if index < 0 {
            return Err(Error::Pdfium("could not add an ink stroke".into()));
        }
        Ok(())
    }

    /// Appends one quadrilateral covering `r`, in the order the PDF spec uses:
    /// top left, top right, bottom left, bottom right.
    pub(crate) fn append_quad(&self, r: Rect) -> Result<()> {
        let q = FS_QUADPOINTSF {
            x1: r.left,
            y1: r.top,
            x2: r.right,
            y2: r.top,
            x3: r.left,
            y3: r.bottom,
            x4: r.right,
            y4: r.bottom,
        };
        self.check(unsafe { self.b.FPDFAnnot_AppendAttachmentPoints(self.h, &q) }, "add a quadrilateral")
    }

    /// Moves `obj` into this annotation's appearance stream. Works for ink and
    /// stamp annotations only.
    pub(crate) fn append_object(&self, mut obj: TextObject<'_>) -> Result<()> {
        let ok = unsafe { self.b.FPDFAnnot_AppendObject(self.h, obj.h) };
        if ok != 0 {
            obj.owned = false;
        }
        self.check(ok, "add text to the annotation")
    }

    fn check(&self, ok: FPDF_BOOL, what: &str) -> Result<()> {
        if ok == 0 { Err(Error::Pdfium(format!("could not {what}"))) } else { Ok(()) }
    }
}

/// A font loaded into the document (`None`: the standard Helvetica). The
/// document keeps what it needs once text uses it.
pub(crate) struct Font<'a> {
    b: &'a dyn PdfiumLibraryBindings,
    h: Option<FPDF_FONT>,
    shaping: Option<std::sync::Arc<crate::fonts::Shaping>>,
}

impl Drop for Font<'_> {
    fn drop(&mut self) {
        if let Some(h) = self.h {
            unsafe { self.b.FPDFFont_Close(h) }
        }
    }
}

/// A page object handle that is not on a page yet (text, image or path).
/// Destroyed on drop unless it was handed over.
pub(crate) type PageObject<'a> = TextObject<'a>;

impl<'a> TextObject<'a> {
    /// Wraps a new, unowned-by-page object.
    pub(crate) fn adopt(b: &'a dyn PdfiumLibraryBindings, h: FPDF_PAGEOBJECT) -> TextObject<'a> {
        TextObject { b, h, owned: true }
    }

    pub(crate) fn raw(&self) -> FPDF_PAGEOBJECT {
        self.h
    }
}

/// A text object that is not on a page yet. Destroyed on drop unless it was
/// handed over.
pub(crate) struct TextObject<'a> {
    b: &'a dyn PdfiumLibraryBindings,
    h: FPDF_PAGEOBJECT,
    owned: bool,
}

impl TextObject<'_> {
    /// Applies the matrix `[a b c d e f]` on top of the current one.
    pub(crate) fn transform(&self, m: [f32; 6]) {
        let [a, b, c, d, e, f] = m.map(f64::from);
        unsafe { self.b.FPDFPageObj_Transform(self.h, a, b, c, d, e, f) }
    }

    pub(crate) fn bounds(&self) -> Option<Rect> {
        let (mut l, mut b, mut r, mut t) = (0.0, 0.0, 0.0, 0.0);
        (unsafe { self.b.FPDFPageObj_GetBounds(self.h, &mut l, &mut b, &mut r, &mut t) } != 0)
            .then_some(Rect { left: l, bottom: b, right: r, top: t })
    }
}

impl Drop for TextObject<'_> {
    fn drop(&mut self) {
        if self.owned {
            unsafe { self.b.FPDFPageObj_Destroy(self.h) }
        }
    }
}

/// Reads a UTF-16LE string from a PDFium "call twice" API: `get(buffer, len)`
/// returns the byte length including the terminator.
pub(crate) fn read_utf16(mut get: impl FnMut(*mut u16, std::ffi::c_ulong) -> std::ffi::c_ulong) -> String {
    let len = get(std::ptr::null_mut(), 0);
    if len <= 2 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize / 2];
    get(buf.as_mut_ptr(), len);
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// A NUL-terminated UTF-16 copy of `s`, for FPDF_WIDESTRING arguments.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The current time as a PDF date string, in UTC.
pub(crate) fn pdf_date_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    pdf_date_at(secs)
}

/// `secs` since 1970 as a PDF date string, in UTC.
pub(crate) fn pdf_date_at(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("D:{year:04}{month:02}{day:02}{:02}{:02}{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_round_trip_as_hex() {
        let c = Color::parse("#1a2B3c").unwrap();
        assert_eq!(c, Color { r: 0x1a, g: 0x2b, b: 0x3c });
        assert_eq!(c.hex(), "#1a2b3c");
        assert_eq!(Color::parse("1a2b3c"), None);
        assert_eq!(Color::parse("#12345"), None);
        assert_eq!(Color::parse("#gg0000"), None);
    }

    #[test]
    fn pdf_dates_parse_back() {
        let date = pdf_date_now();
        let iso = crate::parse_pdf_date(&date).expect("our own dates parse");
        assert!(iso.starts_with("20"), "{iso}");
    }
}
