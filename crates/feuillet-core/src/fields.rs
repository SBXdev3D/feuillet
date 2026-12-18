//! Creating form fields: text fields, checkboxes, and combo and list boxes
//! added to any page, then renamed, changed or deleted.
//!
//! Fields are written with lopdf as one dictionary that is both the field and
//! its widget, with an appearance of their own so every reader shows them
//! without regenerating anything. Filling them goes through the form code in
//! `forms.rs`, like any other field.

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use serde::{Deserialize, Serialize};

use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::geometry::Rect;
use crate::history::Edited;
use crate::lowlevel::{self, low};

const REQUIRED: i64 = 1 << 1;
const MULTILINE: i64 = 1 << 12;
const COMBO: i64 = 1 << 17;
const EDIT: i64 = 1 << 18;

/// What kind of field to make, and its settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NewField {
    Text { multiline: bool },
    Checkbox,
    ComboBox { options: Vec<String>, editable: bool },
    ListBox { options: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldSpec {
    /// The field's name; no dots, and unique in the document.
    pub name: String,
    pub field: NewField,
    pub required: bool,
}

impl Engine {
    /// Adds a field on page `page` covering `rect` (PDF space).
    pub fn add_field(&self, doc: DocId, page: u32, rect: Rect, spec: FieldSpec) -> Result<Edited<()>> {
        check_spec(&spec)?;
        let rect = rect.normalized();
        if !rect.is_finite() || rect.right - rect.left < 4.0 || rect.top - rect.bottom < 4.0 {
            return Err(Error::InvalidRequest("a field needs a box at least 4 points wide and high".into()));
        }
        let rotation = self.page_geometry(doc, page)?.rotation;
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                lowlevel::apply(d, pdfium, |l| add(l, page, rect, rotation, &spec))?;
                Ok(((), Some(vec![page])))
            })
        })
    }

    /// Changes field `name`: its name, whether it is required, and its
    /// kind's settings. The kind itself stays.
    pub fn update_field(&self, doc: DocId, name: String, spec: FieldSpec) -> Result<Edited<()>> {
        check_spec(&spec)?;
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let pages = lowlevel::apply(d, pdfium, |l| update(l, &name, &spec))?;
                Ok(((), Some(pages)))
            })
        })
    }

    /// Deletes field `name`, its widgets and its value.
    pub fn delete_field(&self, doc: DocId, name: String) -> Result<Edited<()>> {
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let pages = lowlevel::apply(d, pdfium, |l| delete(l, &name))?;
                Ok(((), Some(pages)))
            })
        })
    }
}

fn check_spec(spec: &FieldSpec) -> Result<()> {
    let name = spec.name.trim();
    if name.is_empty() || name.contains('.') || name.len() > 200 {
        return Err(Error::InvalidRequest("a field name can't be empty or contain a dot".into()));
    }
    if let NewField::ComboBox { options, .. } | NewField::ListBox { options } = &spec.field
        && options.iter().all(|o| o.trim().is_empty())
    {
        return Err(Error::InvalidRequest("a list needs at least one option".into()));
    }
    Ok(())
}

fn options_of(field: &NewField) -> Vec<String> {
    match field {
        NewField::ComboBox { options, .. } | NewField::ListBox { options } => {
            options.iter().map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect()
        }
        _ => Vec::new(),
    }
}

fn flags(spec: &FieldSpec) -> i64 {
    let kind = match &spec.field {
        NewField::Text { multiline: true } => MULTILINE,
        NewField::ComboBox { editable, .. } => COMBO | if *editable { EDIT } else { 0 },
        _ => 0,
    };
    kind | if spec.required { REQUIRED } else { 0 }
}

