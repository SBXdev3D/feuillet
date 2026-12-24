//! Annotations: list, create, edit and delete.
//!
//! Every annotation Feuillet creates stores the [`AnnotSpec`] it was made from
//! under a private key, so it can be restyled, moved or retyped later by
//! building it again. Annotations from other apps can be moved, retexted and
//! deleted.
//!
//! PDFium draws the appearance of markup, notes, ink and shapes itself. Two
//! kinds need a workaround, because PDFium cannot create line annotations or
//! embed fonts in a free-text appearance:
//! - **Arrows** are ink annotations with two strokes, subject "Arrow".
//! - **Text boxes** are stamp annotations whose appearance holds real text
//!   objects, subject "Text box", with the text in /Contents. Every PDF reader
//!   draws them correctly.

use pdfium_render::prelude::{PdfPage, PdfRenderConfig};
use pdfium_render::raw::*;
use serde::{Deserialize, Serialize};

use crate::document::parse_pdf_date;
use crate::engine::{DocId, Engine, OpenDocument, Workspace};
use crate::error::{Error, Result};
use crate::ffi::{Annot, Color, RawPage, pdf_date_now};
use crate::geometry::{PageGeometry, Point, Rect};
use crate::history::Edited;
use crate::lowlevel;

/// Where Feuillet keeps an annotation's spec, as JSON.
const SPEC_KEY: &str = "FeuilletSpec";
/// Annotation flag: print the annotation with the page.
const FLAG_HIDDEN: i32 = 1 << 1;
const FLAG_PRINT: i32 = 1 << 2;
const FLAG_NO_ZOOM: i32 = 1 << 3;
const FLAG_NO_ROTATE: i32 = 1 << 4;
const MAX_POINTS: usize = 100_000;
const MAX_QUADS: usize = 10_000;
const MAX_TEXT: usize = 10_000;
/// Text box layout, as fractions of the font size.
const TEXT_PAD: f32 = 0.3;
const TEXT_ASCENT: f32 = 0.8;
const TEXT_LINE: f32 = 1.25;
const NOTE_SIZE: f32 = 20.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MarkupStyle {
    Highlight,
    Underline,
    StrikeOut,
    Squiggly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShapeKind {
    Square,
    Circle,
}

/// Everything needed to build one annotation. All coordinates are in PDF space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AnnotSpec {
    /// Highlight, underline, strike-out or squiggly over text; one rectangle per line.
    Markup {
        style: MarkupStyle,
        quads: Vec<Rect>,
        color: Color,
    },
    /// A sticky note; `at` is the icon's top-left corner.
    Note {
        at: Point,
        text: String,
        color: Color,
    },
    /// Text on the page. `at` is the box's top-left corner as displayed; lines
    /// split on `\n`. `rotation` is the page rotation the text was laid out
    /// for, so it reads upright; filled in from the page when left out.
    TextBox {
        at: Point,
        text: String,
        size: f32,
        color: Color,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rotation: Option<u16>,
    },
    /// Freehand strokes.
    Ink {
        strokes: Vec<Vec<Point>>,
        color: Color,
        width: f32,
    },
    /// A rectangle or ellipse inside `rect`.
    Shape {
        shape: ShapeKind,
        rect: Rect,
        color: Color,
        width: f32,
    },
    Arrow {
        from: Point,
        to: Point,
        color: Color,
        width: f32,
    },
    /// A stamp such as APPROVED: bold capitals in a border. `at` is its
    /// top-left corner as displayed.
    Stamp {
        label: String,
        at: Point,
        size: f32,
        color: Color,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rotation: Option<u16>,
    },
    /// A signature image, placed with [`Engine::add_signature`]. The image
    /// lives in the annotation's appearance; the spec keeps where it is.
    Signature {
        rect: Rect,
    },
    /// A distance, perimeter or area with its value drawn on the page.
    /// `value` and `label` are worked out when it is made; `comma` writes
    /// the decimal separator as a comma. `rotation` as for text boxes.
    Measure {
        mode: crate::measure::MeasureMode,
        points: Vec<Point>,
        scale: crate::measure::Scale,
        color: Color,
        width: f32,
        #[serde(default)]
        comma: bool,
        #[serde(default)]
        value: f64,
        #[serde(default)]
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rotation: Option<u16>,
    },
}

/// A change to an existing annotation.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AnnotEdit {
    /// Rebuild from a new spec. Only for annotations Feuillet made.
    Replace { spec: AnnotSpec },
    /// Move by an offset in PDF points.
    Move { dx: f32, dy: f32 },
    /// Change the text of a note or text box, or the comment of anything else.
    SetText { text: String },
}

