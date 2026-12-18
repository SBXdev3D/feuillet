//! Flattening annotations into the page, and the PDF that gets printed.

use pdfium_render::prelude::{PdfPage, PdfiumLibraryBindings};
use pdfium_render::raw;

use crate::annotate::generate_appearances;
use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::history::Edited;

/// FPDFPage_Flatten: draw what prints (FLAT_PRINT), not what shows on screen.
const FLAT_PRINT: i32 = 1;
const FLATTEN_FAIL: i32 = 0;

impl Engine {
    /// Draws the annotations and form fields of `pages` (all when empty)
    /// into the pages themselves, as they print: they can no longer be moved
    /// or edited, and every reader shows them the same way.
    pub fn flatten(&self, doc: DocId, pages: Vec<u32>) -> Result<Edited<u32>> {
        self.call(move |ws| {
            ws.edit(doc, move |d| {
                let count = d.pdf.pages().len() as u32;
                let list: Vec<u32> = if pages.is_empty() { (0..count).collect() } else { pages };
                if let Some(&page) = list.iter().find(|&&p| p >= count) {
                    return Err(Error::PageOutOfRange { page, count });
                }
                let mut flattened = 0;
                let mut changed = Vec::new();
                let b = raw::bindings(&d.pdf);
                for &i in &list {
                    let page = d.pdf.pages().get(i as i32)?;
                    if flatten_page(b, &page)? {
                        flattened += 1;
                        changed.push(i);
                    }
                }
                Ok((flattened, Some(changed)))
            })
        })
    }

    /// A new PDF of `pages`, in that order, ready to print: with
    /// `annotations`, annotations and form fields drawn in as they print;
    /// without, form fields only. The open document is not changed.
    pub fn print_pdf(&self, doc: DocId, pages: Vec<u32>, annotations: bool) -> Result<Vec<u8>> {
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            let bytes = crate::pages::extracted(ws, doc, &pages)?;
            let copy = pdfium.load_pdf_from_byte_vec(bytes, None)?;
            let b = raw::bindings(&copy);
            for page in copy.pages().iter() {
                if !annotations {
                    let h = raw::page(&page);
                    let n = unsafe { b.FPDFPage_GetAnnotCount(h) };
                    for i in (0..n).rev() {
                        let a = unsafe { b.FPDFPage_GetAnnot(h, i) };
                        let subtype = unsafe { b.FPDFAnnot_GetSubtype(a) };
                        unsafe { b.FPDFPage_CloseAnnot(a) };
                        if subtype as u32 != raw::FPDF_ANNOT_WIDGET {
                            unsafe { b.FPDFPage_RemoveAnnot(h, i) };
                        }
                    }
                }
                flatten_page(b, &page)?;
            }
            Ok(copy.save_to_bytes()?)
        })
    }
}

/// Flattens one page; false when it had nothing to flatten.
fn flatten_page(b: &dyn PdfiumLibraryBindings, page: &PdfPage<'_>) -> Result<bool> {
    generate_appearances(page)?;
    match unsafe { b.FPDFPage_Flatten(raw::page(page), FLAT_PRINT) } {
        FLATTEN_FAIL => Err(Error::Pdfium("could not flatten the page".into())),
        1 => Ok(true),
        _ => Ok(false),
    }
}
