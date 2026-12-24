//! Opening and closing documents, metadata, page sizes and the outline.

use std::path::Path;

use pdfium_render::prelude::{
    PdfBookmark, PdfDocument, PdfDocumentMetadataTagType as Tag, PdfDocumentVersion,
};
use serde::Serialize;

use crate::engine::{DocId, Engine, OpenDocument};
use crate::error::{Error, Result};

/// Size of one page in PDF points (1/72 inch), after the page's own rotation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

/// The document information dictionary. Dates are ISO 8601 when they parse,
/// otherwise the raw PDF string.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub created: Option<String>,
    pub modified: Option<String>,
}

/// What the UI needs to lay out a freshly opened document.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocInfo {
    pub id: DocId,
    pub path: Option<String>,
    pub file_name: Option<String>,
    pub rev: u64,
    /// For example "1.7"; `None` when the file does not say.
    pub pdf_version: Option<String>,
    pub page_count: u32,
    pub pages: Vec<PageSize>,
    pub metadata: Metadata,
    pub has_outline: bool,
    /// Unsaved changes.
    pub dirty: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Set when the file was damaged and Feuillet rebuilt it to open it:
    /// how many pages could be read. Saving writes the repaired file.
    pub repaired: Option<u32>,
    /// The document's language as its catalog declares it (/Lang, such as
    /// "ja" or "en-US"); `None` when it says nothing usable.
    pub language: Option<String>,
}

/// One bookmark. `page` is a 0-based index, `None` when the bookmark does not
/// point at a page in this document.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutlineItem {
    pub title: String,
    pub page: Option<u32>,
    pub children: Vec<OutlineItem>,
}

/// Guards against malformed outlines that loop back on themselves.
const MAX_OUTLINE_ITEMS: usize = 10_000;
const MAX_OUTLINE_DEPTH: usize = 64;

impl Engine {
    /// Reads `path` into memory and opens it. The file is never kept open, so
    /// saving over it later is safe.
    pub fn open(&self, path: impl AsRef<Path>, password: Option<String>) -> Result<DocInfo> {
        let path = path.as_ref().to_path_buf();
        // Read on the calling thread so the engine thread never waits on disk.
        let bytes = std::fs::read(&path)?;
        self.open_internal(bytes, password, Some(path))
    }

    /// Opens a document from bytes already in memory.
    pub fn open_bytes(&self, bytes: Vec<u8>, password: Option<String>) -> Result<DocInfo> {
        self.open_internal(bytes, password, None)
    }

    /// Opens bytes made by the engine as a new document with no file yet:
    /// it counts as unsaved until it is saved.
    pub(crate) fn open_new(&self, bytes: Vec<u8>) -> Result<DocInfo> {
        let info = self.open_internal(bytes, None, None)?;
        let id = info.id;
        self.call(move |ws| {
            let d = ws.doc_mut(id)?;
            d.history.mark_unsaved();
            doc_info(id, d)
        })
    }

    fn open_internal(
        &self,
        bytes: Vec<u8>,
        password: Option<String>,
        path: Option<std::path::PathBuf>,
    ) -> Result<DocInfo> {
        self.call(move |ws| {
            let password = password.filter(|p| !p.is_empty());
            let signed_base =
                crate::incremental::has_signature(&bytes).then(|| std::sync::Arc::new(bytes.clone()));
            // PDFium takes the bytes; keep a copy for a repair only when they
            // cannot be read again from the file.
            let spare = path.is_none().then(|| bytes.clone());
            let mut repaired = None;
            let pdf = match ws.pdfium.load_pdf_from_byte_vec(bytes, password.as_deref()) {
                Ok(pdf) => pdf,
                Err(err) => match Error::from_open(err, password.is_some()) {
                    Error::InvalidPdf => {
                        let original = match (spare, &path) {
                            (Some(bytes), _) => bytes,
                            (None, Some(path)) => std::fs::read(path)?,
                            (None, None) => return Err(Error::InvalidPdf),
                        };
                        let (fixed, report) = crate::repair::rebuild(&original).ok_or(Error::InvalidPdf)?;
                        let pdf = ws
                            .pdfium
                            .load_pdf_from_byte_vec(fixed, password.as_deref())
                            .map_err(|err| Error::from_open(err, password.is_some()))?;
                        repaired = Some(report.pages as u32);
                        pdf
                    }
                    other => return Err(other),
                },
            };
            let history = crate::history::History::new();
            let signed_base = signed_base.filter(|_| repaired.is_none());
            let id = ws.insert(OpenDocument {
                pdf,
                path,
                password,
                rev: 0,
                history,
                signed_base,
                repaired,
                protection: None,
                protection_saved: false,
            });
            doc_info(id, ws.doc(id)?)
        })
    }