/// One annotation on a page.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Annotation {
    /// Position in the page's annotation list. Changes when annotations are
    /// added or removed, so list again after every edit.
    pub index: u32,
    /// `highlight`, `underline`, `strikeOut`, `squiggly`, `note`, `textBox`,
    /// `ink`, `square`, `circle`, `arrow`, `freeText`, `stamp`, `line` or `other`.
    pub kind: &'static str,
    /// The PDF /Subtype, for example "Highlight".
    pub subtype: &'static str,
    pub rect: Rect,
    pub color: Option<Color>,
    /// The note text, text box text or comment.
    pub contents: Option<String>,
    /// Who wrote it (/T), when the file says.
    pub author: Option<String>,
    /// The annotation on this page it replies to (/IRT).
    pub reply_to: Option<u32>,
    /// ISO 8601 when it parses.
    pub modified: Option<String>,
    /// Present on annotations Feuillet made: everything needed to edit them.
    pub spec: Option<AnnotSpec>,
}

/// The annotations of one page, with the geometry needed to place them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageAnnotations {
    pub page: u32,
    pub geometry: PageGeometry,
    pub annotations: Vec<Annotation>,
}

/// Pages listed per engine job by [`Engine::all_annotations`], so renders can
/// run in between.
const PAGES_PER_JOB: u32 = 16;

impl Engine {
    pub fn annotations(&self, doc: DocId, page: u32) -> Result<PageAnnotations> {
        self.call(move |ws| page_annotations(ws.doc(doc)?, page))
    }

    /// Every page's annotations, skipping pages that have none.
    pub fn all_annotations(&self, doc: DocId) -> Result<Vec<PageAnnotations>> {
        let count = self.call(move |ws| Ok(ws.doc(doc)?.pdf.pages().len() as u32))?;
        let mut out = Vec::new();
        for start in (0..count).step_by(PAGES_PER_JOB as usize) {
            let end = (start + PAGES_PER_JOB).min(count);
            out.extend(self.call(move |ws| {
                let d = ws.doc(doc)?;
                let mut pages = Vec::new();
                for page in start..end.min(d.pdf.pages().len() as u32) {
                    let listed = page_annotations(d, page)?;
                    if !listed.annotations.is_empty() {
                        pages.push(listed);
                    }
                }
                Ok(pages)
            })?);
        }
        Ok(out)
    }

    /// Adds an annotation and returns its index on the page.
    pub fn add_annotation(&self, doc: DocId, page: u32, spec: AnnotSpec) -> Result<Edited<u32>> {
        spec.validate()?;
        self.call(move |ws| {
            let author = ws.author.clone();
            edit_page(ws, doc, page, move |raw, geometry| {
                let index = create(raw, geometry, spec)?;
                if let Some(author) = author {
                    raw.annot(index)?.set_string("T", &author)?;
                }
                Ok(index)
            })
        })
    }

    /// The name written as the author of annotations and replies added from
    /// now on. `None` or an empty name writes none.
    pub fn set_author(&self, author: Option<String>) -> Result<()> {
        let author = author.map(|a| a.trim().to_string()).filter(|a| !a.is_empty());
        if author.as_ref().is_some_and(|a| a.chars().count() > 200) {
            return Err(Error::InvalidRequest("the name is too long".into()));
        }
        self.call(move |ws| {
            ws.author = author;
            Ok(())
        })
    }

    /// Adds a reply to annotation `parent`: a note linked to it (/IRT) that
    /// readers show in its thread, hidden on the page itself.
    pub fn add_reply(&self, doc: DocId, page: u32, parent: u32, text: String) -> Result<Edited<u32>> {
        check_text(&text)?;
        if text.trim().is_empty() {
            return Err(Error::InvalidRequest("the reply is empty".into()));
        }
        self.call(move |ws| {
            let author = ws.author.clone();
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let index = with_raw_page(d, page, |_, raw| {
                    let p = raw.annot(parent)?;
                    if hidden_from_list(p.subtype()) {
                        return Err(Error::InvalidRequest(format!(
                            "annotation {parent} cannot be replied to"
                        )));
                    }
                    let at = p.rect().unwrap_or_default();
                    drop(p);
                    let a = raw.create_annot(FPDF_ANNOT_TEXT)?;
                    a.set_rect(Rect {
                        left: at.left,
                        top: at.top,
                        right: at.left + NOTE_SIZE,
                        bottom: at.top - NOTE_SIZE,
                    })?;
                    a.set_string("Contents", &text)?;
                    if let Some(author) = &author {
                        a.set_string("T", author)?;
                    }
                    a.set_flags(FLAG_HIDDEN | FLAG_PRINT | FLAG_NO_ZOOM | FLAG_NO_ROTATE)?;
                    let now = pdf_date_now();
                    a.set_string("M", &now)?;
                    a.set_string("CreationDate", &now)?;
                    drop(a);
                    Ok(raw.annot_count() - 1)
                })?;
                lowlevel::apply(d, pdfium, |l| lowlevel::link_reply(l, page, index, parent))?;
                Ok((index, Some(vec![page])))
            })
        })
    }

    /// Changes an annotation and returns its index, which may differ from
    /// `index`: rebuilt annotations move to the top of the page's list.
    pub fn update_annotation(
        &self,
        doc: DocId,
        page: u32,
        index: u32,
        edit: AnnotEdit,
    ) -> Result<Edited<u32>> {
        if let AnnotEdit::Replace { spec } = &edit {
            spec.validate()?;
        }
        if let AnnotEdit::Move { dx, dy } = edit
            && !(dx.is_finite() && dy.is_finite())
        {
            return Err(Error::InvalidRequest("the offset must be finite".into()));
        }
        self.call(move |ws| edit_page(ws, doc, page, move |raw, geometry| update(raw, geometry, index, edit)))
    }

    pub fn delete_annotation(&self, doc: DocId, page: u32, index: u32) -> Result<Edited<()>> {
        self.call(move |ws| {
            edit_page(ws, doc, page, move |raw, _| {
                let annot = raw.annot(index)?;
                if hidden_from_list(annot.subtype()) {
                    return Err(Error::InvalidRequest(format!("annotation {index} cannot be deleted here")));
                }
                drop(annot);
                // Replies go with it, and replies to those.
                let mut gone = vec![index];
                let mut i = 0;
                while i < gone.len() {
                    for other in 0..raw.annot_count() {
                        if !gone.contains(&other)
                            && raw.annot(other).ok().and_then(|a| raw.linked_index(&a, "IRT"))
                                == Some(gone[i])
                        {
                            gone.push(other);
                        }
                    }
                    i += 1;
                }
                gone.sort_unstable_by(|a, b| b.cmp(a));
                for i in gone {
                    raw.remove_annot(i)?;
                }
                Ok(())
            })
        })
    }
}

