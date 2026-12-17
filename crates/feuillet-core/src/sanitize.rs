//! Sanitising a document before sharing it: removing what a reader does not
//! see but any PDF tool can find. Document metadata, embedded files, scripts
//! and actions that run things, and the content of layers that are hidden.
//!
//! Earlier versions need nothing here: Feuillet always writes the whole file
//! afresh, so incremental updates appended by other apps never survive a save.

use std::collections::HashSet;

use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};

use crate::engine::{DocId, Engine};
use crate::error::Result;
use crate::history::Edited;
use crate::lowlevel::{self, deref_dict, low};

/// What to remove.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sanitize {
    /// The document's title, author, dates and the like, XMP metadata on the
    /// document and its parts, private app data and page thumbnails.
    pub metadata: bool,
    /// Embedded files and file attachment annotations.
    pub attachments: bool,
    /// JavaScript, and actions that launch apps, submit or import data.
    pub scripts: bool,
    /// Content in layers that are hidden when the document opens. Visible
    /// layers become ordinary content.
    pub hidden_layers: bool,
}

impl Sanitize {
    pub const ALL: Sanitize =
        Sanitize { metadata: true, attachments: true, scripts: true, hidden_layers: true };
}

/// What was found, or removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SanitizeReport {
    /// Metadata entries and streams, private data and thumbnails.
    pub metadata: u32,
    /// Embedded files and file attachment annotations.
    pub attachments: u32,
    /// Scripts and actions.
    pub scripts: u32,
    /// Hidden layers whose content went.
    pub hidden_layers: u32,
}

impl SanitizeReport {
    pub fn is_empty(&self) -> bool {
        *self == SanitizeReport::default()
    }
}

impl Engine {
    /// Counts what [`Engine::sanitize`] would remove, changing nothing.
    pub fn hidden_data(&self, doc: DocId) -> Result<SanitizeReport> {
        self.call(move |ws| {
            let d = ws.doc_mut(doc)?;
            let bytes = d.pdf.save_to_bytes()?;
            let (_, report) = lowlevel::rewrite(&bytes, d.password.as_deref(), |l| clean(l, Sanitize::ALL))?;
            Ok(report)
        })
    }

    /// Removes the chosen kinds of hidden data, as one undo step.
    pub fn sanitize(&self, doc: DocId, what: Sanitize) -> Result<Edited<SanitizeReport>> {
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let report = lowlevel::apply(d, pdfium, |l| clean(l, what))?;
                Ok((report, None))
            })
        })
    }
}

fn clean(doc: &mut Document, what: Sanitize) -> Result<SanitizeReport> {
    let mut report = SanitizeReport::default();
    if what.hidden_layers {
        report.hidden_layers = hidden_layers(doc)?;
    }
    if what.attachments {
        report.attachments = attachments(doc)?;
    }
    if what.scripts {
        report.scripts = scripts(doc)?;
    }
    if what.metadata {
        report.metadata = metadata(doc)?;
    }
    Ok(report)
}

fn catalog_id(doc: &Document) -> Result<ObjectId> {
    doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(low)
}

/// Every dictionary in the file, stream dictionaries included, by id.
fn each_dict(doc: &mut Document, mut f: impl FnMut(&mut Dictionary)) {
    for obj in doc.objects.values_mut() {
        match obj {
            Object::Dictionary(d) => f(d),
            Object::Stream(s) => f(&mut s.dict),
            _ => {}
        }
    }
}

fn name_of<'a>(dict: &'a Dictionary, key: &[u8]) -> Option<&'a [u8]> {
    dict.get(key).and_then(Object::as_name).ok()
}

// ---- Metadata --------------------------------------------------------------------------

fn metadata(doc: &mut Document) -> Result<u32> {
    let mut n = 0;
    if let Some(info) = doc.trailer.remove(b"Info") {
        let entries = match &info {
            Object::Reference(id) => doc.get_dictionary(*id).map(|d| d.len()).unwrap_or(0),
            Object::Dictionary(d) => d.len(),
            _ => 0,
        };
        n += entries.max(1) as u32;
    }
    // Every object can carry XMP metadata and private app data; pages can
    // carry a thumbnail that shows what they looked like.
    each_dict(doc, |d| {
        for key in [&b"Metadata"[..], b"PieceInfo", b"Thumb"] {
            if d.remove(key).is_some() {
                n += 1;
            }
        }
    });
    Ok(n)
}

// ---- Attachments -------------------------------------------------------------------------

