//! OCR: recognizing the text in page images, and laying it over the page as
//! invisible text, so scanned pages can be searched, selected and copied.
//!
//! Recognition ([`OcrModels`]) runs on the caller's thread with `ocrs`, not
//! on the engine's: a long job never holds up rendering or edits. The engine
//! renders the pages for it ([`Engine::ocr_image`]) and writes the result
//! ([`Engine::add_text_layer`]).

use std::path::Path;

use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};
use pdfium_render::prelude::{PdfColor, PdfRenderConfig};
use pdfium_render::raw::FPDF_TEXT_RENDERMODE_FPDF_TEXTRENDERMODE_INVISIBLE as INVISIBLE;
use serde::{Deserialize, Serialize};

use crate::annotate::with_raw_page;
use crate::content;
use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::ffi::{Color, Font, RawPage};
use crate::fonts;
use crate::geometry::{PageGeometry, ViewRect};
use crate::history::Edited;

/// Pixels per point for recognition: 200 dpi.
pub const OCR_SCALE: f32 = 200.0 / 72.0;
/// Marked-content tag on recognized text, so it can be told apart.
const TAG: &str = "FeuilletOCR";

/// The recognition models, loaded once and reused.
pub struct OcrModels {
    engine: OcrEngine,
}

/// A recognized word, in the page's view space (points from the top-left
/// corner as displayed).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcrWord {
    pub text: String,
    pub rect: ViewRect,
}

/// A page rendered for recognition.
pub struct OcrImage {
    pub rgb: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Pixels per point.
    pub scale: f32,
}

impl OcrModels {
    pub fn load(detection: &Path, recognition: &Path) -> Result<OcrModels> {
        let load = |p: &Path| {
            rten::Model::load_file(p)
                .map_err(|e| Error::InvalidRequest(format!("could not load {}: {e}", p.display())))
        };
        let params = OcrEngineParams {
            detection_model: Some(load(detection)?),
            recognition_model: Some(load(recognition)?),
            ..Default::default()
        };
        let engine = OcrEngine::new(params).map_err(|e| Error::Pdfium(format!("OCR: {e}")))?;
        Ok(OcrModels { engine })
    }

    /// The words in `image`, in reading order.
    pub fn recognize(&self, image: &OcrImage) -> Result<Vec<OcrWord>> {
        let fail = |e: &dyn std::fmt::Display| Error::Pdfium(format!("OCR: {e}"));
        let source =
            ImageSource::from_bytes(&image.rgb, (image.width, image.height)).map_err(|e| fail(&e))?;
        let input = self.engine.prepare_input(source).map_err(|e| fail(&e))?;
        let words = self.engine.detect_words(&input).map_err(|e| fail(&e))?;
        let lines = self.engine.find_text_lines(&input, &words);
        let lines = self.engine.recognize_text(&input, &lines).map_err(|e| fail(&e))?;
        let s = image.scale;
        let mut out = Vec::new();
        for line in lines.iter().flatten() {
            for word in line.words() {
                let text: String = word.chars().iter().map(|c| c.char).collect();
                if text.trim().is_empty() {
                    continue;
                }
                let r = word.bounding_rect();
                let rect = ViewRect {
                    x: r.left() as f32 / s,
                    y: r.top() as f32 / s,
                    width: (r.right() - r.left()).max(1) as f32 / s,
                    height: (r.bottom() - r.top()).max(1) as f32 / s,
                };
                out.push(OcrWord { text, rect });
            }
        }
        Ok(out)
    }
}

impl Engine {
    /// Page `page` as displayed, without annotations or form fields, as RGB
    /// at [`OCR_SCALE`].
    pub fn ocr_image(&self, doc: DocId, page: u32) -> Result<OcrImage> {
        self.call(move |ws| {
            with_raw_page(ws.doc(doc)?, page, |p, _| {
                let g = PageGeometry::of(p);
                let (w, h) = ((g.width * OCR_SCALE).round() as i32, (g.height * OCR_SCALE).round() as i32);
                let config = PdfRenderConfig::new()
                    .set_target_size(w, h)
                    .render_annotations(false)
                    .render_form_data(false)
                    .set_clear_color(PdfColor::WHITE);
                let bitmap = p.render_with_config(&config)?;
                let (width, height) = (bitmap.width() as u32, bitmap.height() as u32);
                let rgba = bitmap.as_rgba_bytes();
                let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                Ok(OcrImage { rgb, width, height, scale: width as f32 / g.width })
            })
        })
    }

