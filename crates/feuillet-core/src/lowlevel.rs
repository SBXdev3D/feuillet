//! Object-level work PDFium has no API for, done with `lopdf` on the saved
//! bytes: dropping objects nothing refers to any more, copying form XObjects
//! into a page's own content, and removing form fields.
//!
//! PDFium writes every object it has ever loaded, referenced or not. An image
//! removed from a page, a deleted page or annotation, the old value of a field:
//! all stay in the saved file, where any PDF tool can find them. Everything
//! here goes through [`rewrite`], which drops such objects before writing.

use std::collections::{BTreeMap, HashSet};

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId, Stream};

use pdfium_render::prelude::Pdfium;

use crate::engine::OpenDocument;
use crate::error::{Error, Result};
use crate::geometry::Rect;

/// Loads `pdf`, lets `f` change it, drops unreferenced objects, and writes it
/// again, encrypted as before if it was.
pub(crate) fn rewrite<R>(
    pdf: &[u8],
    password: Option<&str>,
    f: impl FnOnce(&mut Document) -> Result<R>,
) -> Result<(Vec<u8>, R)> {
    let mut doc = load(pdf, password)?;
    let value = f(&mut doc)?;
    doc.prune_objects();
    if let Some(state) = doc.encryption_state.take()
        && !doc.is_encrypted()
    {
        doc.encrypt(&state).map_err(low)?;
    }
    let mut out = Vec::with_capacity(pdf.len());
    doc.save_to(&mut out).map_err(|e| Error::Pdfium(format!("could not write the file: {e}")))?;
    Ok((out, value))
}

/// Reads `pdf`'s objects, decrypted.
pub(crate) fn load(pdf: &[u8], password: Option<&str>) -> Result<Document> {
    let password = password.unwrap_or("");
    let user = open_password_of(pdf, password);
    let options = LoadOptions::with_password(user.as_deref().unwrap_or(password));
    Document::load_mem_with_options(pdf, options).map_err(low)
}

/// The padding of PDF passwords (PDF 2.0, 7.6.4.3.2).
const PAD: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08, 0x2E,
    0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

/// When `password` is the owner (permissions) password of an RC4 or
/// AES-128 file (revisions 2 to 4), the open password it unlocks. lopdf
/// decrypts with whichever password it is given as if it were the open
/// password, which for these revisions gives garbage; the open password is
/// recovered from the owner password as in PDF 2.0, algorithm 7.
fn open_password_of(pdf: &[u8], password: &str) -> Option<String> {
    use md5::{Digest, Md5};
    if password.is_empty() || memchr::memmem::find(pdf, b"/Encrypt").is_none() {
        return None;
    }
    // Without a password lopdf leaves the objects encrypted but reads the
    // encryption dictionary.
    let raw = Document::load_mem(pdf).ok()?;
    let dict = raw.get_encrypted().ok()?;
    let revision = dict.get(b"R").and_then(Object::as_i64).ok()?;
    if !(2..=4).contains(&revision) || raw.authenticate_user_password(password).is_ok() {
        return None;
    }
    raw.authenticate_owner_password(password).ok()?;
    let owner_value = dict.get(b"O").and_then(Object::as_str).ok()?;
    let n = if revision == 2 {
        5
    } else {
        (dict.get(b"Length").and_then(Object::as_i64).unwrap_or(40) / 8) as usize
    };
    let mut padded: Vec<u8> =
        password.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).take(32).collect();
    padded.extend_from_slice(&PAD[..32 - padded.len()]);
    let mut hash = Md5::digest(&padded).to_vec();
    if revision >= 3 {
        for _ in 0..50 {
            hash = Md5::digest(&hash[..n]).to_vec();
        }
    }
    let key = &hash[..n.min(16)];
    let mut user = owner_value.to_vec();
    if revision == 2 {
        user = rc4(key, &user);
    } else {
        for i in (0..=19u8).rev() {
            let k: Vec<u8> = key.iter().map(|b| b ^ i).collect();
            user = rc4(&k, &user);
        }
    }
    // The open password is what comes before the padding.
    if user.len() != 32 {
        return None;
    }
    let len = (0..=32).find(|&i| user[i..] == PAD[..32 - i])?;
    let open: String = user[..len].iter().map(|&b| char::from(b)).collect();
    raw.authenticate_user_password(&open).ok()?;
    Some(open)
}

fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s: Vec<u8> = (0..=255).collect();
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, j as usize);
    }
    let (mut i, mut j) = (0u8, 0u8);
    data.iter()
        .map(|&b| {
            i = i.wrapping_add(1);
            j = j.wrapping_add(s[i as usize]);
            s.swap(i as usize, j as usize);
            b ^ s[s[i as usize].wrapping_add(s[j as usize]) as usize]
        })
        .collect()
}

/// Runs `f` on the open document's objects, then reloads the document from
/// the result. Fails, changing nothing, if the file cannot be rewritten.
pub(crate) fn apply<'p, R>(
    d: &mut OpenDocument<'p>,
    pdfium: &'p Pdfium,
    f: impl FnOnce(&mut Document) -> Result<R>,
) -> Result<R> {
    let bytes = d.pdf.save_to_bytes()?;
    let (bytes, value) = rewrite(&bytes, d.password.as_deref(), f)?;
    d.pdf = pdfium.load_pdf_from_byte_vec(bytes, d.password.as_deref())?;
    Ok(value)
}

/// The bytes to write when saving: `pdf` without unreferenced objects. If the
/// file cannot be rewritten, or the result does not load back with the same
/// pages, `pdf` itself.
pub(crate) fn cleaned(pdfium: &Pdfium, pdf: Vec<u8>, password: Option<&str>) -> Vec<u8> {
    let Ok((clean, ())) = rewrite(&pdf, password, |_| Ok(())) else { return pdf };
    let pages = |bytes: &[u8]| pdfium.load_pdf_from_byte_slice(bytes, password).map(|d| d.pages().len()).ok();
    match (pages(&clean), pages(&pdf)) {
        (Some(a), Some(b)) if a == b => clean,
        _ => pdf,
    }
}

pub(crate) fn low(err: lopdf::Error) -> Error {
    Error::Pdfium(format!("could not rewrite the file: {err}"))
}

/// The page object of zero-based page `index`.
pub(crate) fn page_id(doc: &Document, index: u32) -> Result<ObjectId> {
    doc.get_pages()
        .get(&(index + 1))
        .copied()
        .ok_or_else(|| Error::InvalidRequest(format!("no page {index}")))
}

// ---- Form fields ------------------------------------------------------------