fn page_annotations(doc: &OpenDocument<'_>, page: u32) -> Result<PageAnnotations> {
    with_raw_page(doc, page, |p, raw| {
        Ok(PageAnnotations { page, geometry: PageGeometry::of(p), annotations: list(&raw) })
    })
}

/// Loads page `index` and runs `f` with its raw handles.
pub(crate) fn with_raw_page<R>(
    doc: &OpenDocument<'_>,
    index: u32,
    f: impl FnOnce(&PdfPage<'_>, RawPage<'_>) -> Result<R>,
) -> Result<R> {
    let pages = doc.pdf.pages();
    let count = pages.len() as u32;
    if index >= count {
        return Err(Error::PageOutOfRange { page: index, count });
    }
    let page = pages.get(index as i32)?;
    let raw = RawPage::new(&doc.pdf, &page);
    f(&page, raw)
}

/// Runs an edit on one page, then has PDFium generate the appearance of any
/// annotation that lacks one, so the saved file shows it in every reader.
fn edit_page<R>(
    ws: &mut Workspace<'_>,
    doc: DocId,
    page: u32,
    f: impl FnOnce(&RawPage<'_>, &PageGeometry) -> Result<R>,
) -> Result<Edited<R>> {
    ws.edit(doc, move |d| {
        let value = with_raw_page(d, page, |p, raw| {
            let value = f(&raw, &PageGeometry::of(p))?;
            generate_appearances(p)?;
            Ok(value)
        })?;
        Ok((value, Some(vec![page])))
    })
}

/// PDFium builds missing appearance streams when it draws a page; a 1 × 1
/// render is enough.
pub(crate) fn generate_appearances(page: &PdfPage<'_>) -> Result<()> {
    let config = PdfRenderConfig::new().set_fixed_size(1, 1).render_annotations(true);
    page.render_with_config(&config)?;
    Ok(())
}

/// Subtypes left out of the list: popups belong to their parent, links and
/// form widgets are not annotations to the user.
fn hidden_from_list(subtype: u32) -> bool {
    matches!(subtype, FPDF_ANNOT_POPUP | FPDF_ANNOT_LINK | FPDF_ANNOT_WIDGET | FPDF_ANNOT_XFAWIDGET)
}

fn list(raw: &RawPage<'_>) -> Vec<Annotation> {
    (0..raw.annot_count())
        .filter_map(|index| {
            let annot = raw.annot(index).ok()?;
            let subtype = annot.subtype();
            if hidden_from_list(subtype) {
                return None;
            }
            let spec: Option<AnnotSpec> =
                annot.string(SPEC_KEY).and_then(|json| serde_json::from_str(&json).ok());
            let kind = match &spec {
                Some(spec) => spec.kind_name(),
                None => kind_of(subtype),
            };
            Some(Annotation {
                index,
                kind,
                subtype: subtype_name(subtype),
                rect: annot.rect()?,
                color: spec.as_ref().map(AnnotSpec::color).or_else(|| annot.color()),
                contents: annot.string("Contents"),
                author: annot.string("T").filter(|t| !t.trim().is_empty()),
                reply_to: raw.linked_index(&annot, "IRT"),
                modified: annot.string("M").map(|raw| parse_pdf_date(&raw).unwrap_or(raw)),
                spec,
            })
        })
        .collect()
}

fn create(raw: &RawPage<'_>, geometry: &PageGeometry, mut spec: AnnotSpec) -> Result<u32> {
    if let AnnotSpec::TextBox { rotation, .. }
    | AnnotSpec::Stamp { rotation, .. }
    | AnnotSpec::Measure { rotation, .. } = &mut spec
    {
        rotation.get_or_insert(geometry.rotation);
    }
    if let AnnotSpec::Measure { mode, points, scale, comma, value, label, .. } = &mut spec {
        *value = crate::measure::measure(*mode, points, scale);
        *label = crate::measure::format_measure(*mode, *value, &scale.unit, *comma);
    }
    let annot = match &spec {
        AnnotSpec::Markup { style, quads, color } => {
            let subtype = match style {
                MarkupStyle::Highlight => FPDF_ANNOT_HIGHLIGHT,
                MarkupStyle::Underline => FPDF_ANNOT_UNDERLINE,
                MarkupStyle::StrikeOut => FPDF_ANNOT_STRIKEOUT,
                MarkupStyle::Squiggly => FPDF_ANNOT_SQUIGGLY,
            };
            let a = raw.create_annot(subtype)?;
            for q in quads {
                a.append_quad(q.normalized())?;
            }
            a.set_rect(union(quads.iter().map(|q| q.normalized())))?;
            a.set_color(*color)?;
            a
        }
        AnnotSpec::Note { at, text, color } => {
            let a = raw.create_annot(FPDF_ANNOT_TEXT)?;
            a.set_rect(Rect { left: at.x, bottom: at.y - NOTE_SIZE, right: at.x + NOTE_SIZE, top: at.y })?;
            a.set_color(*color)?;
            a.set_string("Contents", text)?;
            a
        }
        AnnotSpec::TextBox { at, text, size, color, rotation } => {
            let a = raw.create_annot(FPDF_ANNOT_STAMP)?;
            text_box(raw, &a, *at, text, *size, *color, rotation.unwrap_or(0))?;
            a.set_string("Contents", text)?;
            a.set_string("Subj", "Text box")?;
            a
        }
        AnnotSpec::Ink { strokes, color, width } => {
            let a = raw.create_annot(FPDF_ANNOT_INK)?;
            ink(&a, strokes, *color, *width)?;
            a
        }
        AnnotSpec::Arrow { from, to, color, width } => {
            let a = raw.create_annot(FPDF_ANNOT_INK)?;
            ink(&a, &arrow_strokes(*from, *to, *width), *color, *width)?;
            a.set_string("Subj", "Arrow")?;
            a
        }
        AnnotSpec::Stamp { label, at, size, color, rotation } => {
            let a = raw.create_annot(FPDF_ANNOT_STAMP)?;
            stamp(raw, &a, label, *at, *size, *color, rotation.unwrap_or(0))?;
            a.set_string("Contents", label)?;
            a.set_string("Subj", "Stamp")?;
            a
        }
        AnnotSpec::Signature { .. } => {
            return Err(Error::InvalidRequest("signatures are placed with their image".into()));
        }
        AnnotSpec::Measure { mode, points, color, width, label, rotation, .. } => {
            let a = raw.create_annot(FPDF_ANNOT_STAMP)?;
            crate::measure::draw(raw, &a, *mode, points, label, *color, *width, rotation.unwrap_or(0))?;
            a.set_string("Contents", label)?;
            a.set_string("Subj", "Measurement")?;
            a
        }
        AnnotSpec::Shape { shape, rect, color, width } => {
            let subtype = match shape {
                ShapeKind::Square => FPDF_ANNOT_SQUARE,
                ShapeKind::Circle => FPDF_ANNOT_CIRCLE,
            };
            let a = raw.create_annot(subtype)?;
            a.set_rect(rect.normalized())?;
            a.set_color(*color)?;
            a.set_border_width(*width)?;
            a
        }
    };
    finish(&annot, &spec)?;
    drop(annot);
    Ok(raw.annot_count() - 1)
}

/// Print flag, dates and the spec, on a new annotation.
fn finish(annot: &Annot<'_>, spec: &AnnotSpec) -> Result<()> {
    annot.set_flags(FLAG_PRINT)?;
    let now = pdf_date_now();
    annot.set_string("M", &now)?;
    annot.set_string("CreationDate", &now)?;
    let json = serde_json::to_string(spec).map_err(|e| Error::Pdfium(e.to_string()))?;
    annot.set_string(SPEC_KEY, &json)
}

fn update(raw: &RawPage<'_>, geometry: &PageGeometry, index: u32, edit: AnnotEdit) -> Result<u32> {
    let annot = raw.annot(index)?;
    if hidden_from_list(annot.subtype()) {
        return Err(Error::InvalidRequest(format!("annotation {index} cannot be edited here")));
    }
    let spec: Option<AnnotSpec> = annot.string(SPEC_KEY).and_then(|json| serde_json::from_str(&json).ok());

    if let Some(AnnotSpec::Signature { rect }) = &spec {
        let AnnotEdit::Move { dx, dy } = edit else {
            if let AnnotEdit::SetText { text } = edit {
                check_text(&text)?;
                annot.set_string("Contents", &text)?;
                return Ok(index);
            }
            return Err(Error::InvalidRequest("a signature can only be moved".into()));
        };
        // Readers map the appearance's box onto the annotation's rectangle,
        // so moving the rectangle moves the image; nothing is rebuilt.
        let moved = rect.translate(dx, dy);
        annot.set_rect(moved)?;
        let json = serde_json::to_string(&AnnotSpec::Signature { rect: moved })
            .map_err(|e| Error::Pdfium(e.to_string()))?;
        annot.set_string(SPEC_KEY, &json)?;
        annot.set_string("M", &pdf_date_now())?;
        return Ok(index);
    }
    let new_spec = match (edit, spec) {
        (AnnotEdit::Replace { spec }, Some(_)) => spec,
        (AnnotEdit::Replace { .. }, None) => {
            return Err(Error::InvalidRequest("only annotations made in Feuillet can be restyled".into()));
        }
        (AnnotEdit::Move { dx, dy }, Some(spec)) => spec.translated(dx, dy),
        (AnnotEdit::Move { dx, dy }, None) => {
            let rect = annot.rect().ok_or_else(|| Error::Pdfium("the annotation has no rectangle".into()))?;
            annot.set_rect(rect.translate(dx, dy))?;
            annot.set_string("M", &pdf_date_now())?;
            return Ok(index);
        }
        (AnnotEdit::SetText { text }, Some(spec)) if spec.has_text() => spec.with_text(text),
        (AnnotEdit::SetText { text }, _) => {
            check_text(&text)?;
            annot.set_string("Contents", &text)?;
            annot.set_string("M", &pdf_date_now())?;
            return Ok(index);
        }
    };
    new_spec.validate()?;
    // Keep the comment of a rebuilt markup or shape.
    let comment = annot.string("Contents").filter(|_| !new_spec.has_text());
    drop(annot);
    raw.remove_annot(index)?;
    let new_index = create(raw, geometry, new_spec)?;
    if let Some(comment) = comment {
        raw.annot(new_index)?.set_string("Contents", &comment)?;
    }
    Ok(new_index)
}

fn ink(a: &Annot<'_>, strokes: &[Vec<Point>], color: Color, width: f32) -> Result<()> {
    for stroke in strokes {
        // A single click still leaves a dot.
        if let [p] = stroke.as_slice() {
            a.add_ink_stroke(&[*p, p.translate(0.01, 0.0)])?;
        } else {
            a.add_ink_stroke(stroke)?;
        }
    }
    let bounds = Rect::around(strokes.iter().flatten().copied())
        .ok_or_else(|| Error::InvalidRequest("ink needs at least one point".into()))?;
    a.set_rect(bounds.inflate(width / 2.0 + 1.0))?;
    a.set_color(color)?;
    a.set_border_width(width)
}

/// The shaft, then the head as one stroke through the tip.
fn arrow_strokes(from: Point, to: Point, width: f32) -> Vec<Vec<Point>> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let (ux, uy) = (dx / len, dy / len);
    let head = (width * 4.0).max(8.0).min(len * 0.6);
    let wing = |sign: f32| {
        // 30° either side of the shaft, pointing back from the tip.
        let (c, s) = (0.866_f32, 0.5_f32 * sign);
        let (bx, by) = (-(ux * c - uy * s), -(ux * s + uy * c));
        Point { x: to.x + bx * head, y: to.y + by * head }
    };
    vec![vec![from, to], vec![wing(1.0), to, wing(-1.0)]]
}