    /// Whether `page` already has text that can be selected.
    pub fn page_has_text(&self, doc: DocId, page: u32) -> Result<bool> {
        self.call(move |ws| {
            with_raw_page(ws.doc(doc)?, page, |p, raw| {
                let g = PageGeometry::of(p);
                Ok(content::chars_in(&raw, g.crop) > 0)
            })
        })
    }

    /// Lays recognized words over their pages as invisible text, all in one
    /// edit. Returns how many words were written.
    pub fn add_text_layer(&self, doc: DocId, pages: Vec<(u32, Vec<OcrWord>)>) -> Result<Edited<u32>> {
        let pages: Vec<(u32, Vec<OcrWord>)> = pages.into_iter().filter(|(_, w)| !w.is_empty()).collect();
        for (_, words) in &pages {
            for w in words {
                let r = &w.rect;
                if ![r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite())
                    || w.text.chars().count() > 500
                {
                    return Err(Error::InvalidRequest("a recognized word is not valid".into()));
                }
            }
        }
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let list: Vec<u32> = pages.iter().map(|(p, _)| *p).collect();
                let count = d.pdf.pages().len() as u32;
                if let Some(&page) = list.iter().find(|&&p| p >= count) {
                    return Err(Error::PageOutOfRange { page, count });
                }
                let written = content::change_pages(d, pdfium, &list, |page, p, raw| {
                    let g = PageGeometry::of(p);
                    let words = &pages.iter().find(|(i, _)| *i == page).expect("listed page").1;
                    let fonts = PageFonts::new(raw, words);
                    let mut n = 0;
                    for w in words {
                        if place(raw, &g, w, &fonts)? {
                            n += 1;
                        }
                    }
                    Ok(n)
                })?;
                Ok((written.iter().sum(), Some(list)))
            })
        })
    }
}

/// The fonts for one page's words: Helvetica for the Latin alphabet, and
/// one installed font, embedded once, for every word in other scripts.
struct PageFonts<'a> {
    other: Option<Font<'a>>,
}

impl<'a> PageFonts<'a> {
    fn new(raw: &RawPage<'a>, words: &[OcrWord]) -> PageFonts<'a> {
        let others: Vec<&str> =
            words.iter().map(|w| w.text.as_str()).filter(|t| !t.chars().all(fonts::win_ansi)).collect();
        let other = if others.is_empty() {
            None
        } else {
            // A word no installed font can draw is left out (see `place`).
            fonts::pick(&others.join(" ")).ok().and_then(|choice| raw.font(&choice).ok())
        };
        PageFonts { other }
    }
}

/// Writes `w` as an invisible text object filling its box. Returns false
/// when the word was left out: too small, or in a script no font has.
fn place(raw: &RawPage<'_>, g: &PageGeometry, w: &OcrWord, fonts: &PageFonts<'_>) -> Result<bool> {
    let r = &w.rect;
    if r.width < 0.5 || r.height < 0.5 {
        return Ok(false);
    }
    // Helvetica spans about 0.93 of its size from descender to ascender;
    // close enough for other fonts, as the text is stretched to the box.
    let size = (r.height / 0.93).clamp(1.0, 400.0);
    let black = Color { r: 0, g: 0, b: 0 };
    let text = if w.text.chars().all(fonts::win_ansi) {
        raw.new_text("Helvetica", size, &w.text, black)?
    } else if let Some(font) = &fonts.other {
        raw.new_text_in(font, size, &w.text, black)?
    } else {
        return Ok(false);
    };
    let natural = text.bounds().map(|b| b.right - b.left).filter(|w| *w > 0.01).unwrap_or(size * 0.5);
    let sx = (r.width / natural).clamp(0.05, 20.0);
    // The baseline's left end, as displayed, then in PDF space; the text runs
    // along the displayed x axis.
    let (bx, by) = g.to_pdf(r.x, r.y + r.height - 0.207 * size);
    let theta = (g.rotation as f32).to_radians();
    let (cos, sin) = (theta.cos().round(), theta.sin().round());
    text.transform([sx * cos, sx * sin, -sin, cos, bx, by]);
    let b = raw.b;
    unsafe {
        b.FPDFTextObj_SetTextRenderMode(text.raw(), INVISIBLE);
        b.FPDFPageObj_AddMark(text.raw(), TAG);
    }
    raw.insert(text, None)?;
    Ok(true)
}