/// Removes the form fields whose widgets on page `index` overlap `area`: the
/// widgets go from the page, and a field left without widgets goes from the
/// form, with its value. Returns how many widgets were removed.
pub(crate) fn remove_fields(doc: &mut Document, index: u32, area: Rect) -> Result<u32> {
    let page = page_id(doc, index)?;
    let annots: Vec<Object> = match doc.get_dictionary(page).map_err(low)?.get(b"Annots") {
        Ok(Object::Array(a)) => a.clone(),
        Ok(Object::Reference(id)) => {
            doc.get_object(*id).and_then(Object::as_array).cloned().unwrap_or_default()
        }
        _ => return Ok(0),
    };
    let mut gone = Vec::new();
    let mut kept = Vec::new();
    for a in annots {
        let id = a.as_reference().ok();
        let dict = match &a {
            Object::Reference(id) => doc.get_dictionary(*id).ok(),
            Object::Dictionary(d) => Some(d),
            _ => None,
        };
        let widget =
            dict.is_some_and(|d| d.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Widget"));
        let over = dict.and_then(|d| rect_of(doc, d)).is_some_and(|r| crate::content::intersects(&r, &area));
        match (widget && over, id) {
            (true, Some(id)) => gone.push(id),
            (true, None) => {} // a direct widget: dropped with the array entry
            _ => kept.push(a),
        }
    }
    let removed = gone.len() as u32;
    if removed == 0 {
        return Ok(0);
    }
    doc.get_dictionary_mut(page).map_err(low)?.set("Annots", Object::Array(kept));
    for widget in gone {
        detach(doc, widget)?;
    }
    Ok(removed)
}

/// Takes a widget (or a field emptied of its kids) out of the field tree,
/// climbing up while parents are left empty.
fn detach(doc: &mut Document, node: ObjectId) -> Result<()> {
    let parent =
        doc.get_dictionary(node).ok().and_then(|d| d.get(b"Parent").and_then(Object::as_reference).ok());
    let list = match parent {
        Some(p) => doc.get_dictionary_mut(p).map_err(low)?.get_mut(b"Kids").ok(),
        None => {
            let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(low)?;
            let form = match doc.get_dictionary(root).map_err(low)?.get(b"AcroForm") {
                Ok(Object::Reference(id)) => Some(*id),
                _ => None,
            };
            match form {
                Some(id) => doc.get_dictionary_mut(id).map_err(low)?.get_mut(b"Fields").ok(),
                None => doc
                    .get_dictionary_mut(root)
                    .map_err(low)?
                    .get_mut(b"AcroForm")
                    .ok()
                    .and_then(|f| f.as_dict_mut().ok())
                    .and_then(|f| f.get_mut(b"Fields").ok()),
            }
        }
    };
    let Some(Object::Array(list)) = list else { return Ok(()) };
    list.retain(|o| o.as_reference().ok() != Some(node));
    let empty = list.is_empty();
    if let (Some(p), true) = (parent, empty) {
        detach(doc, p)?;
    }
    Ok(())
}

fn rect_of(doc: &Document, dict: &Dictionary) -> Option<Rect> {
    let arr = match dict.get(b"Rect").ok()? {
        Object::Array(a) => a.clone(),
        Object::Reference(id) => doc.get_object(*id).ok()?.as_array().ok()?.clone(),
        _ => return None,
    };
    let n: Vec<f32> = arr.iter().filter_map(|o| o.as_float().ok()).collect();
    let [a, b, c, d] = n[..] else { return None };
    Some(Rect { left: a, bottom: b, right: c, top: d }.normalized())
}

// ---- Copying forms into the page ----------------------------------------------

/// Replaces each form XObject that page `index` draws and that draws text
/// (itself or through forms inside it) with a copy of its content, so the
/// text becomes the page's own and can be removed one character at a time.
/// Other pages that use the same forms are not affected. Returns how many
/// forms were copied.
pub(crate) fn inline_text_forms(doc: &mut Document, index: u32) -> Result<u32> {
    let page = page_id(doc, index)?;
    let mut resources = effective_resources(doc, page)?;
    let mut ops = page_operations(doc, page)?;
    let mut copied = 0;
    let mut inlined: HashSet<Vec<u8>> = HashSet::new();
    let mut inlined_ids: HashSet<ObjectId> = HashSet::new();
    // Forms inside forms come to the top a level at a time.
    for _ in 0..8 {
        let mut out = Vec::with_capacity(ops.len());
        let mut changed = false;
        for op in ops {
            let form = (op.operator == "Do")
                .then(|| op.operands.first().and_then(|o| o.as_name().ok()).map(<[u8]>::to_vec))
                .flatten()
                .and_then(|name| form_named(doc, &resources, &name).map(|f| (name, f)));
            match form {
                Some((name, (id, stream))) if draws_text(doc, &stream, &mut HashSet::from([id])) => {
                    copied += 1;
                    changed = true;
                    inlined.insert(name.clone());
                    inlined_ids.insert(id);
                    let prefix = format!("Fl{copied}_");
                    out.extend(inline(doc, &mut resources, &name, &stream, &prefix)?);
                }
                _ => out.push(op),
            }
        }
        ops = out;
        if !changed {
            break;
        }
    }
    if copied == 0 {
        return Ok(0);
    }
    // Forget the copied forms the page no longer draws, so that a form only
    // this page used goes from the file with the text being redacted.
    let still_drawn: HashSet<&[u8]> = ops
        .iter()
        .filter(|op| op.operator == "Do")
        .filter_map(|op| op.operands.first()?.as_name().ok())
        .collect();
    if let Ok(Object::Dictionary(xobjects)) = resources.get_mut(b"XObject") {
        for name in &inlined {
            if !still_drawn.contains(name.as_slice()) {
                xobjects.remove(name);
            }
        }
    }
    let data = encode(&ops)?;
    let mut stream = Stream::new(Dictionary::new(), data);
    let _ = stream.compress();
    let content = doc.add_object(stream);
    let page_dict = doc.get_dictionary_mut(page).map_err(low)?;
    page_dict.set("Contents", Object::Reference(content));
    page_dict.set("Resources", Object::Dictionary(resources));
    forget_undrawn(doc, inlined_ids)?;
    Ok(copied)
}

/// Removes forms in `candidates` that nothing draws any more from every
/// resource dictionary, so they leave the file. Other pages often share one
/// resource dictionary that lists forms they never draw.
fn forget_undrawn(doc: &mut Document, mut candidates: HashSet<ObjectId>) -> Result<()> {
    // What every page and every other form draws.
    let drawn_by = |ops: &[Operation], resources: &Dictionary, out: &mut HashSet<ObjectId>| {
        let Some(xobjects) = resources.get(b"XObject").ok().and_then(|x| deref_dict(doc, x)) else { return };
        for op in ops.iter().filter(|op| op.operator == "Do") {
            if let Some(id) = op
                .operands
                .first()
                .and_then(|n| n.as_name().ok())
                .and_then(|n| xobjects.get(n).ok())
                .and_then(|r| r.as_reference().ok())
            {
                out.insert(id);
            }
        }
    };
    let mut drawn = HashSet::new();
    for (_, page) in doc.get_pages() {
        let Ok(ops) = page_operations(doc, page) else { return Ok(()) }; // unreadable: keep everything
        drawn_by(&ops, &effective_resources(doc, page)?, &mut drawn);
    }
    for (id, obj) in &doc.objects {
        let Ok(stream) = obj.as_stream() else { continue };
        let form = stream.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Form");
        if !form || candidates.contains(id) {
            continue;
        }
        let Ok(ops) = content_of(stream).and_then(|d| decode(&d)) else { return Ok(()) };
        let resources =
            stream.dict.get(b"Resources").ok().and_then(|r| deref_dict(doc, r)).unwrap_or_default();
        drawn_by(&ops, &resources, &mut drawn);
    }
    candidates.retain(|id| !drawn.contains(id));
    if candidates.is_empty() {
        return Ok(());
    }

    // Dictionaries that list XObjects: direct ones under an XObject key, and
    // objects an XObject key points to.
    let mut lists: HashSet<ObjectId> = HashSet::new();
    fn walk(obj: &mut Object, dead: &HashSet<ObjectId>, lists: &mut HashSet<ObjectId>) {
        match obj {
            Object::Dictionary(d) => walk_dict(d, dead, lists),
            Object::Stream(s) => walk_dict(&mut s.dict, dead, lists),
            Object::Array(a) => a.iter_mut().for_each(|o| walk(o, dead, lists)),
            _ => {}
        }
    }
    fn walk_dict(d: &mut Dictionary, dead: &HashSet<ObjectId>, lists: &mut HashSet<ObjectId>) {
        for (key, value) in d.iter_mut() {
            match value {
                Object::Dictionary(x) if key == b"XObject" => {
                    x.as_hashmap_mut().retain(|_, v| !v.as_reference().is_ok_and(|r| dead.contains(&r)));
                }
                Object::Reference(r) if key == b"XObject" => {
                    lists.insert(*r);
                }
                other => walk(other, dead, lists),
            }
        }
    }
    for obj in doc.objects.values_mut() {
        walk(obj, &candidates, &mut lists);
    }
    for id in lists {
        if let Ok(d) = doc.get_dictionary_mut(id) {
            d.as_hashmap_mut().retain(|_, v| !v.as_reference().is_ok_and(|r| candidates.contains(&r)));
        }
    }
    Ok(())
}

/// The page's resources, inherited ones included, as one direct dictionary
/// whose category dictionaries are direct too, so names can be added to it
/// without touching other pages.
pub(crate) fn effective_resources(doc: &Document, page: ObjectId) -> Result<Dictionary> {
    let mut node = Some(page);
    let mut seen = HashSet::new();
    while let Some(id) = node {
        if !seen.insert(id) {
            break;
        }
        let dict = doc.get_dictionary(id).map_err(low)?;
        if let Ok(res) = dict.get(b"Resources") {
            return Ok(direct_categories(doc, deref_dict(doc, res).unwrap_or_default()));
        }
        node = dict.get(b"Parent").and_then(Object::as_reference).ok();
    }
    Ok(Dictionary::new())
}

fn direct_categories(doc: &Document, mut res: Dictionary) -> Dictionary {
    for (_, value) in res.iter_mut() {
        if let Some(d) = deref_dict(doc, value) {
            *value = Object::Dictionary(d);
        }
    }
    res
}

pub(crate) fn deref_dict(doc: &Document, obj: &Object) -> Option<Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d.clone()),
        Object::Reference(id) => doc.get_dictionary(*id).ok().cloned(),
        _ => None,
    }
}

