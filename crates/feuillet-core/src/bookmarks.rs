//! Editing the outline (bookmarks). The whole tree is written at once, with
//! lopdf: PDFium can read an outline but not change it.
//!
//! Each bookmark may name the one it came from, by its position in the
//! outline as last read. A bookmark whose page did not change keeps that
//! one's target (which may be a named destination or a zoom) and its style.

use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use serde::Deserialize;

use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::history::Edited;
use crate::lowlevel::{self, low};

/// One bookmark to write.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    pub title: String,
    /// The page it opens, if any.
    pub page: Option<u32>,
    /// Its position in the outline as last read (indexes from the top
    /// level down), when it was there.
    #[serde(default)]
    pub source: Option<Vec<u32>>,
    /// Keeps the source's target as it was, ignoring `page`.
    #[serde(default)]
    pub keep_target: bool,
    #[serde(default)]
    pub children: Vec<Bookmark>,
}

const MAX_ITEMS: usize = 10_000;
const MAX_DEPTH: usize = 64;
const MAX_TITLE: usize = 1_000;

impl Engine {
    /// Replaces the document's outline with `items`; none removes it.
    pub fn set_outline(&self, doc: DocId, items: Vec<Bookmark>) -> Result<Edited<()>> {
        let mut count = 0;
        check(&items, 0, &mut count)?;
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let pages = d.pdf.pages().len() as u32;
                if let Some(p) = max_page(&items)
                    && p >= pages
                {
                    return Err(Error::PageOutOfRange { page: p, count: pages });
                }
                lowlevel::apply(d, pdfium, |l| write(l, &items))?;
                Ok(((), Some(Vec::new())))
            })
        })
    }
}

fn check(items: &[Bookmark], depth: usize, count: &mut usize) -> Result<()> {
    if depth >= MAX_DEPTH {
        return Err(Error::InvalidRequest("bookmarks are nested too deeply".into()));
    }
    for b in items {
        *count += 1;
        if *count > MAX_ITEMS {
            return Err(Error::InvalidRequest("too many bookmarks".into()));
        }
        if b.title.chars().count() > MAX_TITLE {
            return Err(Error::InvalidRequest("a bookmark title is too long".into()));
        }
        check(&b.children, depth + 1, count)?;
    }
    Ok(())
}

fn max_page(items: &[Bookmark]) -> Option<u32> {
    items
        .iter()
        .flat_map(|b| b.page.filter(|_| !b.keep_target).into_iter().chain(max_page(&b.children)))
        .max()
}

fn write(l: &mut Document, items: &[Bookmark]) -> Result<()> {
    let catalog_id = l.trailer.get(b"Root").and_then(Object::as_reference).map_err(low)?;
    let old_root = l.get_dictionary(catalog_id).map_err(low)?.get(b"Outlines").ok().cloned();
    let old_root = old_root.and_then(|o| match o {
        Object::Reference(id) => Some(id),
        _ => None,
    });
    let page_ids = l.get_pages();
    if items.is_empty() {
        l.get_dictionary_mut(catalog_id).map_err(low)?.remove(b"Outlines");
        return Ok(());
    }
    let root = l.new_object_id();
    let (first, last, visible) = siblings(l, items, root, old_root, &page_ids)?;
    let mut dict = Dictionary::new();
    dict.set("Type", Object::Name(b"Outlines".to_vec()));
    dict.set("First", Object::Reference(first));
    dict.set("Last", Object::Reference(last));
    dict.set("Count", Object::Integer(visible));
    l.objects.insert(root, Object::Dictionary(dict));
    l.get_dictionary_mut(catalog_id).map_err(low)?.set("Outlines", Object::Reference(root));
    Ok(())
}