fn attachments(doc: &mut Document) -> Result<u32> {
    let before = embedded_files(doc);
    let root = catalog_id(doc)?;
    let mut annots = 0;
    {
        let catalog = doc.get_dictionary_mut(root).map_err(low)?;
        catalog.remove(b"AF");
        catalog.remove(b"Collection");
    }
    remove_name_tree(doc, root, b"EmbeddedFiles");
    for page in doc.get_pages().into_values() {
        annots += remove_annots(doc, page, |_, a| name_of(a, b"Subtype") == Some(b"FileAttachment"));
    }
    // Files attached to pages and other objects.
    each_dict(doc, |d| {
        d.remove(b"AF");
    });
    doc.prune_objects();
    let after = embedded_files(doc);
    Ok((before - after).max(annots))
}

fn embedded_files(doc: &Document) -> u32 {
    doc.objects
        .values()
        .filter(|o| o.as_stream().is_ok_and(|s| name_of(&s.dict, b"Type") == Some(b"EmbeddedFile")))
        .count() as u32
}

/// Removes `key` from the catalog's name dictionary, returning it.
fn remove_name_tree(doc: &mut Document, root: ObjectId, key: &[u8]) -> Option<Object> {
    let names = doc.get_dictionary(root).ok()?.get(b"Names").ok()?.clone();
    match names {
        Object::Reference(id) => doc.get_dictionary_mut(id).ok()?.remove(key),
        Object::Dictionary(_) => match doc.get_dictionary_mut(root).ok()?.get_mut(b"Names") {
            Ok(Object::Dictionary(d)) => d.remove(key),
            _ => None,
        },
        _ => None,
    }
}

/// Removes the page's annotations for which `drop` holds. Returns how many.
fn remove_annots(
    doc: &mut Document,
    page: ObjectId,
    mut drop: impl FnMut(&Document, &Dictionary) -> bool,
) -> u32 {
    let Ok(list) = doc.get_dictionary(page).and_then(|p| p.get(b"Annots")).cloned() else { return 0 };
    let (array, holder) = match list {
        Object::Array(a) => (a, None),
        Object::Reference(id) => match doc.get_object(id).and_then(Object::as_array) {
            Ok(a) => (a.clone(), Some(id)),
            Err(_) => return 0,
        },
        _ => return 0,
    };
    let kept: Vec<Object> =
        array.iter().filter(|a| !deref_dict(doc, a).is_some_and(|d| drop(doc, &d))).cloned().collect();
    let removed = (array.len() - kept.len()) as u32;
    if removed > 0 {
        match holder {
            Some(id) => {
                if let Ok(obj) = doc.get_object_mut(id) {
                    *obj = Object::Array(kept);
                }
            }
            None => {
                if let Ok(p) = doc.get_dictionary_mut(page) {
                    p.set("Annots", Object::Array(kept));
                }
            }
        }
    }
    removed
}

// ---- Scripts and actions -----------------------------------------------------------------

/// Actions that run something rather than move within the document or open
/// a link.
const ACTIVE: [&[u8]; 6] =
    [b"JavaScript", b"Launch", b"SubmitForm", b"ImportData", b"Rendition", b"RichMediaExecute"];

fn scripts(doc: &mut Document) -> Result<u32> {
    let root = catalog_id(doc)?;
    let mut n = 0;
    if let Some(tree) = remove_name_tree(doc, root, b"JavaScript") {
        n += deref_dict(doc, &tree).map_or(1, |t| count_names(doc, &t, 0)).max(1);
    }
    // XFA forms carry their own scripts.
    let form = doc.get_dictionary(root).ok().and_then(|c| c.get(b"AcroForm").ok()).cloned();
    let xfa = match form {
        Some(Object::Reference(id)) => doc.get_dictionary_mut(id).ok().and_then(|f| f.remove(b"XFA")),
        Some(Object::Dictionary(_)) => {
            match doc.get_dictionary_mut(root).map_err(low)?.get_mut(b"AcroForm") {
                Ok(Object::Dictionary(f)) => f.remove(b"XFA"),
                _ => None,
            }
        }
        _ => None,
    };
    if xfa.is_some() {
        n += 1;
    }
    // Which action objects run something.
    let active: HashSet<ObjectId> =
        doc.objects.iter().filter(|(_, o)| o.as_dict().is_ok_and(is_active)).map(|(id, _)| *id).collect();
    let runs = |o: &Object| match o {
        Object::Reference(id) => active.contains(id),
        Object::Dictionary(d) => is_active(d),
        _ => false,
    };
    each_dict(doc, |d| {
        // Additional actions run on events: opening, closing, printing,
        // focusing or changing a field. Each is a script or something like it.
        if d.remove(b"AA").is_some() {
            n += 1;
        }
        for key in [&b"OpenAction"[..], b"A"] {
            if d.get(key).is_ok_and(runs) {
                d.remove(key);
                n += 1;
            }
        }
        // An action's follow-up actions.
        if let Ok(next) = d.get(b"Next")
            && match next {
                Object::Array(items) => items.iter().any(runs),
                other => runs(other),
            }
        {
            d.remove(b"Next");
            n += 1;
        }
    });
    Ok(n)
}