/// The form dictionary, made if missing, with Helvetica and ZapfDingbats as
/// its default resources.
fn acroform(doc: &mut Document) -> Result<ObjectId> {
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(low)?;
    let existing = doc.get_dictionary(root).map_err(low)?.get(b"AcroForm").ok().cloned();
    let id = match existing {
        Some(Object::Reference(r)) => r,
        Some(Object::Dictionary(d)) => {
            let id = doc.add_object(Object::Dictionary(d));
            doc.get_dictionary_mut(root).map_err(low)?.set("AcroForm", Object::Reference(id));
            id
        }
        _ => {
            let mut d = Dictionary::new();
            d.set("Fields", Object::Array(Vec::new()));
            let id = doc.add_object(Object::Dictionary(d));
            doc.get_dictionary_mut(root).map_err(low)?.set("AcroForm", Object::Reference(id));
            id
        }
    };
    let font = |doc: &mut Document, base: &[u8], winansi: bool| {
        let mut f = Dictionary::new();
        f.set("Type", Object::Name(b"Font".to_vec()));
        f.set("Subtype", Object::Name(b"Type1".to_vec()));
        f.set("BaseFont", Object::Name(base.to_vec()));
        if winansi {
            f.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
        }
        doc.add_object(Object::Dictionary(f))
    };
    let dr = doc.get_dictionary(id).map_err(low)?.get(b"DR").ok().cloned();
    let mut dr = match dr {
        Some(Object::Reference(r)) => doc.get_dictionary(r).map_err(low)?.clone(),
        Some(Object::Dictionary(d)) => d,
        _ => Dictionary::new(),
    };
    let fonts = dr.get(b"Font").ok().cloned();
    let mut fonts = match fonts {
        Some(Object::Reference(r)) => doc.get_dictionary(r).map_err(low)?.clone(),
        Some(Object::Dictionary(d)) => d,
        _ => Dictionary::new(),
    };
    if fonts.get(b"Helv").is_err() {
        fonts.set("Helv", Object::Reference(font(doc, b"Helvetica", true)));
    }
    if fonts.get(b"ZaDb").is_err() {
        fonts.set("ZaDb", Object::Reference(font(doc, b"ZapfDingbats", false)));
    }
    dr.set("Font", Object::Dictionary(fonts));
    let form = doc.get_dictionary_mut(id).map_err(low)?;
    form.set("DR", Object::Dictionary(dr));
    if form.get(b"DA").is_err() {
        form.set("DA", Object::String(b"/Helv 0 Tf 0 g".to_vec(), StringFormat::Literal));
    }
    if form.get(b"Fields").is_err() {
        form.set("Fields", Object::Array(Vec::new()));
    }
    Ok(id)
}

/// Every field's fully qualified name, with its object.
fn all_fields(doc: &Document) -> Vec<(String, ObjectId, Option<ObjectId>)> {
    let mut out = Vec::new();
    let Some(form) = form_dict(doc) else { return out };
    let top =
        form.get(b"Fields").ok().and_then(|f| resolve(doc, f).as_array().ok().cloned()).unwrap_or_default();
    let mut stack: Vec<(ObjectId, String, Option<ObjectId>)> =
        top.iter().rev().filter_map(|f| f.as_reference().ok()).map(|r| (r, String::new(), None)).collect();
    let mut seen = std::collections::HashSet::new();
    while let Some((id, parent, parent_id)) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Ok(d) = doc.get_dictionary(id) else { continue };
        let part = d.get(b"T").ok().and_then(|t| t.as_str().ok()).map(text).unwrap_or_default();
        let name = match (parent.is_empty(), part.is_empty()) {
            (true, _) => part,
            (false, true) => parent.clone(),
            (false, false) => format!("{parent}.{part}"),
        };
        if d.get(b"T").is_ok() {
            out.push((name.clone(), id, parent_id));
        }
        if let Ok(kids) = d.get(b"Kids").map(|k| resolve(doc, k)).and_then(Object::as_array) {
            stack.extend(
                kids.iter().rev().filter_map(|k| k.as_reference().ok()).map(|k| (k, name.clone(), Some(id))),
            );
        }
    }
    out
}

fn form_dict(doc: &Document) -> Option<&Dictionary> {
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).ok()?;
    let form = doc.get_dictionary(root).ok()?.get(b"AcroForm").ok()?;
    resolve(doc, form).as_dict().ok()
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(r) => doc.get_object(*r).unwrap_or(o),
        _ => o,
    }
}

fn text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xfe, 0xff]) {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        bytes.iter().map(|&b| b as char).collect()
    }
}