    /// Closes a document and frees its memory. Unsaved changes are lost.
    pub fn close(&self, id: DocId) -> Result<()> {
        self.call(move |ws| ws.docs.remove(&id).map(drop).ok_or(Error::UnknownDocument(id)))?;
        self.forget(id);
        Ok(())
    }

    pub fn info(&self, id: DocId) -> Result<DocInfo> {
        self.call(move |ws| doc_info(id, ws.doc(id)?))
    }

    pub fn outline(&self, id: DocId) -> Result<Vec<OutlineItem>> {
        self.call(move |ws| Ok(outline(&ws.doc(id)?.pdf)))
    }
}

pub(crate) fn doc_info(id: DocId, doc: &OpenDocument<'_>) -> Result<DocInfo> {
    let pdf = &doc.pdf;
    let pages: Vec<PageSize> = pdf
        .pages()
        .page_sizes()?
        .into_iter()
        .map(|rect| PageSize { width: rect.width().value, height: rect.height().value })
        .collect();

    Ok(DocInfo {
        id,
        path: doc.path.as_ref().map(|p| p.display().to_string()),
        file_name: doc.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()),
        rev: doc.rev,
        pdf_version: version_string(pdf.version()),
        page_count: pages.len() as u32,
        pages,
        metadata: metadata(pdf),
        has_outline: pdf.bookmarks().root().is_some(),
        dirty: doc.dirty(),
        can_undo: doc.history.can_undo(),
        can_redo: doc.history.can_redo(),
        repaired: doc.repaired,
        language: language(pdf),
    })
}

/// /Lang, kept only when it looks like a language tag.
fn language(pdf: &PdfDocument<'_>) -> Option<String> {
    let tag = pdf.catalog().get_language().ok()?;
    let tag = tag.trim();
    let ok = !tag.is_empty()
        && tag.len() <= 35
        && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && tag.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
    ok.then(|| tag.replace('_', "-"))
}

fn version_string(version: PdfDocumentVersion) -> Option<String> {
    use PdfDocumentVersion as V;
    let n = match version {
        V::Unset => return None,
        V::Pdf1_0 => 10,
        V::Pdf1_1 => 11,
        V::Pdf1_2 => 12,
        V::Pdf1_3 => 13,
        V::Pdf1_4 => 14,
        V::Pdf1_5 => 15,
        V::Pdf1_6 => 16,
        V::Pdf1_7 => 17,
        V::Pdf2_0 => 20,
        V::Other(n) => n,
    };
    (n > 0).then(|| format!("{}.{}", n / 10, n % 10))
}

fn metadata(pdf: &PdfDocument<'_>) -> Metadata {
    let meta = pdf.metadata();
    let get = |tag| meta.get(tag).map(|t| t.value().trim().to_string()).filter(|v| !v.is_empty());
    let date = |tag| get(tag).map(|raw| parse_pdf_date(&raw).unwrap_or(raw));
    Metadata {
        title: get(Tag::Title),
        author: get(Tag::Author),
        subject: get(Tag::Subject),
        keywords: get(Tag::Keywords),
        creator: get(Tag::Creator),
        producer: get(Tag::Producer),
        created: date(Tag::CreationDate),
        modified: date(Tag::ModificationDate),
    }
}