fn is_active(d: &Dictionary) -> bool {
    name_of(d, b"S").is_some_and(|s| ACTIVE.contains(&s))
}

/// How many entries a name tree holds.
fn count_names(doc: &Document, node: &Dictionary, depth: u32) -> u32 {
    if depth > 32 {
        return 0;
    }
    let mut n = node.get(b"Names").and_then(Object::as_array).map_or(0, |a| a.len() as u32 / 2);
    if let Ok(kids) = node.get(b"Kids").and_then(Object::as_array) {
        for kid in kids {
            if let Some(k) = deref_dict(doc, kid) {
                n += count_names(doc, &k, depth + 1);
            }
        }
    }
    n
}

// ---- Hidden layers -----------------------------------------------------------------------

fn hidden_layers(doc: &mut Document) -> Result<u32> {
    let root = catalog_id(doc)?;
    let Some(props) = doc
        .get_dictionary(root)
        .ok()
        .and_then(|c| c.get(b"OCProperties").ok())
        .and_then(|p| deref_dict(doc, p))
    else {
        return Ok(0);
    };
    let all: Vec<ObjectId> = props
        .get(b"OCGs")
        .and_then(Object::as_array)
        .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
        .unwrap_or_default();
    let config = props.get(b"D").ok().and_then(|d| deref_dict(doc, d)).unwrap_or_default();
    let refs = |key: &[u8]| -> HashSet<ObjectId> {
        config
            .get(key)
            .and_then(Object::as_array)
            .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
            .unwrap_or_default()
    };
    let off: HashSet<ObjectId> = if name_of(&config, b"BaseState") == Some(b"OFF") {
        let on = refs(b"ON");
        all.iter().copied().filter(|g| !on.contains(g)).collect()
    } else {
        refs(b"OFF")
    };

    // Which optional content (a group, or a membership dictionary over
    // groups) is hidden.
    let hidden = |doc: &Document, oc: &Object| -> bool {
        let Ok(id) = oc.as_reference() else { return false };
        if off.contains(&id) {
            return true;
        }
        let Ok(d) = doc.get_dictionary(id) else { return false };
        if name_of(d, b"Type") != Some(b"OCMD") {
            return false;
        }
        let groups: Vec<ObjectId> = match d.get(b"OCGs") {
            Ok(Object::Array(a)) => a.iter().filter_map(|o| o.as_reference().ok()).collect(),
            Ok(Object::Reference(g)) => vec![*g],
            _ => return false,
        };
        let hid = |g: &ObjectId| off.contains(g);
        match name_of(d, b"P").unwrap_or(b"AnyOn") {
            b"AllOn" => groups.iter().any(hid),
            b"AnyOff" => !groups.is_empty() && !groups.iter().any(hid),
            b"AllOff" => !groups.iter().all(hid),
            _ => !groups.is_empty() && groups.iter().all(hid), // AnyOn
        }
    };

    let mut touched: HashSet<ObjectId> = HashSet::new();
    // Pages, then form XObjects: each content stream with its resources.
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for &page in &pages {
        let resources = lowlevel::effective_resources(doc, page)?;
        if !mentions_hidden(doc, &resources, &hidden) {
            continue;
        }
        let ops = lowlevel::page_operations(doc, page)?;
        let (kept, gone) = strip(doc, ops, &resources, &hidden);
        if gone.is_empty() {
            continue;
        }
        touched.extend(gone);
        let mut stream = lopdf::Stream::new(Dictionary::new(), lowlevel::encode(&kept)?);
        let _ = stream.compress();
        let content = doc.add_object(stream);
        doc.get_dictionary_mut(page).map_err(low)?.set("Contents", Object::Reference(content));
    }
    let forms: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter(|(_, o)| o.as_stream().is_ok_and(|s| name_of(&s.dict, b"Subtype") == Some(b"Form")))
        .map(|(id, _)| *id)
        .collect();
    for id in forms {
        let stream = doc.get_object(id).and_then(Object::as_stream).map_err(low)?.clone();
        let resources =
            stream.dict.get(b"Resources").ok().and_then(|r| deref_dict(doc, r)).unwrap_or_default();
        let resources = direct(doc, resources);
        if !mentions_hidden(doc, &resources, &hidden) {
            continue;
        }
        let ops = lowlevel::decode(&lowlevel::content_of(&stream)?)?;
        let (kept, gone) = strip(doc, ops, &resources, &hidden);
        if gone.is_empty() {
            continue;
        }
        touched.extend(gone);
        let mut dict = stream.dict.clone();
        dict.remove(b"Filter");
        dict.remove(b"DecodeParms");
        let mut updated = lopdf::Stream::new(dict, lowlevel::encode(&kept)?);
        let _ = updated.compress();
        *doc.get_object_mut(id).map_err(low)? = Object::Stream(updated);
    }
    // Annotations in hidden layers.
    for &page in &pages {
        let mut groups = Vec::new();
        let removed = remove_annots(doc, page, |doc, a| {
            let gone = a.get(b"OC").is_ok_and(|oc| hidden(doc, oc));
            if gone && let Ok(oc) = a.get(b"OC").and_then(Object::as_reference) {
                groups.push(oc);
            }
            gone
        });
        if removed > 0 {
            touched.extend(groups);
        }
    }
    // What is left is shown as ordinary content.
    doc.get_dictionary_mut(root).map_err(low)?.remove(b"OCProperties");
    each_dict(doc, |d| {
        d.remove(b"OC");
    });
    // Layers counted are groups whose content was removed.
    let mut layers: HashSet<ObjectId> = HashSet::new();
    for id in touched {
        if off.contains(&id) {
            layers.insert(id);
        } else if let Ok(d) = doc.get_dictionary(id)
            && let Ok(groups) = d.get(b"OCGs")
        {
            match groups {
                Object::Array(a) => {
                    layers.extend(a.iter().filter_map(|o| o.as_reference().ok()).filter(|g| off.contains(g)))
                }
                Object::Reference(g) if off.contains(g) => {
                    layers.insert(*g);
                }
                _ => {}
            }
        }
    }
    Ok(layers.len() as u32)
}

