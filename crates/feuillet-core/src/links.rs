//! Links on a page: reading where they go, adding, changing and deleting
//! them. Targets are written with lopdf, as PDFium cannot write destinations.

use std::ffi::c_void;

use lopdf::{Dictionary, Document, Object};
use pdfium_render::prelude::PdfiumLibraryBindings;
use pdfium_render::raw::*;
use serde::{Deserialize, Serialize};

use crate::annotate::with_raw_page;
use crate::bookmarks::{destination, text_string};
use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::ffi::RawPage;
use crate::geometry::{PageGeometry, Rect};
use crate::history::Edited;
use crate::lowlevel::{self, low};

/// Where a link goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LinkTarget {
    /// A page of this document.
    Page { page: u32 },
    /// A web address or e-mail.
    Uri { uri: String },
    /// Something else, such as another file or a script; shown, not followed.
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Link {
    /// Its index among the page's annotations.
    pub index: u32,
    pub rect: Rect,
    pub target: LinkTarget,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageLinks {
    pub page: u32,
    pub geometry: PageGeometry,
    pub links: Vec<Link>,
}

impl Engine {
    pub fn links(&self, doc: DocId, page: u32) -> Result<PageLinks> {
        self.call(move |ws| {
            with_raw_page(ws.doc(doc)?, page, |p, raw| {
                Ok(PageLinks { page, geometry: PageGeometry::of(p), links: read(&raw) })
            })
        })
    }

    /// Adds a link over `rect` and returns its index.
    pub fn add_link(&self, doc: DocId, page: u32, rect: Rect, target: LinkTarget) -> Result<Edited<u32>> {
        let rect = checked_rect(rect)?;
        check_target(&target)?;
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                check_page(d.pdf.pages().len() as u32, &target)?;
                let index = lowlevel::apply(d, pdfium, |l| {
                    let page_id = lowlevel::page_id(l, page)?;
                    let mut dict = Dictionary::new();
                    dict.set("Type", Object::Name(b"Annot".to_vec()));
                    dict.set("Subtype", Object::Name(b"Link".to_vec()));
                    dict.set("Border", Object::Array(vec![0.into(), 0.into(), 0.into()]));
                    dict.set("F", Object::Integer(4));
                    dict.set("P", Object::Reference(page_id));
                    set_rect(&mut dict, rect);
                    set_target(l, &mut dict, &target)?;
                    let id = l.add_object(Object::Dictionary(dict));
                    let (list_id, mut list) = lowlevel::annots(l, page_id)?;
                    list.push(Object::Reference(id));
                    let index = list.len() as u32 - 1;
                    lowlevel::set_annots(l, page_id, list_id, list)?;
                    Ok(index)
                })?;
                Ok((index, Some(vec![page])))
            })
        })
    }

    /// Moves or resizes link `index`, or changes where it goes.
    pub fn update_link(
        &self,
        doc: DocId,
        page: u32,
        index: u32,
        rect: Option<Rect>,
        target: Option<LinkTarget>,
    ) -> Result<Edited<()>> {
        let rect = rect.map(checked_rect).transpose()?;
        if let Some(t) = &target {
            check_target(t)?;
        }
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                if let Some(t) = &target {
                    check_page(d.pdf.pages().len() as u32, t)?;
                }
                lowlevel::apply(d, pdfium, |l| {
                    let page_id = lowlevel::page_id(l, page)?;
                    let (list_id, mut list) = lowlevel::annots(l, page_id)?;
                    let slot = list.get(index as usize).cloned().ok_or_else(|| not_link(index))?;
                    let mut dict = match &slot {
                        Object::Reference(id) => l.get_dictionary(*id).map_err(low)?.clone(),
                        Object::Dictionary(d) => d.clone(),
                        _ => return Err(not_link(index)),
                    };
                    if dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Link") {
                        return Err(not_link(index));
                    }
                    if let Some(r) = rect {
                        set_rect(&mut dict, r);
                    }
                    if let Some(t) = &target {
                        dict.remove(b"Dest");
                        dict.remove(b"A");
                        set_target(l, &mut dict, t)?;
                    }
                    match slot {
                        Object::Reference(id) => {
                            l.objects.insert(id, Object::Dictionary(dict));
                        }
                        _ => {
                            list[index as usize] = Object::Dictionary(dict);
                            lowlevel::set_annots(l, page_id, list_id, list)?;
                        }
                    }
                    Ok(())
                })?;
                Ok(((), Some(vec![page])))
            })
        })
    }

    pub fn delete_link(&self, doc: DocId, page: u32, index: u32) -> Result<Edited<()>> {
        self.call(move |ws| {
            ws.edit(doc, move |d| {
                with_raw_page(d, page, |_, raw| {
                    if raw.annot(index)?.subtype() != FPDF_ANNOT_LINK {
                        return Err(not_link(index));
                    }
                    raw.remove_annot(index)
                })?;
                Ok(((), Some(vec![page])))
            })
        })
    }
}