/// Bold capitals in a border, its top-left corner at `at` as displayed.
fn stamp(
    raw: &RawPage<'_>,
    a: &Annot<'_>,
    label: &str,
    at: Point,
    size: f32,
    color: Color,
    rotation: u16,
) -> Result<()> {
    // Helvetica Bold when the label is in WinAnsi; otherwise an installed
    // font that has its characters (a stamp in Japanese, say).
    let label = label.trim().to_uppercase();
    let text = match crate::fonts::pick(&label)? {
        crate::fonts::FontChoice::Standard => raw.new_text("Helvetica-Bold", size, &label, color)?,
        choice => raw.new_text_in(&raw.font(&choice)?, size, &label, color)?,
    };
    let tw = text.bounds().map_or(size * label.len() as f32 * 0.6, |b| b.right - b.left);
    let (pad_x, pad_y) = (size * 0.45, size * 0.3);
    let line = (size / 10.0).clamp(1.0, 6.0);
    let (w, h) = (tw + 2.0 * pad_x, size * 0.72 + 2.0 * pad_y);
    let theta = (rotation as f32).to_radians();
    let (cos, sin) = (theta.cos().round(), theta.sin().round());
    let place = |x: f32, y: f32| Point { x: at.x + x * cos - y * sin, y: at.y + x * sin + y * cos };
    // Text baseline, then the border, in the stamp's upright coordinates
    // (origin top-left, y up).
    let base = place(pad_x, -(pad_y + size * 0.72));
    text.transform([cos, sin, -sin, cos, base.x, base.y]);
    let b = raw.b;
    let half = line / 2.0;
    let border = crate::ffi::PageObject::adopt(b, unsafe {
        b.FPDFPageObj_CreateNewRect(half, -h + half, w - line, h - line)
    });
    unsafe {
        b.FPDFPageObj_SetStrokeColor(border.raw(), color.r as u32, color.g as u32, color.b as u32, 255);
        b.FPDFPageObj_SetStrokeWidth(border.raw(), line);
        b.FPDFPath_SetDrawMode(border.raw(), 0, 1);
    }
    border.transform([cos, sin, -sin, cos, at.x, at.y]);
    let corners = [place(0.0, 0.0), place(w, 0.0), place(0.0, -h), place(w, -h)];
    a.set_rect(Rect::around(corners).expect("four corners"))?;
    a.append_object(border)?;
    a.append_object(text)
}