fn direct(doc: &Document, mut res: Dictionary) -> Dictionary {
    for (_, value) in res.iter_mut() {
        if let Some(d) = deref_dict(doc, value) {
            *value = Object::Dictionary(d);
        }
    }
    res
}

/// Whether the resources name anything in a hidden layer: a marked-content
/// property, or an XObject with `/OC`.
fn mentions_hidden(
    doc: &Document,
    resources: &Dictionary,
    hidden: &impl Fn(&Document, &Object) -> bool,
) -> bool {
    let in_dict = |key: &[u8], f: &dyn Fn(&Object) -> bool| {
        resources.get(key).ok().and_then(|o| deref_dict(doc, o)).is_some_and(|d| d.iter().any(|(_, v)| f(v)))
    };
    in_dict(b"Properties", &|v| hidden(doc, v))
        || in_dict(b"XObject", &|v| {
            v.as_reference()
                .ok()
                .and_then(|id| doc.get_object(id).ok())
                .and_then(|o| o.as_stream().ok())
                .and_then(|s| s.dict.get(b"OC").ok())
                .is_some_and(|oc| hidden(doc, oc))
        })
}

/// Drops marked content in hidden layers and hidden XObjects from `ops`.
/// Returns what is kept and the optional content objects that hid something.
fn strip(
    doc: &Document,
    ops: Vec<Operation>,
    resources: &Dictionary,
    hidden: &impl Fn(&Document, &Object) -> bool,
) -> (Vec<Operation>, Vec<ObjectId>) {
    let props = resources.get(b"Properties").ok().and_then(|o| deref_dict(doc, o)).unwrap_or_default();
    let xobjects = resources.get(b"XObject").ok().and_then(|o| deref_dict(doc, o)).unwrap_or_default();
    let mut kept = Vec::with_capacity(ops.len());
    let mut gone = Vec::new();
    // Depth of marked content while inside a hidden section; 0 when not.
    let mut skipping = 0u32;
    for op in ops {
        let name = |i: usize| op.operands.get(i).and_then(|o| o.as_name().ok());
        match op.operator.as_str() {
            "BMC" | "BDC" if skipping > 0 => skipping += 1,
            "EMC" if skipping > 0 => skipping -= 1,
            _ if skipping > 0 => {}
            "BDC" if name(0) == Some(b"OC") => {
                let oc = name(1).and_then(|n| props.get(n).ok());
                match oc {
                    Some(oc) if hidden(doc, oc) => {
                        skipping = 1;
                        if let Ok(id) = oc.as_reference() {
                            gone.push(id);
                        }
                    }
                    _ => kept.push(op),
                }
            }
            "Do" => {
                let oc = name(0)
                    .and_then(|n| xobjects.get(n).ok())
                    .and_then(|v| v.as_reference().ok())
                    .and_then(|id| doc.get_object(id).ok())
                    .and_then(|o| o.as_stream().ok())
                    .and_then(|s| s.dict.get(b"OC").ok());
                match oc {
                    Some(oc) if hidden(doc, oc) => {
                        if let Ok(id) = oc.as_reference() {
                            gone.push(id);
                        }
                    }
                    _ => kept.push(op),
                }
            }
            _ => kept.push(op),
        }
    }
    (kept, gone)
}