fn not_link(index: u32) -> Error {
    Error::InvalidRequest(format!("annotation {index} is not a link"))
}

fn checked_rect(r: Rect) -> Result<Rect> {
    let r = r.normalized();
    if !r.is_finite() || r.right - r.left < 2.0 || r.top - r.bottom < 2.0 {
        return Err(Error::InvalidRequest("a link needs an area at least 2 points wide and high".into()));
    }
    Ok(r)
}

fn check_target(t: &LinkTarget) -> Result<()> {
    match t {
        LinkTarget::Page { .. } => Ok(()),
        LinkTarget::Uri { uri } => {
            let u = uri.trim().to_ascii_lowercase();
            let ok = (u.starts_with("https://") || u.starts_with("http://") || u.starts_with("mailto:"))
                && uri.len() <= 2_000
                && uri.is_ascii()
                && !uri.chars().any(|c| c.is_control() || c == ' ');
            if ok {
                Ok(())
            } else {
                Err(Error::InvalidRequest(
                    "a web link must start with https://, http:// or mailto: and contain no spaces".into(),
                ))
            }
        }
        LinkTarget::Other => Err(Error::InvalidRequest("choose a page or a web address".into())),
    }
}

fn check_page(count: u32, t: &LinkTarget) -> Result<()> {
    match t {
        LinkTarget::Page { page } if *page >= count => Err(Error::PageOutOfRange { page: *page, count }),
        _ => Ok(()),
    }
}

fn set_rect(dict: &mut Dictionary, r: Rect) {
    dict.set("Rect", Object::Array(vec![r.left.into(), r.bottom.into(), r.right.into(), r.top.into()]));
}

fn set_target(l: &Document, dict: &mut Dictionary, t: &LinkTarget) -> Result<()> {
    match t {
        LinkTarget::Page { page } => {
            let id = lowlevel::page_id(l, *page)?;
            dict.set("Dest", destination(l, id));
        }
        LinkTarget::Uri { uri } => {
            let mut a = Dictionary::new();
            a.set("S", Object::Name(b"URI".to_vec()));
            a.set("URI", text_string(uri.trim()));
            dict.set("A", Object::Dictionary(a));
        }
        LinkTarget::Other => return Err(Error::InvalidRequest("choose a page or a web address".into())),
    }
    Ok(())
}

fn read(raw: &RawPage<'_>) -> Vec<Link> {
    (0..raw.annot_count())
        .filter_map(|index| {
            let annot = raw.annot(index).ok()?;
            if annot.subtype() != FPDF_ANNOT_LINK {
                return None;
            }
            let rect = annot.rect()?;
            let link = unsafe { raw.b.FPDFAnnot_GetLink(annot.raw()) };
            let target = if link.is_null() { LinkTarget::Other } else { target(raw.b, raw.doc, link) };
            Some(Link { index, rect, target })
        })
        .collect()
}

fn target(b: &dyn PdfiumLibraryBindings, doc: FPDF_DOCUMENT, link: FPDF_LINK) -> LinkTarget {
    let page_of = |dest: FPDF_DEST| {
        let i = unsafe { b.FPDFDest_GetDestPageIndex(doc, dest) };
        if i >= 0 { LinkTarget::Page { page: i as u32 } } else { LinkTarget::Other }
    };
    let dest = unsafe { b.FPDFLink_GetDest(doc, link) };
    if !dest.is_null() {
        return page_of(dest);
    }
    let action = unsafe { b.FPDFLink_GetAction(link) };
    if action.is_null() {
        return LinkTarget::Other;
    }
    match unsafe { b.FPDFAction_GetType(action) } as u32 {
        PDFACTION_GOTO => {
            let dest = unsafe { b.FPDFAction_GetDest(doc, action) };
            if dest.is_null() { LinkTarget::Other } else { page_of(dest) }
        }
        PDFACTION_URI => {
            let len = unsafe { b.FPDFAction_GetURIPath(doc, action, std::ptr::null_mut(), 0) };
            if len == 0 || len > 8_192 {
                return LinkTarget::Other;
            }
            let mut buf = vec![0u8; len as usize];
            unsafe { b.FPDFAction_GetURIPath(doc, action, buf.as_mut_ptr() as *mut c_void, len) };
            let uri = String::from_utf8_lossy(&buf).trim_end_matches('\0').trim().to_string();
            if uri.is_empty() { LinkTarget::Other } else { LinkTarget::Uri { uri } }
        }
        _ => LinkTarget::Other,
    }
}