/// The page's content streams, decoded and joined.
pub(crate) fn page_operations(doc: &Document, page: ObjectId) -> Result<Vec<Operation>> {
    let mut data = Vec::new();
    for id in doc.get_page_contents(page) {
        let stream = doc.get_object(id).and_then(Object::as_stream).map_err(low)?;
        data.extend(content_of(stream)?);
        data.push(b'\n');
    }
    decode(&data)
}

pub(crate) fn content_of(stream: &Stream) -> Result<Vec<u8>> {
    if stream.dict.get(b"Filter").is_ok() {
        stream.decompressed_content().map_err(low)
    } else {
        Ok(stream.content.clone())
    }
}

pub(crate) fn decode(data: &[u8]) -> Result<Vec<Operation>> {
    let ops = Content::decode(data).map_err(low)?.operations;
    // An inline image lopdf could not read comes back empty: refuse rather
    // than drop it.
    if ops.iter().any(|op| op.operator == "BI" && op.operands.is_empty()) {
        return Err(Error::Pdfium("an inline image on this page could not be read".into()));
    }
    Ok(ops)
}

/// The form XObject called `name` in `resources`, with its object id.
fn form_named(doc: &Document, resources: &Dictionary, name: &[u8]) -> Option<(ObjectId, Stream)> {
    let xobjects = deref_dict(doc, resources.get(b"XObject").ok()?)?;
    let id = xobjects.get(name).ok()?.as_reference().ok()?;
    let stream = doc.get_object(id).ok()?.as_stream().ok()?;
    let form = stream.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Form");
    form.then(|| (id, stream.clone()))
}