fn outline(pdf: &PdfDocument<'_>) -> Vec<OutlineItem> {
    let mut budget = MAX_OUTLINE_ITEMS;
    siblings(pdf.bookmarks().root(), 0, &mut budget)
}

/// Walks a bookmark and the siblings after it, depth first.
fn siblings(first: Option<PdfBookmark<'_>>, depth: usize, budget: &mut usize) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    let mut current = first;
    while let Some(bookmark) = current {
        if *budget == 0 {
            break;
        }
        *budget -= 1;

        let children = if depth + 1 < MAX_OUTLINE_DEPTH {
            siblings(bookmark.first_child(), depth + 1, budget)
        } else {
            Vec::new()
        };
        items.push(OutlineItem {
            title: bookmark.title().unwrap_or_default(),
            page: bookmark_page(&bookmark),
            children,
        });
        current = bookmark.next_sibling();
    }
    items
}

/// A bookmark points at a page either through /Dest or through a GoTo action.
fn bookmark_page(bookmark: &PdfBookmark<'_>) -> Option<u32> {
    let index = match bookmark.destination() {
        Some(dest) => dest.page_index().ok(),
        None => bookmark.action().and_then(|action| {
            action
                .as_local_destination_action()
                .and_then(|goto| goto.destination().ok())
                .and_then(|dest| dest.page_index().ok())
        }),
    }?;
    u32::try_from(index).ok()
}

/// Turns a PDF date (`D:YYYYMMDDHHmmSSOHH'mm'`, every part after the year
/// optional) into ISO 8601. Returns `None` if it doesn't parse.
pub fn parse_pdf_date(raw: &str) -> Option<String> {
    let s = raw.trim();
    let s = s.strip_prefix("D:").unwrap_or(s);
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits < 4 || digits % 2 != 0 || digits > 14 {
        return None;
    }
    let field = |start: usize, default: u32| -> Option<u32> {
        if start + 2 <= digits { s[start..start + 2].parse().ok() } else { Some(default) }
    };
    let year: u32 = s[0..4].parse().ok()?;
    let (month, day) = (field(4, 1)?, field(6, 1)?);
    let (hour, minute, second) = (field(8, 0)?, field(10, 0)?, field(12, 0)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }

    let rest = &s[digits..];
    let zone = match rest.chars().next() {
        None => String::new(), // no zone: local time, unknown offset
        Some('Z') => "Z".to_string(),
        Some(sign @ ('+' | '-')) => {
            let parts: Vec<&str> = rest[1..].split('\'').filter(|p| !p.is_empty()).collect();
            let hh: u32 = parts.first()?.parse().ok()?;
            let mm: u32 = parts.get(1).map_or(Some(0), |m| m.parse().ok())?;
            if hh > 23 || mm > 59 {
                return None;
            }
            format!("{sign}{hh:02}:{mm:02}")
        }
        Some(_) => return None,
    };
    Some(format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{zone}"))
}

#[cfg(test)]
mod tests {
    use super::parse_pdf_date;

    #[test]
    fn pdf_dates() {
        assert_eq!(parse_pdf_date("D:20240315093000+01'00'").as_deref(), Some("2024-03-15T09:30:00+01:00"));
        assert_eq!(parse_pdf_date("D:20240315093000Z").as_deref(), Some("2024-03-15T09:30:00Z"));
        assert_eq!(parse_pdf_date("D:20240315093000Z00'00'").as_deref(), Some("2024-03-15T09:30:00Z"));
        assert_eq!(parse_pdf_date("D:2024").as_deref(), Some("2024-01-01T00:00:00"));
        assert_eq!(parse_pdf_date("20240315").as_deref(), Some("2024-03-15T00:00:00"));
        assert_eq!(parse_pdf_date("D:20241315").as_deref(), None);
        assert_eq!(parse_pdf_date("yesterday"), None);
        assert_eq!(parse_pdf_date("D:202403150930-05'30").as_deref(), Some("2024-03-15T09:30:00-05:30"));
    }
}