fn add(doc: &mut Document, page: u32, rect: Rect, rotation: u16, spec: &FieldSpec) -> Result<()> {
    let name = spec.name.trim().to_string();
    if all_fields(doc).iter().any(|(n, ..)| *n == name) {
        return Err(Error::InvalidRequest(format!("there is already a field named {name:?}")));
    }
    let page_id = lowlevel::page_id(doc, page)?;
    let form_id = acroform(doc)?;
    let fonts = {
        let form = doc.get_dictionary(form_id).map_err(low)?;
        let dr = form.get(b"DR").and_then(Object::as_dict).map_err(low)?;
        dr.get(b"Font").and_then(Object::as_dict).map_err(low)?.clone()
    };

    let mut w = Dictionary::new();
    w.set("Type", Object::Name(b"Annot".to_vec()));
    w.set("Subtype", Object::Name(b"Widget".to_vec()));
    w.set("T", crate::bookmarks::text_string(&name));
    w.set("Rect", Object::Array([rect.left, rect.bottom, rect.right, rect.top].map(Object::Real).to_vec()));
    w.set("P", Object::Reference(page_id));
    w.set("F", Object::Integer(4));
    let mut mk = Dictionary::new();
    mk.set("BC", Object::Array(vec![Object::Real(0.55), Object::Real(0.55), Object::Real(0.6)]));
    mk.set("BG", Object::Array(vec![1.into(), 1.into(), 1.into()]));
    if rotation != 0 {
        mk.set("R", Object::Integer(rotation as i64));
    }
    let ff = flags(spec);
    if ff != 0 {
        w.set("Ff", Object::Integer(ff));
    }
    let frame = frame(&rect, rotation);
    let mut ap = Dictionary::new();
    match &spec.field {
        NewField::Text { multiline } => {
            w.set("FT", Object::Name(b"Tx".to_vec()));
            let size = if *multiline { "10" } else { "0" };
            w.set("DA", Object::String(format!("/Helv {size} Tf 0 g").into_bytes(), StringFormat::Literal));
            ap.set("N", Object::Reference(doc.add_object(appearance(&frame, b"/Tx BMC EMC", None))));
        }
        NewField::Checkbox => {
            w.set("FT", Object::Name(b"Btn".to_vec()));
            w.set("V", Object::Name(b"Off".to_vec()));
            w.set("AS", Object::Name(b"Off".to_vec()));
            w.set("DA", Object::String(b"/ZaDb 0 Tf 0 g".to_vec(), StringFormat::Literal));
            mk.set("CA", Object::String(b"4".to_vec(), StringFormat::Literal));
            let (bw, bh) = (frame.0, frame.1);
            let size = bw.min(bh) * 0.8;
            let check = format!(
                "q BT /ZaDb {size:.2} Tf 0 g {:.2} {:.2} Td (4) Tj ET Q",
                (bw - 0.846 * size) / 2.0,
                (bh - 0.7 * size) / 2.0
            );
            let mut zadb = Dictionary::new();
            zadb.set("ZaDb", fonts.get(b"ZaDb").map_err(low)?.clone());
            let on = doc.add_object(appearance(&frame, check.as_bytes(), Some(zadb)));
            let off = doc.add_object(appearance(&frame, b"", None));
            let mut n = Dictionary::new();
            n.set("Yes", Object::Reference(on));
            n.set("Off", Object::Reference(off));
            ap.set("N", Object::Dictionary(n));
        }
        NewField::ComboBox { .. } | NewField::ListBox { .. } => {
            w.set("FT", Object::Name(b"Ch".to_vec()));
            let size = if matches!(spec.field, NewField::ListBox { .. }) { "11" } else { "0" };
            w.set("DA", Object::String(format!("/Helv {size} Tf 0 g").into_bytes(), StringFormat::Literal));
            w.set(
                "Opt",
                Object::Array(
                    options_of(&spec.field).iter().map(|o| crate::bookmarks::text_string(o)).collect(),
                ),
            );
            ap.set("N", Object::Reference(doc.add_object(appearance(&frame, b"/Tx BMC EMC", None))));
        }
    }
    w.set("MK", Object::Dictionary(mk));
    w.set("AP", Object::Dictionary(ap));
    let id = doc.add_object(Object::Dictionary(w));

    // On the page, and in the form.
    let annots = doc.get_dictionary(page_id).map_err(low)?.get(b"Annots").ok().cloned();
    match annots {
        Some(Object::Reference(r)) => {
            if let Ok(Object::Array(a)) = doc.get_object_mut(r) {
                a.push(Object::Reference(id));
            }
        }
        Some(Object::Array(mut a)) => {
            a.push(Object::Reference(id));
            doc.get_dictionary_mut(page_id).map_err(low)?.set("Annots", Object::Array(a));
        }
        _ => doc
            .get_dictionary_mut(page_id)
            .map_err(low)?
            .set("Annots", Object::Array(vec![Object::Reference(id)])),
    }
    let fields = doc.get_dictionary(form_id).map_err(low)?.get(b"Fields").ok().cloned();
    match fields {
        Some(Object::Reference(r)) => {
            if let Ok(Object::Array(a)) = doc.get_object_mut(r) {
                a.push(Object::Reference(id));
            }
        }
        Some(Object::Array(mut a)) => {
            a.push(Object::Reference(id));
            doc.get_dictionary_mut(form_id).map_err(low)?.set("Fields", Object::Array(a));
        }
        _ => doc
            .get_dictionary_mut(form_id)
            .map_err(low)?
            .set("Fields", Object::Array(vec![Object::Reference(id)])),
    }
    Ok(())
}