/// Writes `items` under `parent`; returns the first and last ids and how
/// many bookmarks show under `parent` when it is open.
fn siblings(
    l: &mut Document,
    items: &[Bookmark],
    parent: ObjectId,
    old_root: Option<ObjectId>,
    pages: &std::collections::BTreeMap<u32, ObjectId>,
) -> Result<(ObjectId, ObjectId, i64)> {
    let ids: Vec<ObjectId> = items.iter().map(|_| l.new_object_id()).collect();
    let mut visible = 0;
    for (i, b) in items.iter().enumerate() {
        let source = b.source.as_deref().and_then(|path| find(l, old_root, path));
        let old = source.and_then(|id| l.get_dictionary(id).ok().cloned());
        let mut dict = Dictionary::new();
        dict.set("Title", text_string(&b.title));
        dict.set("Parent", Object::Reference(parent));
        if i > 0 {
            dict.set("Prev", Object::Reference(ids[i - 1]));
        }
        if i + 1 < ids.len() {
            dict.set("Next", Object::Reference(ids[i + 1]));
        }
        let kept = b.keep_target
            && old.as_ref().is_some_and(|o| {
                for key in [&b"Dest"[..], b"A"] {
                    if let Ok(v) = o.get(key) {
                        dict.set(key, v.clone());
                    }
                }
                o.has(b"Dest") || o.has(b"A")
            });
        if !kept && let Some(p) = b.page {
            let id = *pages.get(&(p + 1)).ok_or_else(|| Error::InvalidRequest(format!("no page {p}")))?;
            dict.set("Dest", destination(l, id));
        }
        // Colour and bold or italic carry over.
        if let Some(o) = &old {
            for key in [&b"C"[..], b"F"] {
                if let Ok(v) = o.get(key) {
                    dict.set(key, v.clone());
                }
            }
        }
        let was_closed = old
            .as_ref()
            .and_then(|o| o.get(b"Count").ok())
            .and_then(|c| c.as_i64().ok())
            .is_some_and(|c| c < 0);
        visible += 1;
        if !b.children.is_empty() {
            let (first, last, under) = siblings(l, &b.children, ids[i], old_root, pages)?;
            dict.set("First", Object::Reference(first));
            dict.set("Last", Object::Reference(last));
            dict.set("Count", Object::Integer(if was_closed { -under } else { under }));
            if !was_closed {
                visible += under;
            }
        }
        l.objects.insert(ids[i], Object::Dictionary(dict));
    }
    Ok((ids[0], ids[ids.len() - 1], visible))
}

/// The old bookmark at `path`, following /First and /Next.
fn find(l: &Document, root: Option<ObjectId>, path: &[u32]) -> Option<ObjectId> {
    let mut at = root?;
    for &step in path {
        let mut id = l.get_dictionary(at).ok()?.get(b"First").ok()?.as_reference().ok()?;
        for _ in 0..step {
            id = l.get_dictionary(id).ok()?.get(b"Next").ok()?.as_reference().ok()?;
        }
        at = id;
    }
    (Some(at) != root).then_some(at)
}

/// Opens `page` at its top, keeping the reader's zoom.
pub(crate) fn destination(l: &Document, page: ObjectId) -> Object {
    let top = media_top(l, page).unwrap_or(792.0);
    Object::Array(vec![
        Object::Reference(page),
        Object::Name(b"XYZ".to_vec()),
        Object::Null,
        Object::Real(top),
        Object::Null,
    ])
}

fn media_top(l: &Document, page: ObjectId) -> Option<f32> {
    let mut id = page;
    for _ in 0..32 {
        let d = l.get_dictionary(id).ok()?;
        if let Ok(b) = d.get(b"MediaBox") {
            let b = match b {
                Object::Reference(r) => l.get_object(*r).ok()?,
                o => o,
            };
            let a = b.as_array().ok()?;
            let n = |o: &Object| o.as_float().ok().or_else(|| o.as_i64().ok().map(|v| v as f32));
            return Some(n(a.get(1)?)?.max(n(a.get(3)?)?));
        }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

/// A PDF text string: plain when it is ASCII, UTF-16 otherwise.
pub(crate) fn text_string(s: &str) -> Object {
    if s.is_ascii() {
        Object::String(s.as_bytes().to_vec(), StringFormat::Literal)
    } else {
        let mut bytes = vec![0xFE, 0xFF];
        for u in s.encode_utf16() {
            bytes.extend_from_slice(&u.to_be_bytes());
        }
        Object::String(bytes, StringFormat::Hexadecimal)
    }
}