impl Engine {
    /// Places a signature image (PNG, JPEG, GIF or WebP; transparency kept)
    /// centred in `rect`, upright as the page is shown. It is an annotation:
    /// it can be moved or deleted, and flattening makes it part of the page.
    pub fn add_signature(&self, doc: DocId, page: u32, rect: Rect, image: Vec<u8>) -> Result<Edited<u32>> {
        let rect = rect.normalized();
        AnnotSpec::Signature { rect }.validate()?;
        let format = image::guess_format(&image).map_err(|_| {
            Error::InvalidRequest("the signature is not a PNG, JPEG, GIF or WebP image".into())
        })?;
        let decoded = crate::content::decode(&image, format)?;
        self.call(move |ws| {
            edit_page(ws, doc, page, move |raw, geometry| {
                let obj =
                    crate::ffi::PageObject::adopt(raw.b, unsafe { raw.b.FPDFPageObj_NewImageObj(raw.doc) });
                let (pw, ph) = crate::content::set_bitmap(raw, &obj, &decoded)?;
                let placed = crate::content::place_image(obj.raw(), raw, rect, geometry.rotation, pw, ph);
                let a = raw.create_annot(FPDF_ANNOT_STAMP)?;
                a.set_rect(placed)?;
                a.append_object(obj)?;
                a.set_string("Subj", "Signature")?;
                finish(&a, &AnnotSpec::Signature { rect: placed })?;
                drop(a);
                Ok(raw.annot_count() - 1)
            })
        })
    }
}

