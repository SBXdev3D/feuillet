//! Page operations: rotate, delete, insert blank pages, reorder, merge another
//! PDF in, and extract pages to a new file.
//!
//! These change the page tree, so after each one the document is saved and
//! reloaded: pdfium-render keeps per-document page bookkeeping that the raw
//! calls would leave stale. Every operation returns `changed: None`, so the UI
//! fetches the page list again.

use std::path::Path;

use pdfium_render::raw;
use serde::Deserialize;

use crate::annotate::with_raw_page;
use crate::document::PageSize;
use crate::engine::{DocId, Engine, OpenDocument, Workspace};
use crate::error::{Error, Result};
use crate::history::{DocState, write_atomic};

/// The largest page PDF allows, in points (200 inches).
pub(crate) const MAX_PAGE_SIDE: f32 = 14_400.0;

/// Size of a new blank page, in points.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct BlankPage {
    pub width: f32,
    pub height: f32,
}

impl Engine {
    /// Turns `pages` by `degrees` clockwise (a multiple of 90, may be negative).
    pub fn rotate_pages(&self, doc: DocId, pages: Vec<u32>, degrees: i32) -> Result<DocState> {
        if degrees % 90 != 0 {
            return Err(Error::InvalidRequest("pages turn in steps of 90°".into()));
        }
        let quarter = degrees.rem_euclid(360) / 90;
        self.page_edit(doc, move |d| {
            let pages = check_pages(d, &pages, false)?;
            for page in pages {
                with_raw_page(d, page, |_, rp| {
                    let b = rp.b;
                    let current = unsafe { b.FPDFPage_GetRotation(rp.page) }.rem_euclid(4);
                    unsafe { b.FPDFPage_SetRotation(rp.page, (current + quarter) % 4) };
                    Ok(())
                })?;
            }
            Ok(())
        })
    }

    /// Deletes `pages`. At least one page must remain.
    pub fn delete_pages(&self, doc: DocId, pages: Vec<u32>) -> Result<DocState> {
        self.page_edit(doc, move |d| {
            let mut pages = check_pages(d, &pages, true)?;
            pages.sort_unstable_by(|a, b| b.cmp(a));
            let (b, handle) = (raw::bindings(&d.pdf), raw::document(&d.pdf));
            for page in pages {
                unsafe { b.FPDFPage_Delete(handle, page as i32) };
            }
            Ok(())
        })
    }

    /// Inserts a blank page before index `at` (`at` = page count appends). It
    /// takes `size`, or the size of the page next to it.
    pub fn insert_blank(&self, doc: DocId, at: u32, size: Option<BlankPage>) -> Result<DocState> {
        if let Some(s) = size
            && !(s.width.is_finite()
                && s.height.is_finite()
                && (1.0..=MAX_PAGE_SIDE).contains(&s.width)
                && (1.0..=MAX_PAGE_SIDE).contains(&s.height))
        {
            return Err(Error::InvalidRequest(format!("pages are 1 to {MAX_PAGE_SIDE} points per side")));
        }
        self.page_edit(doc, move |d| {
            let count = d.pdf.pages().len() as u32;
            if at > count {
                return Err(Error::PageOutOfRange { page: at, count });
            }
            let size = match size {
                Some(s) => PageSize { width: s.width, height: s.height },
                None => neighbour_size(d, at, count)?,
            };
            let (b, handle) = (raw::bindings(&d.pdf), raw::document(&d.pdf));
            let page = unsafe { b.FPDFPage_New(handle, at as i32, size.width as f64, size.height as f64) };
            if page.is_null() {
                return Err(Error::Pdfium("could not create the page".into()));
            }
            unsafe { b.FPDF_ClosePage(page) };
            Ok(())
        })
    }

    /// Puts the pages in a new order: `order[i]` is the current index of the
    /// page that goes to position `i`. Must list every page once.
    pub fn reorder_pages(&self, doc: DocId, order: Vec<u32>) -> Result<DocState> {
        self.page_edit(doc, move |d| {
            let count = d.pdf.pages().len() as u32;
            let mut seen = vec![false; count as usize];
            let valid = order.len() == count as usize
                && order.iter().all(|&p| p < count && !std::mem::replace(&mut seen[p as usize], true));
            if !valid {
                return Err(Error::InvalidRequest(format!(
                    "the order must list each of the {count} pages once"
                )));
            }
            let (b, handle) = (raw::bindings(&d.pdf), raw::document(&d.pdf));
            // `current[i]` is the original index of the page now at position i.
            let mut current: Vec<u32> = (0..count).collect();
            for (i, &want) in order.iter().enumerate() {
                let pos = current.iter().position(|&p| p == want).expect("a permutation");
                if pos != i {
                    let index = pos as i32;
                    if unsafe { b.FPDF_MovePages(handle, &index, 1, i as i32) } == 0 {
                        return Err(Error::Pdfium("could not move a page".into()));
                    }
                    let moved = current.remove(pos);
                    current.insert(i, moved);
                }
            }
            Ok(())
        })
    }

    /// Inserts every page of the PDF at `path` before index `at`.
    pub fn merge(
        &self,
        doc: DocId,
        path: impl AsRef<Path>,
        at: u32,
        password: Option<String>,
    ) -> Result<DocState> {
        let bytes = std::fs::read(path)?;
        self.merge_bytes(doc, bytes, at, password)
    }