/// The appearance box as shown (width, height) and its rotation.
fn frame(rect: &Rect, rotation: u16) -> (f32, f32, u16) {
    let (w, h) = (rect.right - rect.left, rect.top - rect.bottom);
    if rotation % 180 == 90 { (h, w, rotation) } else { (w, h, rotation) }
}

/// A form XObject showing the field's background and border, then
/// `content`, upright as the page is shown.
fn appearance(frame: &(f32, f32, u16), content: &[u8], fonts: Option<Dictionary>) -> Object {
    let (w, h, rotation) = *frame;
    let mut body = format!(
        "q 1 1 1 rg 0 0 {w:.2} {h:.2} re f 0.55 0.55 0.6 RG 1 w 0.5 0.5 {:.2} {:.2} re S Q\n",
        w - 1.0,
        h - 1.0
    )
    .into_bytes();
    body.extend_from_slice(content);
    let theta = (rotation as f32).to_radians();
    let (sin, cos) = (theta.sin().round(), theta.cos().round());
    let mut dict = Dictionary::new();
    dict.set("Type", Object::Name(b"XObject".to_vec()));
    dict.set("Subtype", Object::Name(b"Form".to_vec()));
    dict.set("BBox", Object::Array(vec![0.into(), 0.into(), Object::Real(w), Object::Real(h)]));
    dict.set("Matrix", Object::Array([cos, sin, -sin, cos, 0.0, 0.0].map(Object::Real).to_vec()));
    if let Some(fonts) = fonts {
        let mut res = Dictionary::new();
        res.set("Font", Object::Dictionary(fonts));
        dict.set("Resources", Object::Dictionary(res));
    }
    Object::Stream(Stream::new(dict, body))
}

/// The field named `name`, its widgets, and the pages they are on.
fn find(doc: &Document, name: &str) -> Result<(ObjectId, Option<ObjectId>, Vec<ObjectId>)> {
    let (_, id, parent) = all_fields(doc)
        .into_iter()
        .find(|(n, ..)| n == name)
        .ok_or_else(|| Error::InvalidRequest(format!("no form field is named {name:?}")))?;
    let d = doc.get_dictionary(id).map_err(low)?;
    let mut widgets = Vec::new();
    if d.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Widget") {
        widgets.push(id);
    }
    if let Ok(kids) = d.get(b"Kids").map(|k| resolve(doc, k)).and_then(Object::as_array) {
        widgets.extend(kids.iter().filter_map(|k| k.as_reference().ok()));
    }
    Ok((id, parent, widgets))
}

fn pages_with(doc: &Document, widgets: &[ObjectId]) -> Vec<u32> {
    doc.get_pages()
        .into_iter()
        .filter(|(_, id)| {
            doc.get_dictionary(*id)
                .ok()
                .and_then(|p| p.get(b"Annots").ok())
                .and_then(|a| resolve(doc, a).as_array().ok())
                .is_some_and(|a| a.iter().any(|x| x.as_reference().is_ok_and(|r| widgets.contains(&r))))
        })
        .map(|(n, _)| n - 1)
        .collect()
}