/// Lays out `text` from `at` (top-left as displayed) and puts the text objects
/// in the stamp's appearance.
fn text_box(
    raw: &RawPage<'_>,
    a: &Annot<'_>,
    at: Point,
    text: &str,
    size: f32,
    color: Color,
    rotation: u16,
) -> Result<()> {
    let (objects, rect) = layout_text(raw, at, text, size, color, rotation)?;
    a.set_rect(rect)?;
    for obj in objects {
        a.append_object(obj)?;
    }
    Ok(())
}

/// Lays out `text` as one text object per line, its top-left corner at `at`,
/// turned by `rotation` so it reads upright on a page with that /Rotate.
/// Returns the objects and the box around them, padding included.
pub(crate) fn layout_text<'a>(
    raw: &RawPage<'a>,
    at: Point,
    text: &str,
    size: f32,
    color: Color,
    rotation: u16,
) -> Result<(Vec<crate::ffi::TextObject<'a>>, Rect)> {
    let font = raw.font(&crate::fonts::pick(text)?)?;
    let theta = (rotation as f32).to_radians();
    let (cos, sin) = (theta.cos().round(), theta.sin().round());
    let place = |x: f32, y: f32| Point { x: at.x + x * cos - y * sin, y: at.y + x * sin + y * cos };

    let pad = size * TEXT_PAD;
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let mut objects = Vec::new();
    let mut width: f32 = 0.0;
    for (i, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let obj = raw.new_text_in(&font, size, line, color)?;
        if let Some(b) = obj.bounds() {
            width = width.max(b.right - b.left);
        }
        // Baseline of line i, in the box's own upright coordinates.
        let origin = place(pad, -(pad + size * TEXT_ASCENT + i as f32 * size * TEXT_LINE));
        obj.transform([cos, sin, -sin, cos, origin.x, origin.y]);
        objects.push(obj);
    }
    let height = pad * 2.0 + size * TEXT_ASCENT + (lines.len() - 1) as f32 * size * TEXT_LINE + size * 0.25;
    let width = width + pad * 2.0;
    let corners = [place(0.0, 0.0), place(width, 0.0), place(0.0, -height), place(width, -height)];
    let rect = Rect::around(corners).expect("four corners");
    Ok((objects, rect))
}

fn union(rects: impl Iterator<Item = Rect>) -> Rect {
    rects.reduce(Rect::union).unwrap_or(Rect { left: 0.0, bottom: 0.0, right: 0.0, top: 0.0 })
}

pub(crate) fn check_text(text: &str) -> Result<()> {
    if text.chars().count() > MAX_TEXT {
        return Err(Error::InvalidRequest(format!("text is limited to {MAX_TEXT} characters")));
    }
    Ok(())
}

