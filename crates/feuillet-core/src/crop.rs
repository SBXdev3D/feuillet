//! Cropping pages: margins cut from each page's full size (its MediaBox),
//! white borders trimmed automatically, or the whole page shown again.

use pdfium_render::prelude::{PdfColor, PdfPage, PdfRenderConfig};
use serde::{Deserialize, Serialize};

use crate::annotate::with_raw_page;
use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::geometry::{PageGeometry, Rect};
use crate::history::DocState;

/// Smallest side a cropped page may have, in points (a quarter inch).
pub const MIN_CROPPED: f32 = 18.0;
/// Pixels along the longer side when looking for a page's white border.
const TRIM_PIXELS: f32 = 600.0;
/// What counts as ink when trimming: a channel darker than this.
const INK: u8 = 242;

/// How to crop.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Crop {
    /// Show the page less these many points on each side of its full size
    /// (the MediaBox), in unrotated page space (`bottom` is the edge at the
    /// page's y origin). A box drawn on one page applies to others the
    /// same way.
    Margins { left: f32, bottom: f32, right: f32, top: f32 },
    /// Cut each page to its content plus `padding` points.
    Trim { padding: f32 },
    /// Show the whole page (the MediaBox) again.
    Reset,
}

/// A page's geometry and full size, for drawing a crop box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PageBoxes {
    pub geometry: PageGeometry,
    /// The MediaBox in PDF space: the whole page, before any crop.
    pub media: Rect,
}

impl Engine {
    pub fn page_boxes(&self, doc: DocId, page: u32) -> Result<PageBoxes> {
        self.call(move |ws| {
            with_raw_page(ws.doc(doc)?, page, |p, rp| {
                Ok(PageBoxes { geometry: PageGeometry::of(p), media: media_box(&rp)? })
            })
        })
    }

    /// Crops `pages` (zero-based). Pages a trim finds blank are left alone.
    pub fn crop_pages(&self, doc: DocId, pages: Vec<u32>, crop: Crop) -> Result<DocState> {
        if let Crop::Margins { left, bottom, right, top } = crop
            && [left, bottom, right, top].iter().any(|m| !m.is_finite() || *m < 0.0)
        {
            return Err(Error::InvalidRequest("crop margins must be zero or more".into()));
        }
        if let Crop::Trim { padding } = crop
            && !(0.0..=144.0).contains(&padding)
        {
            return Err(Error::InvalidRequest("the trim padding must be between 0 and 144 points".into()));
        }
        self.page_edit(doc, move |d| {
            let count = d.pdf.pages().len() as u32;
            if pages.is_empty() {
                return Err(Error::InvalidRequest("no pages to crop".into()));
            }
            if let Some(&page) = pages.iter().find(|&&p| p >= count) {
                return Err(Error::PageOutOfRange { page, count });
            }
            // Work out every box first, so a page too small fails the
            // whole crop before anything changes.
            let mut boxes = Vec::with_capacity(pages.len());
            for &page in &pages {
                let new = with_raw_page(d, page, |p, rp| {
                    let media = media_box(&rp)?;
                    let now = PageGeometry::of(p).crop;
                    Ok(match crop {
                        Crop::Reset => Some(media),
                        Crop::Margins { left, bottom, right, top } => Some(Rect {
                            left: media.left + left,
                            bottom: media.bottom + bottom,
                            right: media.right - right,
                            top: media.top - top,
                        }),
                        Crop::Trim { padding } => content_box(p)?.map(|r| intersect(r.inflate(padding), now)),
                    })
                })?;
                if let Some(r) = new {
                    if r.right - r.left < MIN_CROPPED || r.top - r.bottom < MIN_CROPPED {
                        return Err(Error::InvalidRequest(format!(
                            "page {} would be smaller than a quarter inch",
                            page + 1
                        )));
                    }
                    boxes.push((page, r));
                }
            }
            for (page, r) in boxes {
                with_raw_page(d, page, |_, rp| {
                    unsafe { rp.b.FPDFPage_SetCropBox(rp.page, r.left, r.bottom, r.right, r.top) };
                    Ok(())
                })?;
            }
            Ok(())
        })
    }

    /// The part of page `page` that isn't white, in PDF space, or `None`
    /// for a blank page.
    pub fn content_box(&self, doc: DocId, page: u32) -> Result<Option<Rect>> {
        self.call(move |ws| with_raw_page(ws.doc(doc)?, page, |p, _| content_box(p)))
    }
}

fn media_box(rp: &crate::ffi::RawPage<'_>) -> Result<Rect> {
    let (mut l, mut b, mut r, mut t) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    if unsafe { rp.b.FPDFPage_GetMediaBox(rp.page, &mut l, &mut b, &mut r, &mut t) } == 0 {
        return Err(Error::Pdfium("the page has no media box".into()));
    }
    Ok(Rect { left: l, bottom: b, right: r, top: t }.normalized())
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let a = a.normalized();
    let b = b.normalized();
    Rect {
        left: a.left.max(b.left),
        bottom: a.bottom.max(b.bottom),
        right: a.right.min(b.right),
        top: a.top.min(b.top),
    }
}

/// Draws the page small and finds the box around everything darker than
/// near-white, annotations and form fields included.
fn content_box(p: &PdfPage<'_>) -> Result<Option<Rect>> {
    let g = PageGeometry::of(p);
    let scale = TRIM_PIXELS / g.width.max(g.height).max(1.0);
    let (w, h) = ((g.width * scale).round().max(1.0) as i32, (g.height * scale).round().max(1.0) as i32);
    let config = PdfRenderConfig::new()
        .set_target_size(w, h)
        .render_annotations(true)
        .render_form_data(true)
        .set_clear_color(PdfColor::WHITE);
    let bitmap = p.render_with_config(&config)?;
    let (width, height) = (bitmap.width() as usize, bitmap.height() as usize);
    // BGRA or RGBA: all three colour channels are checked either way.
    let px = bitmap.as_raw_bytes();
    let stride = px.len() / height.max(1);
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (y, row) in px.chunks_exact(stride).take(height).enumerate() {
        let row = &row[..width * 4];
        // Rows already inside the box only need checking past its sides.
        let ink = |i: usize| row[i * 4] < INK || row[i * 4 + 1] < INK || row[i * 4 + 2] < INK;
        let Some(first) = (0..width).find(|&x| ink(x)) else { continue };
        let last = (first..width).rev().find(|&x| ink(x)).unwrap_or(first);
        x0 = x0.min(first);
        x1 = x1.max(last + 1);
        y0 = y0.min(y);
        y1 = y1.max(y + 1);
    }
    if x0 == usize::MAX {
        return Ok(None);
    }
    // Pixels to view points, then to PDF space.
    let sx = g.width / width as f32;
    let sy = g.height / height as f32;
    let (vx0, vy0) = (x0 as f32 * sx, y0 as f32 * sy);
    let (vx1, vy1) = ((x1 as f32 * sx).min(g.width), (y1 as f32 * sy).min(g.height));
    let (ax, ay) = g.to_pdf(vx0, vy0);
    let (bx, by) = g.to_pdf(vx1, vy1);
    Ok(Some(Rect { left: ax, bottom: ay, right: bx, top: by }.normalized()))
}