    pub fn merge_bytes(
        &self,
        doc: DocId,
        bytes: Vec<u8>,
        at: u32,
        password: Option<String>,
    ) -> Result<DocState> {
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            let password = password.filter(|p| !p.is_empty());
            let source = pdfium
                .load_pdf_from_byte_vec(bytes, password.as_deref())
                .map_err(|err| Error::from_open(err, password.is_some()))?;
            page_edit(ws, doc, move |d| {
                let count = d.pdf.pages().len() as u32;
                if at > count {
                    return Err(Error::PageOutOfRange { page: at, count });
                }
                let b = raw::bindings(&d.pdf);
                let ok = unsafe {
                    b.FPDF_ImportPagesByIndex(
                        raw::document(&d.pdf),
                        raw::document(&source),
                        std::ptr::null(),
                        0,
                        at as i32,
                    )
                };
                if ok == 0 { Err(Error::Pdfium("could not copy the pages".into())) } else { Ok(()) }
            })
        })
    }

    /// Writes `pages`, in that order, to a new PDF at `path`. The open
    /// document does not change.
    pub fn extract(&self, doc: DocId, pages: Vec<u32>, path: impl AsRef<Path>) -> Result<()> {
        let bytes = self.call(move |ws| extracted(ws, doc, &pages))?;
        write_atomic(path.as_ref(), &bytes)
    }

    /// Writes each group of pages to its own new PDF. Refuses, writing
    /// nothing, if any of the files exists already or a group is empty.
    pub fn split(&self, doc: DocId, parts: Vec<(Vec<u32>, std::path::PathBuf)>) -> Result<u32> {
        if parts.is_empty() || parts.iter().any(|(p, _)| p.is_empty()) {
            return Err(Error::InvalidRequest("every part needs at least one page".into()));
        }
        if let Some((_, path)) = parts.iter().find(|(_, path)| path.exists()) {
            return Err(Error::InvalidRequest(format!("{} exists already", path.display())));
        }
        let files = self.call(move |ws| {
            parts
                .into_iter()
                .map(|(pages, path)| Ok((extracted(ws, doc, &pages)?, path)))
                .collect::<Result<Vec<_>>>()
        })?;
        for (bytes, path) in &files {
            write_atomic(path, bytes)?;
        }
        Ok(files.len() as u32)
    }

    pub(crate) fn page_edit(
        &self,
        doc: DocId,
        f: impl for<'d, 'p> FnOnce(&'d mut OpenDocument<'p>) -> Result<()> + Send + 'static,
    ) -> Result<DocState> {
        self.call(move |ws| page_edit(ws, doc, f))
    }
}

/// Runs a page-tree edit, then saves and reloads the document.
fn page_edit<'p>(
    ws: &mut Workspace<'p>,
    doc: DocId,
    f: impl FnOnce(&mut OpenDocument<'p>) -> Result<()>,
) -> Result<DocState> {
    let pdfium = ws.pdfium;
    let edited = ws.edit(doc, move |d| {
        f(d)?;
        let bytes = d.pdf.save_to_bytes()?;
        d.pdf = pdfium.load_pdf_from_byte_vec(bytes, d.password.as_deref())?;
        Ok(((), None))
    })?;
    Ok(edited.state)
}

/// Checks that `pages` is non-empty, in range and without repeats. With
/// `leave_one`, it must also not be every page.
fn check_pages(d: &OpenDocument<'_>, pages: &[u32], leave_one: bool) -> Result<Vec<u32>> {
    let count = d.pdf.pages().len() as u32;
    if pages.is_empty() {
        return Err(Error::InvalidRequest("no pages given".into()));
    }
    if let Some(&page) = pages.iter().find(|&&p| p >= count) {
        return Err(Error::PageOutOfRange { page, count });
    }
    let mut unique = pages.to_vec();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != pages.len() {
        return Err(Error::InvalidRequest("a page is listed twice".into()));
    }
    if leave_one && unique.len() as u32 >= count {
        return Err(Error::InvalidRequest("a document needs at least one page".into()));
    }
    Ok(pages.to_vec())
}

/// The unrotated size of the page before `at`, or after it at the start.
fn neighbour_size(d: &OpenDocument<'_>, at: u32, count: u32) -> Result<PageSize> {
    if count == 0 {
        return Ok(PageSize { width: 595.0, height: 842.0 });
    }
    let page = if at > 0 { at - 1 } else { 0 };
    let p = d.pdf.pages().get(page as i32)?;
    Ok(PageSize { width: p.width().value, height: p.height().value }).map(|s| {
        // `width()`/`height()` are as displayed; a turned page swaps them.
        match p.rotation() {
            Ok(pdfium_render::prelude::PdfPageRenderRotation::Degrees90)
            | Ok(pdfium_render::prelude::PdfPageRenderRotation::Degrees270) => {
                PageSize { width: s.height, height: s.width }
            }
            _ => s,
        }
    })
}

/// A new PDF of `pages` of the document, in that order.
pub(crate) fn extracted(ws: &mut crate::engine::Workspace<'_>, doc: DocId, pages: &[u32]) -> Result<Vec<u8>> {
    let pdfium = ws.pdfium;
    let d = ws.doc(doc)?;
    let pages = check_pages(d, pages, false)?;
    let target = pdfium.create_new_pdf()?;
    let indices: Vec<i32> = pages.iter().map(|&p| p as i32).collect();
    let b = raw::bindings(&d.pdf);
    let ok = unsafe {
        b.FPDF_ImportPagesByIndex(
            raw::document(&target),
            raw::document(&d.pdf),
            indices.as_ptr(),
            indices.len() as _,
            0,
        )
    };
    if ok == 0 {
        return Err(Error::Pdfium("could not copy the pages".into()));
    }
    Ok(crate::lowlevel::cleaned(pdfium, target.save_to_bytes()?, None))
}