fn kind_of(subtype: u32) -> &'static str {
    match subtype {
        FPDF_ANNOT_HIGHLIGHT => "highlight",
        FPDF_ANNOT_UNDERLINE => "underline",
        FPDF_ANNOT_STRIKEOUT => "strikeOut",
        FPDF_ANNOT_SQUIGGLY => "squiggly",
        FPDF_ANNOT_TEXT => "note",
        FPDF_ANNOT_FREETEXT => "freeText",
        FPDF_ANNOT_INK => "ink",
        FPDF_ANNOT_SQUARE => "square",
        FPDF_ANNOT_CIRCLE => "circle",
        FPDF_ANNOT_LINE => "line",
        FPDF_ANNOT_STAMP => "stamp",
        _ => "other",
    }
}

fn subtype_name(subtype: u32) -> &'static str {
    match subtype {
        FPDF_ANNOT_TEXT => "Text",
        FPDF_ANNOT_LINK => "Link",
        FPDF_ANNOT_FREETEXT => "FreeText",
        FPDF_ANNOT_LINE => "Line",
        FPDF_ANNOT_SQUARE => "Square",
        FPDF_ANNOT_CIRCLE => "Circle",
        FPDF_ANNOT_POLYGON => "Polygon",
        FPDF_ANNOT_POLYLINE => "PolyLine",
        FPDF_ANNOT_HIGHLIGHT => "Highlight",
        FPDF_ANNOT_UNDERLINE => "Underline",
        FPDF_ANNOT_SQUIGGLY => "Squiggly",
        FPDF_ANNOT_STRIKEOUT => "StrikeOut",
        FPDF_ANNOT_STAMP => "Stamp",
        FPDF_ANNOT_CARET => "Caret",
        FPDF_ANNOT_INK => "Ink",
        FPDF_ANNOT_POPUP => "Popup",
        FPDF_ANNOT_FILEATTACHMENT => "FileAttachment",
        FPDF_ANNOT_SOUND => "Sound",
        FPDF_ANNOT_MOVIE => "Movie",
        FPDF_ANNOT_WIDGET => "Widget",
        FPDF_ANNOT_SCREEN => "Screen",
        FPDF_ANNOT_PRINTERMARK => "PrinterMark",
        FPDF_ANNOT_TRAPNET => "TrapNet",
        FPDF_ANNOT_WATERMARK => "Watermark",
        FPDF_ANNOT_THREED => "3D",
        FPDF_ANNOT_RICHMEDIA => "RichMedia",
        FPDF_ANNOT_XFAWIDGET => "XFAWidget",
        FPDF_ANNOT_REDACT => "Redact",
        _ => "Unknown",
    }
}

