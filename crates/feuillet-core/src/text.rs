//! Text runs with positions, for the selectable text layer over each page.

use serde::Serialize;

use crate::engine::{DocId, Engine, Workspace};
use crate::error::{Error, Result};
use crate::geometry::{PageGeometry, Rect, ViewRect};

/// A stretch of text on one line, with its bounding box in PDF space.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextRun {
    pub text: String,
    pub rect: Rect,
}

/// The text of one page, plus the geometry needed to place it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageText {
    pub page: u32,
    pub geometry: PageGeometry,
    pub runs: Vec<TextRun>,
}

/// One word, in reading order, with its box in view space (points, top-left
/// origin, after rotation): what Read Aloud highlights as it speaks.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WordBox {
    pub text: String,
    pub rect: ViewRect,
}

impl Engine {
    /// The words of one page, in the order they are read.
    pub fn page_words(&self, doc: DocId, page: u32) -> Result<Vec<WordBox>> {
        self.call(move |ws| {
            crate::annotate::with_raw_page(ws.doc(doc)?, page, |p, raw| {
                let g = PageGeometry::of(p);
                Ok(crate::compare::page_words(&raw, page, &g)
                    .into_iter()
                    .map(|w| WordBox { text: w.text, rect: w.rect })
                    .collect())
            })
        })
    }

    pub fn page_text(&self, doc: DocId, page: u32) -> Result<PageText> {
        self.call(move |ws| page_text(ws, doc, page))
    }

    /// Geometry of one page, without its text.
    pub fn page_geometry(&self, doc: DocId, page: u32) -> Result<PageGeometry> {
        self.call(move |ws| with_page(ws, doc, page, |p| Ok(PageGeometry::of(p))))
    }
}

/// Loads page `index` of `doc` and runs `f` on it.
pub(crate) fn with_page<R>(
    ws: &Workspace<'_>,
    doc: DocId,
    index: u32,
    f: impl FnOnce(&pdfium_render::prelude::PdfPage<'_>) -> Result<R>,
) -> Result<R> {
    let pages = ws.doc(doc)?.pdf.pages();
    let count = pages.len() as u32;
    if index >= count {
        return Err(Error::PageOutOfRange { page: index, count });
    }
    f(&pages.get(index as i32)?)
}

fn page_text(ws: &Workspace<'_>, doc: DocId, index: u32) -> Result<PageText> {
    with_page(ws, doc, index, |page| {
        let geometry = PageGeometry::of(page);
        let text = page.text()?;
        let runs = text
            .segments()
            .iter()
            .filter_map(|segment| {
                let content = segment.text();
                let trimmed = content.trim_end_matches(['\r', '\n']);
                (!trimmed.trim().is_empty())
                    .then(|| TextRun { text: trimmed.to_string(), rect: segment.bounds().into() })
            })
            .collect();
        Ok(PageText { page: index, geometry, runs })
    })
}