/// Whether a form draws text, itself or through the forms it draws.
fn draws_text(doc: &Document, form: &Stream, seen: &mut HashSet<ObjectId>) -> bool {
    let Ok(data) = content_of(form) else { return true }; // unreadable: assume so
    let Ok(ops) = Content::decode(&data).map(|c| c.operations) else { return true };
    let resources = form.dict.get(b"Resources").ok().and_then(|r| deref_dict(doc, r)).unwrap_or_default();
    ops.iter().any(|op| match op.operator.as_str() {
        "Tj" | "TJ" | "'" | "\"" => true,
        "Do" => op
            .operands
            .first()
            .and_then(|o| o.as_name().ok())
            .and_then(|n| form_named(doc, &resources, n))
            .is_some_and(|(id, inner)| seen.insert(id) && draws_text(doc, &inner, seen)),
        _ => false,
    })
}

/// The operations that draw form `stream` in place of `/name Do`: its content
/// wrapped in its matrix and clipped to its box, with its resources added to
/// `resources` under names starting with `prefix`.
fn inline(
    doc: &Document,
    resources: &mut Dictionary,
    _name: &[u8],
    stream: &Stream,
    prefix: &str,
) -> Result<Vec<Operation>> {
    let form_res = match stream.dict.get(b"Resources") {
        Ok(r) => deref_dict(doc, r).unwrap_or_default(),
        Err(_) => resources.clone(), // a form without resources uses the page's
    };
    // Add every resource under a new name, remembering the renames.
    let mut renames: BTreeMap<(Vec<u8>, Vec<u8>), Vec<u8>> = BTreeMap::new();
    for (category, value) in form_res.iter() {
        let Some(entries) = deref_dict(doc, value) else { continue };
        if !matches!(
            category.as_slice(),
            b"Font" | b"XObject" | b"ExtGState" | b"ColorSpace" | b"Pattern" | b"Shading" | b"Properties"
        ) {
            continue;
        }
        let target = resources
            .as_hashmap()
            .get(category.as_slice())
            .and_then(|o| deref_dict(doc, o))
            .unwrap_or_default();
        let mut target = target;
        for (key, obj) in entries.iter() {
            let new = [prefix.as_bytes(), key].concat();
            target.set(new.clone(), obj.clone());
            renames.insert((category.clone(), key.clone()), new);
        }
        resources.set(category.clone(), Object::Dictionary(target));
    }
    let rename = |category: &[u8], obj: &mut Object| {
        if let Object::Name(n) = obj
            && let Some(new) = renames.get(&(category.to_vec(), n.clone()))
        {
            *n = new.clone();
        }
    };

    let mut ops = decode(&content_of(stream)?)?;
    for op in &mut ops {
        let last = op.operands.len().saturating_sub(1);
        match op.operator.as_str() {
            "Tf" => op.operands.first_mut().into_iter().for_each(|o| rename(b"Font", o)),
            "Do" => op.operands.first_mut().into_iter().for_each(|o| rename(b"XObject", o)),
            "gs" => op.operands.first_mut().into_iter().for_each(|o| rename(b"ExtGState", o)),
            "cs" | "CS" => op.operands.first_mut().into_iter().for_each(|o| rename(b"ColorSpace", o)),
            "sh" => op.operands.first_mut().into_iter().for_each(|o| rename(b"Shading", o)),
            "scn" | "SCN" => op.operands.get_mut(last).into_iter().for_each(|o| rename(b"Pattern", o)),
            "BDC" | "DP" => op.operands.get_mut(1).into_iter().for_each(|o| rename(b"Properties", o)),
            "BI" => {
                if let Some(Object::Stream(img)) = op.operands.first_mut() {
                    for key in [&b"CS"[..], b"ColorSpace"] {
                        if let Ok(o) = img.dict.get_mut(key) {
                            rename(b"ColorSpace", o);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let matrix: Vec<Object> = match stream.dict.get(b"Matrix") {
        Ok(Object::Array(m)) if m.len() == 6 => m.clone(),
        _ => [1i64, 0, 0, 1, 0, 0].map(Object::from).to_vec(),
    };
    let mut out = vec![Operation::new("q", vec![]), Operation::new("cm", matrix)];
    if let Ok(Object::Array(b)) = stream.dict.get(b"BBox") {
        let n: Vec<f32> = b.iter().filter_map(|o| o.as_float().ok()).collect();
        if let [x0, y0, x1, y1] = n[..] {
            let (x, y, w, h) = (x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
            out.push(Operation::new("re", vec![x.into(), y.into(), w.into(), h.into()]));
            out.push(Operation::new("W", vec![]));
            out.push(Operation::new("n", vec![]));
        }
    }
    out.extend(ops);
    out.push(Operation::new("Q", vec![]));
    Ok(out)
}

/// Writes operations as content, with inline images in their own syntax.
pub(crate) fn encode(ops: &[Operation]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut plain = Vec::new();
    let flush = |plain: &mut Vec<Operation>, out: &mut Vec<u8>| -> Result<()> {
        if !plain.is_empty() {
            out.extend(Content { operations: std::mem::take(plain) }.encode().map_err(low)?);
            out.push(b'\n');
        }
        Ok(())
    };
    for op in ops {
        match (op.operator.as_str(), op.operands.first()) {
            ("BI", Some(Object::Stream(img))) => {
                flush(&mut plain, &mut out)?;
                out.extend_from_slice(b"BI");
                for (key, value) in img.dict.iter() {
                    out.push(b' ');
                    out.extend(
                        Content {
                            operations: vec![Operation::new(
                                "",
                                vec![Object::Name(key.clone()), value.clone()],
                            )],
                        }
                        .encode()
                        .map_err(low)?,
                    );
                }
                out.extend_from_slice(b" ID ");
                out.extend_from_slice(&img.content);
                out.extend_from_slice(b"\nEI\n");
            }
            _ => plain.push(op.clone()),
        }
    }
    flush(&mut plain, &mut out)?;
    Ok(out)
}

/// Makes annotation `reply` on page `index` a reply to annotation `parent`
/// (/IRT), moving the parent into its own object first if it is written
/// inline in the page's list.
pub(crate) fn link_reply(doc: &mut Document, index: u32, reply: u32, parent: u32) -> Result<()> {
    let page = page_id(doc, index)?;
    let (list_id, mut list) = annots(doc, page)?;
    let id_of = |doc: &mut Document, list: &mut Vec<Object>, i: u32| -> Result<ObjectId> {
        let slot = list.get_mut(i as usize).ok_or_else(|| Error::Pdfium(format!("no annotation {i}")))?;
        match slot {
            Object::Reference(id) => Ok(*id),
            Object::Dictionary(d) => {
                let id = doc.add_object(Object::Dictionary(d.clone()));
                *slot = Object::Reference(id);
                Ok(id)
            }
            _ => Err(Error::Pdfium(format!("annotation {i} is unreadable"))),
        }
    };
    let parent_id = id_of(doc, &mut list, parent)?;
    let reply_id = id_of(doc, &mut list, reply)?;
    doc.get_dictionary_mut(reply_id).map_err(low)?.set("IRT", Object::Reference(parent_id));
    set_annots(doc, page, list_id, list)
}

/// A page's annotation list, and the object holding it if it is not written
/// in the page itself. A page without one gives an empty list.
pub(crate) fn annots(doc: &Document, page: ObjectId) -> Result<(Option<ObjectId>, Vec<Object>)> {
    match doc.get_dictionary(page).map_err(low)?.get(b"Annots") {
        Err(_) => Ok((None, Vec::new())),
        Ok(Object::Reference(id)) => {
            Ok((Some(*id), doc.get_object(*id).map_err(low)?.as_array().map_err(low)?.clone()))
        }
        Ok(Object::Array(a)) => Ok((None, a.clone())),
        Ok(_) => Err(Error::Pdfium("the page's annotation list is unreadable".into())),
    }
}

pub(crate) fn set_annots(
    doc: &mut Document,
    page: ObjectId,
    list_id: Option<ObjectId>,
    list: Vec<Object>,
) -> Result<()> {
    match list_id {
        Some(id) => *doc.get_object_mut(id).map_err(low)? = Object::Array(list),
        None => doc.get_dictionary_mut(page).map_err(low)?.set("Annots", Object::Array(list)),
    }
    Ok(())
}