impl AnnotSpec {
    fn kind_name(&self) -> &'static str {
        match self {
            AnnotSpec::Markup { style: MarkupStyle::Highlight, .. } => "highlight",
            AnnotSpec::Markup { style: MarkupStyle::Underline, .. } => "underline",
            AnnotSpec::Markup { style: MarkupStyle::StrikeOut, .. } => "strikeOut",
            AnnotSpec::Markup { style: MarkupStyle::Squiggly, .. } => "squiggly",
            AnnotSpec::Note { .. } => "note",
            AnnotSpec::TextBox { .. } => "textBox",
            AnnotSpec::Ink { .. } => "ink",
            AnnotSpec::Shape { shape: ShapeKind::Square, .. } => "square",
            AnnotSpec::Shape { shape: ShapeKind::Circle, .. } => "circle",
            AnnotSpec::Arrow { .. } => "arrow",
            AnnotSpec::Stamp { .. } => "stamp",
            AnnotSpec::Signature { .. } => "signature",
            AnnotSpec::Measure { .. } => "measure",
        }
    }

    pub fn color(&self) -> Color {
        match self {
            AnnotSpec::Markup { color, .. }
            | AnnotSpec::Note { color, .. }
            | AnnotSpec::TextBox { color, .. }
            | AnnotSpec::Ink { color, .. }
            | AnnotSpec::Shape { color, .. }
            | AnnotSpec::Arrow { color, .. }
            | AnnotSpec::Stamp { color, .. }
            | AnnotSpec::Measure { color, .. } => *color,
            AnnotSpec::Signature { .. } => Color { r: 0, g: 0, b: 0 },
        }
    }

    fn has_text(&self) -> bool {
        matches!(self, AnnotSpec::Note { .. } | AnnotSpec::TextBox { .. })
    }

    fn with_text(self, new: String) -> AnnotSpec {
        match self {
            AnnotSpec::Note { at, color, .. } => AnnotSpec::Note { at, text: new, color },
            AnnotSpec::TextBox { at, size, color, rotation, .. } => {
                AnnotSpec::TextBox { at, text: new, size, color, rotation }
            }
            other => other,
        }
    }

    pub fn translated(self, dx: f32, dy: f32) -> AnnotSpec {
        let p = |p: Point| p.translate(dx, dy);
        match self {
            AnnotSpec::Markup { style, quads, color } => AnnotSpec::Markup {
                style,
                quads: quads.into_iter().map(|q| q.translate(dx, dy)).collect(),
                color,
            },
            AnnotSpec::Note { at, text, color } => AnnotSpec::Note { at: p(at), text, color },
            AnnotSpec::TextBox { at, text, size, color, rotation } => {
                AnnotSpec::TextBox { at: p(at), text, size, color, rotation }
            }
            AnnotSpec::Ink { strokes, color, width } => AnnotSpec::Ink {
                strokes: strokes.into_iter().map(|s| s.into_iter().map(p).collect()).collect(),
                color,
                width,
            },
            AnnotSpec::Shape { shape, rect, color, width } => {
                AnnotSpec::Shape { shape, rect: rect.translate(dx, dy), color, width }
            }
            AnnotSpec::Arrow { from, to, color, width } => {
                AnnotSpec::Arrow { from: p(from), to: p(to), color, width }
            }
            AnnotSpec::Stamp { label, at, size, color, rotation } => {
                AnnotSpec::Stamp { label, at: p(at), size, color, rotation }
            }
            AnnotSpec::Signature { rect } => AnnotSpec::Signature { rect: rect.translate(dx, dy) },
            AnnotSpec::Measure { mode, points, scale, color, width, comma, value, label, rotation } => {
                AnnotSpec::Measure {
                    mode,
                    points: points.into_iter().map(p).collect(),
                    scale,
                    color,
                    width,
                    comma,
                    value,
                    label,
                    rotation,
                }
            }
        }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        let bad = |what: &str| Err(Error::InvalidRequest(what.to_string()));
        let finite = |p: &Point| p.x.is_finite() && p.y.is_finite();
        let width_ok = |w: f32| w.is_finite() && (0.1..=100.0).contains(&w);
        match self {
            AnnotSpec::Markup { quads, .. } => {
                if quads.is_empty() || quads.len() > MAX_QUADS {
                    return bad("markup needs between 1 and 10000 rectangles");
                }
                if !quads.iter().all(Rect::is_finite) {
                    return bad("markup rectangles must be finite");
                }
            }
            AnnotSpec::Note { at, text, .. } => {
                if !finite(at) {
                    return bad("the note position must be finite");
                }
                check_text(text)?;
            }
            AnnotSpec::TextBox { at, text, size, rotation, .. } => {
                if !finite(at) {
                    return bad("the text position must be finite");
                }
                if text.trim().is_empty() {
                    return bad("a text box needs some text");
                }
                check_text(text)?;
                if !(size.is_finite() && (1.0..=400.0).contains(size)) {
                    return bad("the font size must be between 1 and 400");
                }
                if rotation.is_some_and(|r| r % 90 != 0 || r >= 360) {
                    return bad("rotation must be 0, 90, 180 or 270");
                }
            }
            AnnotSpec::Ink { strokes, width, .. } => {
                let points: usize = strokes.iter().map(Vec::len).sum();
                if points == 0 || points > MAX_POINTS || strokes.iter().any(Vec::is_empty) {
                    return bad("ink needs between 1 and 100000 points, and no empty strokes");
                }
                if !strokes.iter().flatten().all(finite) {
                    return bad("ink points must be finite");
                }
                if !width_ok(*width) {
                    return bad("the stroke width must be between 0.1 and 100");
                }
            }
            AnnotSpec::Shape { rect, width, .. } => {
                let r = rect.normalized();
                if !r.is_finite() || r.right - r.left < 1.0 || r.top - r.bottom < 1.0 {
                    return bad("a shape needs a finite rectangle at least 1 point wide and high");
                }
                if !width_ok(*width) {
                    return bad("the stroke width must be between 0.1 and 100");
                }
            }
            AnnotSpec::Stamp { label, at, size, rotation, .. } => {
                if !finite(at) || label.trim().is_empty() || label.chars().count() > 60 {
                    return bad("a stamp needs a position and 1 to 60 characters");
                }
                if !(size.is_finite() && (4.0..=200.0).contains(size)) {
                    return bad("the stamp size must be between 4 and 200");
                }
                if rotation.is_some_and(|r| r % 90 != 0 || r >= 360) {
                    return bad("rotation must be 0, 90, 180 or 270");
                }
            }
            AnnotSpec::Signature { rect } => {
                let r = rect.normalized();
                if !r.is_finite() || r.right - r.left < 1.0 || r.top - r.bottom < 1.0 {
                    return bad("a signature needs a finite rectangle at least 1 point wide and high");
                }
            }
            AnnotSpec::Arrow { from, to, width, .. } => {
                if !finite(from) || !finite(to) {
                    return bad("arrow ends must be finite");
                }
                if !width_ok(*width) {
                    return bad("the stroke width must be between 0.1 and 100");
                }
            }
            AnnotSpec::Measure { mode, points, scale, width, rotation, .. } => {
                crate::measure::check_points(*mode, points)?;
                scale.check()?;
                if !width_ok(*width) {
                    return bad("the stroke width must be between 0.1 and 100");
                }
                if rotation.is_some_and(|r| r % 90 != 0 || r >= 360) {
                    return bad("rotation must be 0, 90, 180 or 270");
                }
            }
        }
        Ok(())
    }
}