fn update(doc: &mut Document, name: &str, spec: &FieldSpec) -> Result<Vec<u32>> {
    let (id, _, widgets) = find(doc, name)?;
    let new_name = spec.name.trim();
    let full = match name.rsplit_once('.') {
        Some((parent, _)) => format!("{parent}.{new_name}"),
        None => new_name.to_string(),
    };
    if full != name && all_fields(doc).iter().any(|(n, ..)| *n == full) {
        return Err(Error::InvalidRequest(format!("there is already a field named {full:?}")));
    }
    let d = doc.get_dictionary(id).map_err(low)?;
    let ft = d.get(b"FT").and_then(Object::as_name).map(<[u8]>::to_vec).unwrap_or_default();
    let old_ff = d.get(b"Ff").and_then(Object::as_i64).unwrap_or(0);
    let kind_ok = match &spec.field {
        NewField::Text { .. } => ft == b"Tx",
        NewField::Checkbox => ft == b"Btn",
        NewField::ComboBox { .. } => ft == b"Ch" && old_ff & COMBO != 0,
        NewField::ListBox { .. } => ft == b"Ch" && old_ff & COMBO == 0,
    };
    if !kind_ok {
        return Err(Error::InvalidRequest(
            "a field's kind can't be changed; delete it and add another".into(),
        ));
    }
    let keep = old_ff & !(REQUIRED | MULTILINE | COMBO | EDIT);
    let options = options_of(&spec.field);
    let value = d.get(b"V").ok().and_then(|v| v.as_str().ok()).map(text);
    let d = doc.get_dictionary_mut(id).map_err(low)?;
    d.set("T", crate::bookmarks::text_string(new_name));
    let ff = keep | flags(spec);
    if ff == 0 {
        d.remove(b"Ff");
    } else {
        d.set("Ff", Object::Integer(ff));
    }
    if matches!(spec.field, NewField::ComboBox { .. } | NewField::ListBox { .. }) {
        d.set("Opt", Object::Array(options.iter().map(|o| crate::bookmarks::text_string(o)).collect()));
        // A value no longer offered goes, unless typing is allowed.
        let editable = matches!(spec.field, NewField::ComboBox { editable: true, .. });
        if value.is_some_and(|v| !options.contains(&v)) && !editable {
            d.remove(b"V");
            d.remove(b"I");
        }
    }
    Ok(pages_with(doc, &widgets))
}

fn delete(doc: &mut Document, name: &str) -> Result<Vec<u32>> {
    let (id, parent, widgets) = find(doc, name)?;
    let pages = pages_with(doc, &widgets);
    for page in &pages {
        let page_id = lowlevel::page_id(doc, *page)?;
        let annots = doc.get_dictionary(page_id).map_err(low)?.get(b"Annots").ok().cloned();
        let keep =
            |a: &mut Vec<Object>| a.retain(|x| x.as_reference().map_or(true, |r| !widgets.contains(&r)));
        match annots {
            Some(Object::Reference(r)) => {
                if let Ok(Object::Array(a)) = doc.get_object_mut(r) {
                    keep(a);
                }
            }
            Some(Object::Array(mut a)) => {
                keep(&mut a);
                doc.get_dictionary_mut(page_id).map_err(low)?.set("Annots", Object::Array(a));
            }
            _ => {}
        }
    }
    // Out of its parent's kids, or the form's top-level fields.
    let holder = match parent {
        Some(p) => p,
        None => {
            let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(low)?;
            match doc.get_dictionary(root).map_err(low)?.get(b"AcroForm").map_err(low)? {
                Object::Reference(r) => *r,
                _ => root,
            }
        }
    };
    let key: &[u8] = if parent.is_some() { b"Kids" } else { b"Fields" };
    let list = if holder == doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(low)? {
        // An inline form dictionary in the catalog.
        let form = doc.get_dictionary_mut(holder).map_err(low)?.get_mut(b"AcroForm").map_err(low)?;
        form.as_dict_mut().map_err(low)?.get(key).ok().cloned()
    } else {
        doc.get_dictionary(holder).map_err(low)?.get(key).ok().cloned()
    };
    let without = |a: &mut Vec<Object>| a.retain(|x| x.as_reference().ok() != Some(id));
    match list {
        Some(Object::Reference(r)) => {
            if let Ok(Object::Array(a)) = doc.get_object_mut(r) {
                without(a);
            }
        }
        Some(Object::Array(mut a)) => {
            without(&mut a);
            let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(low)?;
            if holder == root {
                let form = doc.get_dictionary_mut(root).map_err(low)?.get_mut(b"AcroForm").map_err(low)?;
                form.as_dict_mut().map_err(low)?.set(key, Object::Array(a));
            } else {
                doc.get_dictionary_mut(holder).map_err(low)?.set(key, Object::Array(a));
            }
        }
        _ => {}
    }
    doc.objects.remove(&id);
    Ok(pages)
}
