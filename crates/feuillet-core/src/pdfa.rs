//! PDF/A-2b: checking a document against the requirements that matter in
//! practice, and converting it.
//!
//! The check covers what commonly keeps a file from conforming: encryption,
//! the XMP identification, the output intent and device colours, unembedded
//! fonts, actions and scripts, annotations and forms, embedded files,
//! forbidden filters and image keys, and optional content. It is not a full
//! validator.
//!
//! Converting fixes everything the check marks fixable: it writes XMP
//! metadata matching the document information, adds an sRGB output intent,
//! embeds a system font in place of each unembedded standard font, removes
//! scripts, forbidden actions, embedded files and forbidden keys, and makes
//! annotations printable. Anything it cannot fix is reported and the
//! document is left alone, so a file is never labelled PDF/A when it isn't.

use std::collections::{BTreeSet, HashSet};

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use serde::Serialize;

use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::history::Edited;
use crate::lowlevel::{self, low};

/// One requirement the document does not meet.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfaIssue {
    pub id: String,
    pub message: String,
    /// Whether converting fixes it.
    pub fixable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfaReport {
    /// The PDF/A part and conformance the file claims, such as "2B".
    pub claimed: Option<String>,
    pub issues: Vec<PdfaIssue>,
}

impl Engine {
    /// Checks the document as it is now against PDF/A-2b.
    pub fn pdfa_check(&self, doc: DocId) -> Result<PdfaReport> {
        let password = self.call(move |ws| Ok(ws.doc(doc)?.password.clone()))?;
        let bytes = self.to_bytes(doc)?;
        let encrypted = password.is_some() || lowlevel::load(&bytes, None).is_err();
        let low = lowlevel::load(&bytes, password.as_deref())?;
        Ok(check(&low, encrypted))
    }

    /// Converts the document to PDF/A-2b, as one edit. Fails, changing
    /// nothing, when something can't be fixed; the error lists what.
    pub fn pdfa_convert(&self, doc: DocId) -> Result<Edited<PdfaReport>> {
        let report = self.pdfa_check(doc)?;
        let blockers: Vec<&str> =
            report.issues.iter().filter(|i| !i.fixable).map(|i| i.message.as_str()).collect();
        if !blockers.is_empty() {
            return Err(Error::InvalidRequest(format!(
                "this document can't become PDF/A: {}",
                blockers.join("; ")
            )));
        }
        let now = crate::ffi::pdf_date_now();
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let report = lowlevel::apply(d, pdfium, |l| {
                    convert(l, &now)?;
                    Ok(check(l, false))
                })?;
                if let Some(left) = report.issues.first() {
                    return Err(Error::InvalidRequest(format!(
                        "the conversion left a problem: {}",
                        left.message
                    )));
                }
                Ok((report, None))
            })
        })
    }
}

// ---- Checking ----------------------------------------------------------------

struct Found {
    issues: Vec<PdfaIssue>,
}

impl Found {
    fn add(&mut self, id: &str, fixable: bool, message: impl Into<String>) {
        if !self.issues.iter().any(|i| i.id == id) {
            self.issues.push(PdfaIssue { id: id.into(), message: message.into(), fixable });
        }
    }
}

const FORBIDDEN_ACTIONS: &[&[u8]] = &[
    b"Launch",
    b"Sound",
    b"Movie",
    b"ResetForm",
    b"ImportData",
    b"Hide",
    b"SetOCGState",
    b"Rendition",
    b"Trans",
    b"GoTo3DView",
    b"JavaScript",
];
const FORBIDDEN_ANNOTS: &[&[u8]] = &[b"Sound", b"Movie", b"Screen", b"3D", b"RichMedia", b"FileAttachment"];

fn check(doc: &Document, encrypted: bool) -> PdfaReport {
    let mut f = Found { issues: Vec::new() };
    let catalog = catalog(doc);
    if encrypted || doc.trailer.get(b"Encrypt").is_ok() {
        f.add("encrypt", false, "the document is password-protected; remove the password first");
    }
    if version_above_17(doc) {
        f.add("version", true, "the file is a PDF version newer than 1.7");
    }
    if doc.trailer.get(b"ID").is_err() {
        f.add("id", true, "the file has no identifier");
    }
    let claimed = claimed(doc);
    if claimed.as_deref() != Some("2B") {
        f.add("xmp", true, "the metadata does not identify the file as PDF/A-2b");
    }

    // Colours.
    let colours = device_colours(doc);
    let intent = output_intent_components(doc);
    if intent.is_none() && (colours.rgb || colours.gray || colours.cmyk) {
        f.add("intent", true, "there is no output intent (colour profile) for the device colours used");
    }
    if colours.cmyk && intent != Some(4) {
        f.add("cmyk", false, "CMYK colours are used without a CMYK output intent");
    }

    // Fonts.
    for (id, name) in unembedded_fonts(doc) {
        let fixable = substitute(doc, id).is_some();
        let msg = if fixable {
            format!("the font {name} is not embedded")
        } else {
            format!("the font {name} is not embedded, and no installed font can stand in for it")
        };
        f.add(&format!("font:{name}"), fixable, msg);
    }

    // Actions, scripts and the like.
    let names = catalog.and_then(|c| c.get(b"Names").ok()).and_then(|n| resolve(doc, n).as_dict().ok());
    if names.is_some_and(|n| n.get(b"JavaScript").is_ok()) || any_action(doc, |t| t == b"JavaScript") {
        f.add("javascript", true, "the document contains JavaScript");
    }
    if any_action(doc, |t| t != b"JavaScript" && FORBIDDEN_ACTIONS.contains(&t)) {
        f.add(
            "actions",
            true,
            "the document has actions PDF/A forbids, such as launching files or playing media",
        );
    }
    if any_dict(doc, |d| d.get(b"AA").is_ok()) {
        f.add("aa", true, "the document has additional actions (on opening, closing or fields)");
    }
    if names.is_some_and(|n| n.get(b"EmbeddedFiles").is_ok()) {
        f.add("embedded", true, "the document has attached files");
    }

    // Annotations and forms.
    let mut hidden = false;
    let mut no_appearance = false;
    let mut forbidden = false;
    for (_, annot) in annotations(doc) {
        let subtype = annot.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"");
        if FORBIDDEN_ANNOTS.contains(&subtype) {
            forbidden = true;
            continue;
        }
        let flags = annot.get(b"F").and_then(Object::as_i64).unwrap_or(0);
        if subtype != b"Popup" && (flags & 4 == 0 || flags & (1 | 2 | 32 | 256) != 0) {
            hidden = true;
        }
        if !matches!(subtype, b"Popup" | b"Link") && annot.get(b"AP").is_err() && !zero_size(annot) {
            no_appearance = true;
        }
    }
    if forbidden {
        f.add("annot-kind", true, "the document has media, 3D or file attachment annotations");
    }
    if hidden {
        f.add("annot-print", true, "some annotations are hidden or don't print");
    }
    if no_appearance {
        f.add("annot-ap", false, "some annotations have no appearance to show");
    }
    if let Some(form) =
        catalog.and_then(|c| c.get(b"AcroForm").ok()).and_then(|a| resolve(doc, a).as_dict().ok())
    {
        if form.get(b"XFA").is_ok() {
            f.add("xfa", true, "the form includes an XFA form");
        }
        if form.get(b"NeedAppearances").and_then(Object::as_bool).unwrap_or(false) {
            f.add("need-appearances", !no_appearance, "the form asks readers to redraw its fields");
        }
    }

    // Streams and images.
    for o in doc.objects.values() {
        let Object::Stream(s) = o else { continue };
        if s.dict.get(b"F").is_ok() && s.dict.get(b"Type").and_then(Object::as_name).ok() != Some(b"Filespec")
        {
            f.add("external", false, "some content is stored outside the file");
        }
        if filters(&s.dict).iter().any(|n| n == b"LZWDecode") {
            f.add("lzw", true, "some content uses LZW compression");
        }
        let subtype = s.dict.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"");
        if subtype == b"Image"
            && (s.dict.get(b"Alternates").is_ok()
                || s.dict.get(b"OPI").is_ok()
                || s.dict.get(b"Interpolate").and_then(Object::as_bool).unwrap_or(false))
        {
            f.add("image-keys", true, "some images ask for smoothing or carry alternate versions");
        }
        if subtype == b"PS"
            || (subtype == b"Form" && (s.dict.get(b"Ref").is_ok() || s.dict.get(b"PS").is_ok()))
        {
            f.add(
                "postscript",
                false,
                "the document contains PostScript or references to other files' pages",
            );
        }
    }
    if any_dict(doc, |d| {
        d.get(b"Type").and_then(Object::as_name).ok() == Some(b"ExtGState")
            && (d.get(b"TR").is_ok()
                || d.get(b"HTP").is_ok()
                || d.get(b"TR2").is_ok_and(|v| v.as_name().ok() != Some(b"Default")))
    }) {
        f.add("transfer", true, "some graphics states use transfer functions");
    }
    if let Some(oc) =
        catalog.and_then(|c| c.get(b"OCProperties").ok()).and_then(|o| resolve(doc, o).as_dict().ok())
    {
        let configs = oc_configs(doc, oc);
        if configs.iter().any(|c| c.get(b"Name").is_err() || c.get(b"AS").is_ok()) {
            f.add("layers", true, "the layer settings lack names or switch layers automatically");
        }
    }
    PdfaReport { claimed, issues: f.issues }
}

fn catalog(doc: &Document) -> Option<&Dictionary> {
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).ok()?;
    doc.get_dictionary(root).ok()
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(r) => doc.get_object(*r).unwrap_or(o),
        _ => o,
    }
}

fn version_above_17(doc: &Document) -> bool {
    let newer =
        |v: &str| v.split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>() > vec![1, 7];
    newer(&doc.version)
        || catalog(doc)
            .and_then(|c| c.get(b"Version").ok())
            .and_then(|v| v.as_name().ok())
            .is_some_and(|v| newer(&String::from_utf8_lossy(v)))
}

/// The part and conformance in the document's XMP, such as "2B".
fn claimed(doc: &Document) -> Option<String> {
    let meta = catalog(doc)?.get(b"Metadata").ok()?.as_reference().ok()?;
    let stream = doc.get_object(meta).ok()?.as_stream().ok()?;
    if stream.dict.get(b"Filter").is_ok() {
        return None;
    }
    let xml = String::from_utf8_lossy(&stream.content);
    let value = |tag: &str| -> Option<String> {
        let element = regex::Regex::new(&format!(r"<pdfaid:{tag}>\s*([^<\s]+)\s*</pdfaid:{tag}>")).ok()?;
        let attribute = regex::Regex::new(&format!(r#"pdfaid:{tag}\s*=\s*["']([^"']+)["']"#)).ok()?;
        element.captures(&xml).or_else(|| attribute.captures(&xml)).map(|c| c[1].to_string())
    };
    Some(format!("{}{}", value("part")?, value("conformance").unwrap_or_default().to_uppercase()))
}

fn output_intent_components(doc: &Document) -> Option<i64> {
    let intents = catalog(doc)?.get(b"OutputIntents").ok()?;
    resolve(doc, intents).as_array().ok()?.iter().find_map(|i| {
        let i = resolve(doc, i).as_dict().ok()?;
        if i.get(b"S").and_then(Object::as_name).ok() != Some(b"GTS_PDFA1") {
            return None;
        }
        let profile = i.get(b"DestOutputProfile").ok()?.as_reference().ok()?;
        doc.get_object(profile).ok()?.as_stream().ok()?.dict.get(b"N").and_then(Object::as_i64).ok()
    })
}

#[derive(Default)]
struct DeviceColours {
    rgb: bool,
    gray: bool,
    cmyk: bool,
}

/// Which device colour spaces the document draws with.
fn device_colours(doc: &Document) -> DeviceColours {
    let mut c = DeviceColours::default();
    let note = |name: &[u8], c: &mut DeviceColours| match name {
        b"DeviceRGB" | b"RGB" => c.rgb = true,
        b"DeviceGray" | b"G" => c.gray = true,
        b"DeviceCMYK" | b"CMYK" => c.cmyk = true,
        _ => {}
    };
    fn space_names(doc: &Document, o: &Object, out: &mut Vec<Vec<u8>>, depth: u32) {
        if depth > 6 {
            return;
        }
        match resolve(doc, o) {
            Object::Name(n) => out.push(n.clone()),
            Object::Array(a) => {
                // [/Indexed base ...], [/Separation name alt ...], [/DeviceN names alt ...]
                for item in a.iter().skip(1).take(3) {
                    space_names(doc, item, out, depth + 1);
                }
            }
            _ => {}
        }
    }
    let mut content_streams: Vec<&Stream> = Vec::new();
    for o in doc.objects.values() {
        let (dict, stream) = match o {
            Object::Stream(s) => (&s.dict, Some(s)),
            Object::Dictionary(d) => (d, None),
            _ => continue,
        };
        let mut names = Vec::new();
        if let Ok(cs) = dict.get(b"ColorSpace") {
            if dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Image") {
                space_names(doc, cs, &mut names, 0);
            } else if let Ok(spaces) = resolve(doc, cs).as_dict() {
                for (_, space) in spaces.iter() {
                    space_names(doc, space, &mut names, 0);
                }
            }
        }
        if dict.get(b"Type").and_then(Object::as_name).ok() == Some(b"Group")
            && let Ok(cs) = dict.get(b"CS")
        {
            space_names(doc, cs, &mut names, 0);
        }
        for n in &names {
            note(n, &mut c);
        }
        if let Some(s) = stream
            && s.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Form")
        {
            content_streams.push(s);
        }
    }
    for (_, page) in doc.get_pages() {
        let Ok(p) = doc.get_dictionary(page) else { continue };
        let refs: Vec<ObjectId> = match p.get(b"Contents") {
            Ok(Object::Reference(r)) => vec![*r],
            Ok(Object::Array(a)) => a.iter().filter_map(|x| x.as_reference().ok()).collect(),
            _ => Vec::new(),
        };
        content_streams.extend(refs.iter().filter_map(|r| doc.get_object(*r).ok()?.as_stream().ok()));
    }
    for s in content_streams {
        let data = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
        for op in operators(&data) {
            match op.as_slice() {
                b"rg" | b"RG" => c.rgb = true,
                b"g" | b"G" => c.gray = true,
                b"k" | b"K" => c.cmyk = true,
                name if name.starts_with(b"/") => note(&name[1..], &mut c),
                _ => {}
            }
        }
    }
    c
}

/// The operators and names in a content stream, skipping strings, comments
/// and inline image data.
fn operators(data: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    let delim = |b: u8| b"()<>[]{}/%".contains(&b) || b.is_ascii_whitespace();
    while i < data.len() {
        let b = data[i];
        match b {
            b'%' => {
                while i < data.len() && data[i] != b'\n' && data[i] != b'\r' {
                    i += 1;
                }
            }
            b'(' => {
                let mut depth = 0;
                while i < data.len() {
                    match data[i] {
                        b'\\' => i += 1,
                        b'(' => depth += 1,
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
                i += 1;
            }
            b'<' if data.get(i + 1) != Some(&b'<') => {
                while i < data.len() && data[i] != b'>' {
                    i += 1;
                }
                i += 1;
            }
            b'/' => {
                let start = i;
                i += 1;
                while i < data.len() && !delim(data[i]) {
                    i += 1;
                }
                out.push(data[start..i].to_vec());
            }
            _ if delim(b) => i += 1,
            _ => {
                let start = i;
                while i < data.len() && !delim(data[i]) {
                    i += 1;
                }
                let token = &data[start..i];
                if token == b"ID" {
                    // Inline image data runs to "EI" after whitespace.
                    i += 1;
                    while i + 2 < data.len()
                        && !(data[i].is_ascii_whitespace()
                            && &data[i + 1..i + 3] == b"EI"
                            && data.get(i + 3).is_none_or(|b| delim(*b)))
                    {
                        i += 1;
                    }
                    i += 3;
                } else if !token
                    .first()
                    .is_some_and(|c| c.is_ascii_digit() || *c == b'-' || *c == b'+' || *c == b'.')
                {
                    out.push(token.to_vec());
                }
            }
        }
    }
    out
}

fn filters(dict: &Dictionary) -> Vec<Vec<u8>> {
    match dict.get(b"Filter") {
        Ok(Object::Name(n)) => vec![n.clone()],
        Ok(Object::Array(a)) => a.iter().filter_map(|f| f.as_name().ok().map(<[u8]>::to_vec)).collect(),
        _ => Vec::new(),
    }
}

/// Every dictionary in the document, direct or not.
fn any_dict(doc: &Document, mut pred: impl FnMut(&Dictionary) -> bool) -> bool {
    fn walk(o: &Object, pred: &mut dyn FnMut(&Dictionary) -> bool) -> bool {
        match o {
            Object::Dictionary(d) => pred(d) || d.iter().any(|(_, v)| walk(v, pred)),
            Object::Stream(s) => pred(&s.dict) || s.dict.iter().any(|(_, v)| walk(v, pred)),
            Object::Array(a) => a.iter().any(|v| walk(v, pred)),
            _ => false,
        }
    }
    doc.objects.values().any(|o| walk(o, &mut pred))
}

/// Whether any action's type matches `pred`.
fn any_action(doc: &Document, pred: impl Fn(&[u8]) -> bool) -> bool {
    any_dict(doc, |d| {
        let is_action = d.get(b"Type").and_then(Object::as_name).map_or(true, |t| t == b"Action");
        is_action && d.get(b"S").and_then(Object::as_name).is_ok_and(&pred)
    })
}

/// Every annotation on every page.
fn annotations(doc: &Document) -> Vec<(ObjectId, &Dictionary)> {
    let mut out = Vec::new();
    for (_, page) in doc.get_pages() {
        let Some(annots) = doc.get_dictionary(page).ok().and_then(|p| p.get(b"Annots").ok()) else {
            continue;
        };
        let Ok(list) = resolve(doc, annots).as_array() else { continue };
        for a in list {
            if let Ok(r) = a.as_reference()
                && let Ok(d) = doc.get_dictionary(r)
            {
                out.push((r, d));
            }
        }
    }
    out
}

fn zero_size(annot: &Dictionary) -> bool {
    let r: Vec<f32> = annot
        .get(b"Rect")
        .and_then(Object::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_float().ok()).collect())
        .unwrap_or_default();
    r.len() == 4 && (r[2] - r[0]).abs() < 0.01 && (r[3] - r[1]).abs() < 0.01
}

fn oc_configs<'a>(doc: &'a Document, oc: &'a Dictionary) -> Vec<&'a Dictionary> {
    let mut out = Vec::new();
    if let Some(d) = oc.get(b"D").ok().and_then(|d| resolve(doc, d).as_dict().ok()) {
        out.push(d);
    }
    if let Ok(Object::Array(configs)) = oc.get(b"Configs").map(|c| resolve(doc, c)) {
        out.extend(configs.iter().filter_map(|c| resolve(doc, c).as_dict().ok()));
    }
    out
}

// ---- Fonts -------------------------------------------------------------------

/// Simple and composite fonts drawn with but not embedded, with their names.
/// Fonts only in the form's default resources are left out: they are used to
/// make new appearances, not to draw this file.
fn unembedded_fonts(doc: &Document) -> Vec<(ObjectId, String)> {
    let form_only = form_default_fonts(doc);
    let mut used: BTreeSet<ObjectId> = BTreeSet::new();
    fn collect(doc: &Document, o: &Object, used: &mut BTreeSet<ObjectId>, skip: &HashSet<*const Dictionary>) {
        match o {
            Object::Dictionary(d) => {
                if skip.contains(&(d as *const Dictionary)) {
                    return;
                }
                if let Ok(fonts) = d.get(b"Font").map(|f| resolve(doc, f))
                    && let Ok(fonts) = fonts.as_dict()
                    && !skip.contains(&(fonts as *const Dictionary))
                {
                    used.extend(fonts.iter().filter_map(|(_, f)| f.as_reference().ok()));
                }
                for (k, v) in d.iter() {
                    if k != b"Font" {
                        collect(doc, v, used, skip);
                    }
                }
            }
            Object::Stream(s) => collect(doc, &Object::Dictionary(s.dict.clone()), used, skip),
            Object::Array(a) => a.iter().for_each(|v| collect(doc, v, used, skip)),
            _ => {}
        }
    }
    let skip: HashSet<*const Dictionary> = form_only.iter().map(|d| *d as *const Dictionary).collect();
    for o in doc.objects.values() {
        collect(doc, o, &mut used, &skip);
    }
    let mut out = Vec::new();
    for id in used {
        let Ok(font) = doc.get_dictionary(id) else { continue };
        if font.get(b"Type").and_then(Object::as_name).ok() != Some(b"Font") {
            continue;
        }
        let subtype = font.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"");
        let descriptor = match subtype {
            b"Type3" => continue,
            b"Type0" => font
                .get(b"DescendantFonts")
                .ok()
                .and_then(|d| resolve(doc, d).as_array().ok())
                .and_then(|a| a.first())
                .and_then(|f| resolve(doc, f).as_dict().ok())
                .and_then(|f| f.get(b"FontDescriptor").ok()),
            _ => font.get(b"FontDescriptor").ok(),
        };
        let embedded = descriptor.and_then(|d| resolve(doc, d).as_dict().ok()).is_some_and(|d| {
            d.get(b"FontFile").is_ok() || d.get(b"FontFile2").is_ok() || d.get(b"FontFile3").is_ok()
        });
        if !embedded {
            let name = font
                .get(b"BaseFont")
                .and_then(Object::as_name)
                .map(|n| String::from_utf8_lossy(n).into_owned());
            out.push((id, name.unwrap_or_else(|_| "(unnamed)".into())));
        }
    }
    out
}

fn form_default_fonts(doc: &Document) -> Vec<&Dictionary> {
    let Some(form) =
        catalog(doc).and_then(|c| c.get(b"AcroForm").ok()).and_then(|a| resolve(doc, a).as_dict().ok())
    else {
        return Vec::new();
    };
    let Some(dr) = form.get(b"DR").ok().and_then(|d| resolve(doc, d).as_dict().ok()) else {
        return Vec::new();
    };
    let mut out = vec![dr];
    if let Some(fonts) = dr.get(b"Font").ok().and_then(|f| resolve(doc, f).as_dict().ok()) {
        out.push(fonts);
    }
    out
}

/// An installed font to embed in place of the simple font `id`.
fn substitute(doc: &Document, id: ObjectId) -> Option<Vec<u8>> {
    let font = doc.get_dictionary(id).ok()?;
    if !matches!(font.get(b"Subtype").and_then(Object::as_name).ok()?, b"Type1" | b"TrueType" | b"MMType1") {
        return None;
    }
    let raw = String::from_utf8_lossy(font.get(b"BaseFont").and_then(Object::as_name).ok()?).into_owned();
    let name = raw
        .split_once('+')
        .map_or(raw.as_str(), |(tag, rest)| if tag.len() == 6 { rest } else { raw.as_str() });
    let key: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    if key.starts_with("symbol") || key.contains("dingbat") {
        return None;
    }
    let bold = key.contains("bold") || key.contains("black") || key.contains("heavy");
    let italic = key.contains("italic") || key.contains("oblique");
    let families: Vec<String> = if key.starts_with("helvetica") || key.starts_with("arial") {
        ["Helvetica", "Arial", "Liberation Sans", "Nimbus Sans", "DejaVu Sans"].map(String::from).to_vec()
    } else if key.starts_with("times") {
        ["Times", "Times New Roman", "Liberation Serif", "Nimbus Roman", "DejaVu Serif"]
            .map(String::from)
            .to_vec()
    } else if key.starts_with("courier") {
        ["Courier", "Courier New", "Liberation Mono", "Nimbus Mono PS", "DejaVu Sans Mono"]
            .map(String::from)
            .to_vec()
    } else {
        let family = name.split(['-', ',']).next().unwrap_or(name);
        // "TimesNewRoman" → "Times New Roman".
        let mut spaced = String::new();
        for ch in family.chars() {
            if !spaced.is_empty() && ch.is_ascii_uppercase() && !spaced.ends_with(' ') {
                spaced.push(' ');
            }
            spaced.push(ch);
        }
        vec![family.to_string(), spaced]
    };
    crate::fonts::installed_truetype(&families, bold, italic)
}

/// The Unicode characters codes 0–255 of `font` stand for.
fn font_chars(doc: &Document, font: &Dictionary) -> [Option<char>; 256] {
    let truetype = font.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"TrueType");
    let (base, differences): (&[u8], Option<&Vec<Object>>) = match font
        .get(b"Encoding")
        .map(|e| resolve(doc, e))
    {
        Ok(Object::Name(n)) => (n, None),
        Ok(Object::Dictionary(d)) => (
            d.get(b"BaseEncoding").and_then(Object::as_name).unwrap_or(if truetype {
                b"WinAnsiEncoding"
            } else {
                b"StandardEncoding"
            }),
            d.get(b"Differences").and_then(Object::as_array).ok(),
        ),
        _ => (if truetype { b"WinAnsiEncoding".as_slice() } else { b"StandardEncoding".as_slice() }, None),
    };
    let mut chars: [Option<char>; 256] = std::array::from_fn(|code| match base {
        b"StandardEncoding" => standard(code as u8),
        b"MacRomanEncoding" => mac_roman(code as u8),
        _ => win_ansi(code as u8),
    });
    if let Some(diff) = differences {
        let mut code = 0usize;
        for item in diff {
            match item {
                Object::Integer(n) => code = (*n).clamp(0, 255) as usize,
                Object::Name(name) => {
                    if code < 256 {
                        chars[code] = glyph_char(name);
                    }
                    code += 1;
                }
                _ => {}
            }
        }
    }
    chars
}

/// Embeds `data` (a TrueType font) in place of simple font `id`, as a
/// TrueType font with WinAnsi-based encoding and widths taken from it.
fn embed(doc: &mut Document, id: ObjectId, data: &[u8]) -> Result<()> {
    let font = doc.get_dictionary(id).map_err(low)?.clone();
    let chars = font_chars(doc, &font);
    let used: BTreeSet<char> = chars.iter().flatten().copied().collect();
    let sub = crate::subset::subset(data, used)
        .ok_or_else(|| Error::InvalidRequest("could not read a font to embed".into()))?;
    let face = ttf_parser::Face::parse(&sub, 0)
        .map_err(|_| Error::InvalidRequest("could not read a font to embed".into()))?;
    let per_em = face.units_per_em() as f32;
    let scale = |v: f32| (v * 1000.0 / per_em).round();
    let codes: Vec<usize> =
        (0..256).filter(|&c| chars[c].is_some_and(|ch| face.glyph_index(ch).is_some())).collect();
    let (first, last) = (*codes.first().unwrap_or(&32), *codes.last().unwrap_or(&32));
    let widths: Vec<Object> = (first..=last)
        .map(|c| {
            let w = chars[c]
                .and_then(|ch| face.glyph_index(ch))
                .and_then(|g| face.glyph_hor_advance(g))
                .map_or(0.0, |a| scale(a as f32));
            Object::Integer(w as i64)
        })
        .collect();

    // WinAnsi, with differences for codes that stand for something else.
    let mut differences = Vec::new();
    for &c in &codes {
        let ch = chars[c].expect("listed");
        if win_ansi(c as u8) != Some(ch) {
            differences.push(Object::Integer(c as i64));
            differences.push(Object::Name(glyph_name(ch).into_bytes()));
        }
    }
    let encoding = if differences.is_empty() {
        Object::Name(b"WinAnsiEncoding".to_vec())
    } else {
        let mut e = Dictionary::new();
        e.set("Type", Object::Name(b"Encoding".to_vec()));
        e.set("BaseEncoding", Object::Name(b"WinAnsiEncoding".to_vec()));
        e.set("Differences", Object::Array(differences));
        Object::Dictionary(e)
    };

    let raw = font
        .get(b"BaseFont")
        .and_then(Object::as_name)
        .map(<[u8]>::to_vec)
        .unwrap_or_else(|_| b"Font".to_vec());
    let key = String::from_utf8_lossy(&raw).to_lowercase();
    let mut flags = 32;
    if key.contains("italic") || key.contains("oblique") {
        flags |= 64;
    }
    if key.starts_with("times") || key.contains("serif") && !key.contains("sans") {
        flags |= 2;
    }
    if key.starts_with("courier") || face.is_monospaced() {
        flags |= 1;
    }
    let bbox = face.global_bounding_box();
    let mut file = Dictionary::new();
    file.set("Length1", Object::Integer(sub.len() as i64));
    let mut stream = Stream::new(file, sub.clone());
    let _ = stream.compress();
    let file_id = doc.add_object(Object::Stream(stream));
    let mut desc = Dictionary::new();
    desc.set("Type", Object::Name(b"FontDescriptor".to_vec()));
    desc.set("FontName", Object::Name(raw.clone()));
    desc.set("Flags", Object::Integer(flags));
    desc.set(
        "FontBBox",
        Object::Array(
            [bbox.x_min, bbox.y_min, bbox.x_max, bbox.y_max]
                .map(|v| Object::Integer(scale(v as f32) as i64))
                .to_vec(),
        ),
    );
    desc.set("ItalicAngle", Object::Real(face.italic_angle()));
    desc.set("Ascent", Object::Integer(scale(face.ascender() as f32) as i64));
    desc.set("Descent", Object::Integer(scale(face.descender() as f32) as i64));
    desc.set(
        "CapHeight",
        Object::Integer(scale(face.capital_height().unwrap_or(face.ascender()) as f32) as i64),
    );
    desc.set("StemV", Object::Integer(if key.contains("bold") { 120 } else { 80 }));
    desc.set("FontFile2", Object::Reference(file_id));
    let desc_id = doc.add_object(Object::Dictionary(desc));

    let mut new = Dictionary::new();
    new.set("Type", Object::Name(b"Font".to_vec()));
    new.set("Subtype", Object::Name(b"TrueType".to_vec()));
    new.set("BaseFont", Object::Name(raw));
    new.set("FirstChar", Object::Integer(first as i64));
    new.set("LastChar", Object::Integer(last as i64));
    new.set("Widths", Object::Array(widths));
    new.set("Encoding", encoding);
    new.set("FontDescriptor", Object::Reference(desc_id));
    if let Ok(to_unicode) = font.get(b"ToUnicode") {
        new.set("ToUnicode", to_unicode.clone());
    }
    doc.objects.insert(id, Object::Dictionary(new));
    Ok(())
}

// ---- Converting ----------------------------------------------------------------

fn convert(doc: &mut Document, now: &str) -> Result<()> {
    if version_above_17(doc) {
        doc.version = "1.7".into();
    }
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(low)?;
    doc.get_dictionary_mut(root).map_err(low)?.remove(b"Version");
    if doc.trailer.get(b"ID").is_err() {
        let seed = format!("{now}{}", doc.objects.len());
        let id = <sha2::Sha256 as sha2::Digest>::digest(seed.as_bytes());
        let id = Object::String(id[..16].to_vec(), StringFormat::Hexadecimal);
        doc.trailer.set("ID", Object::Array(vec![id.clone(), id]));
    }

    // Fonts first: they read the document as it was.
    for (id, name) in unembedded_fonts(doc) {
        let data = substitute(doc, id)
            .ok_or_else(|| Error::InvalidRequest(format!("no installed font can stand in for {name}")))?;
        embed(doc, id, &data)?;
    }

    // Scripts, actions, attachments.
    let names = doc.get_dictionary(root).map_err(low)?.get(b"Names").ok().cloned();
    let names_id = match names {
        Some(Object::Reference(r)) => Some(r),
        _ => None,
    };
    let strip_names = |d: &mut Dictionary| {
        d.remove(b"JavaScript");
        d.remove(b"EmbeddedFiles");
    };
    match names_id {
        Some(r) => strip_names(doc.get_dictionary_mut(r).map_err(low)?),
        None => {
            if let Ok(Object::Dictionary(d)) = doc.get_dictionary_mut(root).map_err(low)?.get_mut(b"Names") {
                strip_names(d);
            }
        }
    }
    let forbidden =
        |d: &Dictionary| d.get(b"S").and_then(Object::as_name).is_ok_and(|s| FORBIDDEN_ACTIONS.contains(&s));
    let catalog = doc.get_dictionary(root).map_err(low)?.clone();
    if let Ok(open) = catalog.get(b"OpenAction")
        && resolve(doc, open).as_dict().is_ok_and(forbidden)
    {
        doc.get_dictionary_mut(root).map_err(low)?.remove(b"OpenAction");
    }
    let ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
    let forbidden_ids: HashSet<ObjectId> = ids
        .iter()
        .filter(|id| doc.get_dictionary(**id).is_ok_and(|d| d.get(b"S").is_ok() && forbidden(d)))
        .copied()
        .collect();
    for id in &ids {
        let Some(o) = doc.objects.get_mut(id) else { continue };
        fix_object(o, &forbidden_ids);
    }

    // Annotations: forbidden kinds go; the rest print and show.
    let pages: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    for page in pages {
        let annots = doc.get_dictionary(page).map_err(low)?.get(b"Annots").ok().cloned();
        let (holder, list) = match annots {
            Some(Object::Reference(r)) => {
                (Some(r), doc.get_object(r).and_then(Object::as_array).cloned().unwrap_or_default())
            }
            Some(Object::Array(a)) => (None, a),
            _ => continue,
        };
        let mut kept = Vec::new();
        for a in list {
            let Ok(r) = a.as_reference() else { continue };
            let Ok(d) = doc.get_dictionary_mut(r) else { continue };
            let subtype = d.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"").to_vec();
            if FORBIDDEN_ANNOTS.contains(&subtype.as_slice()) {
                continue;
            }
            if subtype != b"Popup" {
                let flags = d.get(b"F").and_then(Object::as_i64).unwrap_or(0);
                d.set("F", Object::Integer((flags | 4) & !(1 | 2 | 32 | 256)));
            }
            kept.push(a);
        }
        match holder {
            Some(r) => {
                doc.objects.insert(r, Object::Array(kept));
            }
            None => doc.get_dictionary_mut(page).map_err(low)?.set("Annots", Object::Array(kept)),
        }
    }

    // The form.
    let form = doc.get_dictionary(root).map_err(low)?.get(b"AcroForm").ok().cloned();
    let fix_form = |f: &mut Dictionary| {
        f.remove(b"XFA");
        f.remove(b"NeedAppearances");
    };
    match form {
        Some(Object::Reference(r)) => {
            if let Ok(f) = doc.get_dictionary_mut(r) {
                fix_form(f);
            }
        }
        Some(Object::Dictionary(_)) => {
            if let Ok(Object::Dictionary(f)) = doc.get_dictionary_mut(root).map_err(low)?.get_mut(b"AcroForm")
            {
                fix_form(f);
            }
        }
        _ => {}
    }

    // Layers.
    let oc = doc.get_dictionary(root).map_err(low)?.get(b"OCProperties").ok().cloned();
    let fix_config = |c: &mut Dictionary, n: usize| {
        c.remove(b"AS");
        if c.get(b"Name").is_err() {
            c.set("Name", Object::String(format!("Layers {n}").into_bytes(), StringFormat::Literal));
        }
    };
    if let Some(oc) = oc {
        let mut oc_dict = resolve(doc, &oc).as_dict().cloned().unwrap_or_default();
        let mut n = 1;
        let mut config_refs = Vec::new();
        if let Ok(d) = oc_dict.get_mut(b"D") {
            match d {
                Object::Dictionary(c) => fix_config(c, n),
                Object::Reference(r) => config_refs.push(*r),
                _ => {}
            }
        }
        if let Ok(Object::Array(configs)) = oc_dict.get_mut(b"Configs") {
            for c in configs.iter_mut() {
                n += 1;
                match c {
                    Object::Dictionary(c) => fix_config(c, n),
                    Object::Reference(r) => config_refs.push(*r),
                    _ => {}
                }
            }
        }
        for (i, r) in config_refs.into_iter().enumerate() {
            if let Ok(c) = doc.get_dictionary_mut(r) {
                fix_config(c, 10 + i);
            }
        }
        match oc {
            Object::Reference(r) => {
                doc.objects.insert(r, Object::Dictionary(oc_dict));
            }
            _ => doc.get_dictionary_mut(root).map_err(low)?.set("OCProperties", Object::Dictionary(oc_dict)),
        }
    }

    // Output intent and metadata.
    let profile = srgb_profile();
    let mut icc = Dictionary::new();
    icc.set("N", Object::Integer(3));
    let mut icc_stream = Stream::new(icc, profile);
    let _ = icc_stream.compress();
    let icc_id = doc.add_object(Object::Stream(icc_stream));
    let mut intent = Dictionary::new();
    intent.set("Type", Object::Name(b"OutputIntent".to_vec()));
    intent.set("S", Object::Name(b"GTS_PDFA1".to_vec()));
    intent.set(
        "OutputConditionIdentifier",
        Object::String(b"sRGB IEC61966-2.1".to_vec(), StringFormat::Literal),
    );
    intent.set("Info", Object::String(b"sRGB IEC61966-2.1".to_vec(), StringFormat::Literal));
    intent.set("DestOutputProfile", Object::Reference(icc_id));
    let intent_id = doc.add_object(Object::Dictionary(intent));
    let existing = output_intent_components(doc);
    if existing.is_none() {
        doc.get_dictionary_mut(root)
            .map_err(low)?
            .set("OutputIntents", Object::Array(vec![Object::Reference(intent_id)]));
    } else {
        doc.objects.remove(&intent_id);
        doc.objects.remove(&icc_id);
    }
    write_metadata(doc, root, now)?;
    // Drop what nothing refers to any more, such as removed scripts.
    doc.prune_objects();
    Ok(())
}

/// Removes forbidden keys and actions from one object, at any depth.
fn fix_object(o: &mut Object, forbidden: &HashSet<ObjectId>) {
    match o {
        Object::Dictionary(d) => fix_dict(d, forbidden),
        Object::Stream(s) => {
            fix_dict(&mut s.dict, forbidden);
            if filters(&s.dict).iter().any(|n| n == b"LZWDecode")
                && let Ok(data) = s.decompressed_content()
            {
                s.dict.remove(b"Filter");
                s.dict.remove(b"DecodeParms");
                s.set_content(data);
                let _ = s.compress();
            }
        }
        Object::Array(a) => a.iter_mut().for_each(|v| fix_object(v, forbidden)),
        _ => {}
    }
}

fn fix_dict(d: &mut Dictionary, forbidden: &HashSet<ObjectId>) {
    d.remove(b"AA");
    let is_image = d.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Image");
    if is_image {
        d.remove(b"Interpolate");
        d.remove(b"Alternates");
        d.remove(b"OPI");
    }
    if d.get(b"Type").and_then(Object::as_name).ok() == Some(b"ExtGState") {
        d.remove(b"TR");
        d.remove(b"HTP");
        if d.get(b"TR2").is_ok_and(|v| v.as_name().ok() != Some(b"Default")) {
            d.remove(b"TR2");
        }
    }
    let bad_action = |v: &Object| match v {
        Object::Reference(r) => forbidden.contains(r),
        Object::Dictionary(a) => {
            a.get(b"S").and_then(Object::as_name).is_ok_and(|s| FORBIDDEN_ACTIONS.contains(&s))
        }
        _ => false,
    };
    if d.get(b"A").is_ok_and(bad_action) {
        d.remove(b"A");
    }
    if d.get(b"Next").is_ok_and(bad_action) {
        d.remove(b"Next");
    }
    for (_, v) in d.iter_mut() {
        fix_object(v, forbidden);
    }
}

/// XMP identifying the file as PDF/A-2b, matching the document information,
/// which gets its dates normalised and Feuillet as producer.
fn write_metadata(doc: &mut Document, root: ObjectId, now: &str) -> Result<()> {
    let info_id = doc.trailer.get(b"Info").and_then(Object::as_reference).ok();
    let mut info = info_id.and_then(|i| doc.get_dictionary(i).ok().cloned()).unwrap_or_default();
    let text = |d: &Dictionary, k: &[u8]| -> Option<String> {
        d.get(k)
            .ok()
            .and_then(|v| v.as_str().ok())
            .map(decode)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let created =
        text(&info, b"CreationDate").and_then(|d| normal_date(&d)).unwrap_or_else(|| now.to_string());
    info.set("CreationDate", Object::String(created.clone().into_bytes(), StringFormat::Literal));
    info.set("ModDate", Object::String(now.as_bytes().to_vec(), StringFormat::Literal));
    info.set("Producer", Object::String(b"Feuillet".to_vec(), StringFormat::Literal));
    // Trapped must be True or False when present.
    if info.get(b"Trapped").and_then(Object::as_name).is_ok_and(|t| t != b"True" && t != b"False") {
        info.remove(b"Trapped");
    }
    let iso = |d: &str| crate::document::parse_pdf_date(d).unwrap_or_default();
    let esc =
        |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut fields = String::new();
    if let Some(t) = text(&info, b"Title") {
        fields += &format!(
            "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:title>\n",
            esc(&t)
        );
    }
    if let Some(a) = text(&info, b"Author") {
        fields += &format!("<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>\n", esc(&a));
    }
    if let Some(s) = text(&info, b"Subject") {
        fields += &format!(
            "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>\n",
            esc(&s)
        );
    }
    if let Some(k) = text(&info, b"Keywords") {
        fields += &format!("<pdf:Keywords>{}</pdf:Keywords>\n", esc(&k));
    }
    if let Some(c) = text(&info, b"Creator") {
        fields += &format!("<xmp:CreatorTool>{}</xmp:CreatorTool>\n", esc(&c));
    }
    let xmp = format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n\
<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
<rdf:Description rdf:about=\"\" xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\">\n\
<pdfaid:part>2</pdfaid:part>\n<pdfaid:conformance>B</pdfaid:conformance>\n\
{fields}<pdf:Producer>Feuillet</pdf:Producer>\n\
<xmp:CreateDate>{}</xmp:CreateDate>\n<xmp:ModifyDate>{}</xmp:ModifyDate>\n<xmp:MetadataDate>{}</xmp:MetadataDate>\n\
</rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>",
        iso(&created),
        iso(now),
        iso(now)
    );
    match info_id {
        Some(i) => {
            doc.objects.insert(i, Object::Dictionary(info));
        }
        None => {
            let i = doc.add_object(Object::Dictionary(info));
            doc.trailer.set("Info", Object::Reference(i));
        }
    }
    let mut meta = Dictionary::new();
    meta.set("Type", Object::Name(b"Metadata".to_vec()));
    meta.set("Subtype", Object::Name(b"XML".to_vec()));
    let mut stream = Stream::new(meta, xmp.into_bytes());
    stream.allows_compression = false;
    let meta_id = doc.add_object(Object::Stream(stream));
    doc.get_dictionary_mut(root).map_err(low)?.set("Metadata", Object::Reference(meta_id));
    Ok(())
}

/// A PDF date with its time zone made explicit (UTC when it has none).
fn normal_date(d: &str) -> Option<String> {
    // "2024-03-15T09:30:00" and then "Z", "+01:00" or nothing.
    let iso = crate::document::parse_pdf_date(d)?;
    let digits: String = iso.get(..19)?.chars().filter(char::is_ascii_digit).collect();
    let zone = &iso[19..];
    let zone = match zone {
        "" | "Z" => "Z".to_string(),
        z => format!("{}'{}'", &z[..3], &z[4..6]),
    };
    (digits.len() == 14).then(|| format!("D:{digits}{zone}"))
}

fn decode(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xfe, 0xff]) {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        bytes.iter().map(|&b| b as char).collect()
    }
}

// ---- The sRGB profile ----------------------------------------------------------

/// A small ICC v2 display profile for sRGB: D50-adapted primaries and the
/// sRGB tone curve as a 1024-entry table.
fn srgb_profile() -> Vec<u8> {
    fn s15(v: f64) -> [u8; 4] {
        ((v * 65536.0).round() as i32).to_be_bytes()
    }
    fn xyz(x: f64, y: f64, z: f64) -> Vec<u8> {
        let mut t = b"XYZ \0\0\0\0".to_vec();
        for v in [x, y, z] {
            t.extend_from_slice(&s15(v));
        }
        t
    }
    fn text(s: &str) -> Vec<u8> {
        let mut t = b"text\0\0\0\0".to_vec();
        t.extend_from_slice(s.as_bytes());
        t.push(0);
        t
    }
    fn desc(s: &str) -> Vec<u8> {
        let mut t = b"desc\0\0\0\0".to_vec();
        t.extend_from_slice(&((s.len() + 1) as u32).to_be_bytes());
        t.extend_from_slice(s.as_bytes());
        t.push(0);
        t.extend_from_slice(&[0; 4]); // Unicode language code
        t.extend_from_slice(&[0; 4]); // Unicode count
        t.extend_from_slice(&[0; 2]); // ScriptCode code
        t.push(0); // ScriptCode count
        t.extend_from_slice(&[0; 67]);
        t
    }
    let mut curve = b"curv\0\0\0\0".to_vec();
    curve.extend_from_slice(&1024u32.to_be_bytes());
    for i in 0..1024 {
        let v = i as f64 / 1023.0;
        let lin = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        curve.extend_from_slice(&((lin * 65535.0).round() as u16).to_be_bytes());
    }
    let tags: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"desc", desc("sRGB IEC61966-2.1")),
        (b"cprt", text("No copyright, use freely")),
        (b"wtpt", xyz(0.9642, 1.0, 0.8249)),
        (b"rXYZ", xyz(0.4361, 0.2225, 0.0139)),
        (b"gXYZ", xyz(0.3851, 0.7169, 0.0971)),
        (b"bXYZ", xyz(0.1431, 0.0606, 0.7141)),
        (b"rTRC", curve.clone()),
        (b"gTRC", curve.clone()),
        (b"bTRC", curve),
    ];
    let table_len = 4 + 12 * tags.len();
    let mut offset = 128 + table_len;
    let mut table = (tags.len() as u32).to_be_bytes().to_vec();
    let mut data = Vec::new();
    // The three curves share one copy.
    let mut curve_at = None;
    for (sig, body) in &tags {
        let shared = if sig.ends_with(b"TRC") { curve_at } else { None };
        let at = if let Some(at) = shared {
            at
        } else {
            while (offset + data.len()) % 4 != 0 {
                data.push(0);
            }
            let at = offset + data.len();
            data.extend_from_slice(body);
            if sig.ends_with(b"TRC") {
                curve_at = Some(at);
            }
            at
        };
        table.extend_from_slice(*sig);
        table.extend_from_slice(&(at as u32).to_be_bytes());
        table.extend_from_slice(&(body.len() as u32).to_be_bytes());
    }
    offset += data.len();
    while offset % 4 != 0 {
        data.push(0);
        offset += 1;
    }
    let size = 128 + table_len + data.len();
    let mut header = Vec::with_capacity(128);
    header.extend_from_slice(&(size as u32).to_be_bytes());
    header.extend_from_slice(b"\0\0\0\0"); // CMM
    header.extend_from_slice(&[2, 0x10, 0, 0]); // version 2.1
    header.extend_from_slice(b"mntr");
    header.extend_from_slice(b"RGB ");
    header.extend_from_slice(b"XYZ ");
    header.extend_from_slice(&[0x07, 0xe6, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]); // 2022-01-01
    header.extend_from_slice(b"acsp");
    header.extend_from_slice(b"\0\0\0\0"); // platform
    header.extend_from_slice(&[0; 4]); // flags
    header.extend_from_slice(&[0; 4]); // manufacturer
    header.extend_from_slice(&[0; 4]); // model
    header.extend_from_slice(&[0; 8]); // attributes
    header.extend_from_slice(&[0; 4]); // rendering intent: perceptual
    for v in [0.9642, 1.0, 0.8249] {
        header.extend_from_slice(&s15(v));
    }
    header.extend_from_slice(&[0; 4]); // creator
    header.resize(128, 0);
    let mut out = header;
    out.extend_from_slice(&table);
    out.extend_from_slice(&data);
    out
}

// ---- Encodings -------------------------------------------------------------------

fn win_ansi(code: u8) -> Option<char> {
    const HIGH: [u16; 32] = [
        0x20ac, 0, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160, 0x2039, 0x0152, 0,
        0x017d, 0, 0, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x02dc, 0x2122, 0x0161, 0x203a,
        0x0153, 0, 0x017e, 0x0178,
    ];
    match code {
        0x20..=0x7e | 0xa0..=0xff => Some(code as char),
        0x80..=0x9f => char::from_u32(HIGH[(code - 0x80) as usize] as u32).filter(|c| *c != '\0'),
        _ => None,
    }
}

fn standard(code: u8) -> Option<char> {
    const HIGH: &[(u8, char)] = &[
        (0xa1, '¡'),
        (0xa2, '¢'),
        (0xa3, '£'),
        (0xa4, '⁄'),
        (0xa5, '¥'),
        (0xa6, 'ƒ'),
        (0xa7, '§'),
        (0xa8, '¤'),
        (0xa9, '\''),
        (0xaa, '“'),
        (0xab, '«'),
        (0xac, '‹'),
        (0xad, '›'),
        (0xae, 'ﬁ'),
        (0xaf, 'ﬂ'),
        (0xb1, '–'),
        (0xb2, '†'),
        (0xb3, '‡'),
        (0xb4, '·'),
        (0xb6, '¶'),
        (0xb7, '•'),
        (0xb8, '‚'),
        (0xb9, '„'),
        (0xba, '”'),
        (0xbb, '»'),
        (0xbc, '…'),
        (0xbd, '‰'),
        (0xbf, '¿'),
        (0xc1, '`'),
        (0xc2, '´'),
        (0xc3, 'ˆ'),
        (0xc4, '˜'),
        (0xc5, '¯'),
        (0xc6, '˘'),
        (0xc7, '˙'),
        (0xc8, '¨'),
        (0xca, '˚'),
        (0xcb, '¸'),
        (0xcd, '˝'),
        (0xce, '˛'),
        (0xcf, 'ˇ'),
        (0xd0, '—'),
        (0xe1, 'Æ'),
        (0xe3, 'ª'),
        (0xe8, 'Ł'),
        (0xe9, 'Ø'),
        (0xea, 'Œ'),
        (0xeb, 'º'),
        (0xf1, 'æ'),
        (0xf5, 'ı'),
        (0xf8, 'ł'),
        (0xf9, 'ø'),
        (0xfa, 'œ'),
        (0xfb, 'ß'),
    ];
    match code {
        0x27 => Some('’'),
        0x60 => Some('‘'),
        0x20..=0x7e => Some(code as char),
        _ => HIGH.iter().find(|(c, _)| *c == code).map(|(_, ch)| *ch),
    }
}

fn mac_roman(code: u8) -> Option<char> {
    const HIGH: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»… ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{f8ff}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";
    match code {
        0x20..=0x7e => Some(code as char),
        0x80..=0xff => HIGH.chars().nth((code - 0x80) as usize),
        _ => None,
    }
}

/// Glyph names for the characters the Latin encodings hold, and their
/// characters; others are written as uniXXXX.
const GLYPHS: &[(&str, char)] = &[
    ("space", ' '),
    ("exclam", '!'),
    ("quotedbl", '"'),
    ("numbersign", '#'),
    ("dollar", '$'),
    ("percent", '%'),
    ("ampersand", '&'),
    ("quotesingle", '\''),
    ("parenleft", '('),
    ("parenright", ')'),
    ("asterisk", '*'),
    ("plus", '+'),
    ("comma", ','),
    ("hyphen", '-'),
    ("period", '.'),
    ("slash", '/'),
    ("zero", '0'),
    ("one", '1'),
    ("two", '2'),
    ("three", '3'),
    ("four", '4'),
    ("five", '5'),
    ("six", '6'),
    ("seven", '7'),
    ("eight", '8'),
    ("nine", '9'),
    ("colon", ':'),
    ("semicolon", ';'),
    ("less", '<'),
    ("equal", '='),
    ("greater", '>'),
    ("question", '?'),
    ("at", '@'),
    ("bracketleft", '['),
    ("backslash", '\\'),
    ("bracketright", ']'),
    ("asciicircum", '^'),
    ("underscore", '_'),
    ("grave", '`'),
    ("braceleft", '{'),
    ("bar", '|'),
    ("braceright", '}'),
    ("asciitilde", '~'),
    ("quoteleft", '‘'),
    ("quoteright", '’'),
    ("quotedblleft", '“'),
    ("quotedblright", '”'),
    ("quotesinglbase", '‚'),
    ("quotedblbase", '„'),
    ("endash", '–'),
    ("emdash", '—'),
    ("bullet", '•'),
    ("ellipsis", '…'),
    ("dagger", '†'),
    ("daggerdbl", '‡'),
    ("perthousand", '‰'),
    ("guilsinglleft", '‹'),
    ("guilsinglright", '›'),
    ("Euro", '€'),
    ("trademark", '™'),
    ("fi", 'ﬁ'),
    ("fl", 'ﬂ'),
    ("florin", 'ƒ'),
    ("fraction", '⁄'),
    ("circumflex", 'ˆ'),
    ("tilde", '˜'),
    ("dotlessi", 'ı'),
    ("Lslash", 'Ł'),
    ("lslash", 'ł'),
    ("OE", 'Œ'),
    ("oe", 'œ'),
    ("Scaron", 'Š'),
    ("scaron", 'š'),
    ("Zcaron", 'Ž'),
    ("zcaron", 'ž'),
    ("Ydieresis", 'Ÿ'),
    ("breve", '˘'),
    ("dotaccent", '˙'),
    ("ring", '˚'),
    ("hungarumlaut", '˝'),
    ("ogonek", '˛'),
    ("caron", 'ˇ'),
    ("minus", '−'),
    ("nbspace", '\u{a0}'),
    ("exclamdown", '¡'),
    ("cent", '¢'),
    ("sterling", '£'),
    ("currency", '¤'),
    ("yen", '¥'),
    ("brokenbar", '¦'),
    ("section", '§'),
    ("dieresis", '¨'),
    ("copyright", '©'),
    ("ordfeminine", 'ª'),
    ("guillemotleft", '«'),
    ("logicalnot", '¬'),
    ("registered", '®'),
    ("macron", '¯'),
    ("degree", '°'),
    ("plusminus", '±'),
    ("twosuperior", '²'),
    ("threesuperior", '³'),
    ("acute", '´'),
    ("mu", 'µ'),
    ("paragraph", '¶'),
    ("periodcentered", '·'),
    ("cedilla", '¸'),
    ("onesuperior", '¹'),
    ("ordmasculine", 'º'),
    ("guillemotright", '»'),
    ("onequarter", '¼'),
    ("onehalf", '½'),
    ("threequarters", '¾'),
    ("questiondown", '¿'),
    ("Agrave", 'À'),
    ("Aacute", 'Á'),
    ("Acircumflex", 'Â'),
    ("Atilde", 'Ã'),
    ("Adieresis", 'Ä'),
    ("Aring", 'Å'),
    ("AE", 'Æ'),
    ("Ccedilla", 'Ç'),
    ("Egrave", 'È'),
    ("Eacute", 'É'),
    ("Ecircumflex", 'Ê'),
    ("Edieresis", 'Ë'),
    ("Igrave", 'Ì'),
    ("Iacute", 'Í'),
    ("Icircumflex", 'Î'),
    ("Idieresis", 'Ï'),
    ("Eth", 'Ð'),
    ("Ntilde", 'Ñ'),
    ("Ograve", 'Ò'),
    ("Oacute", 'Ó'),
    ("Ocircumflex", 'Ô'),
    ("Otilde", 'Õ'),
    ("Odieresis", 'Ö'),
    ("multiply", '×'),
    ("Oslash", 'Ø'),
    ("Ugrave", 'Ù'),
    ("Uacute", 'Ú'),
    ("Ucircumflex", 'Û'),
    ("Udieresis", 'Ü'),
    ("Yacute", 'Ý'),
    ("Thorn", 'Þ'),
    ("germandbls", 'ß'),
    ("agrave", 'à'),
    ("aacute", 'á'),
    ("acircumflex", 'â'),
    ("atilde", 'ã'),
    ("adieresis", 'ä'),
    ("aring", 'å'),
    ("ae", 'æ'),
    ("ccedilla", 'ç'),
    ("egrave", 'è'),
    ("eacute", 'é'),
    ("ecircumflex", 'ê'),
    ("edieresis", 'ë'),
    ("igrave", 'ì'),
    ("iacute", 'í'),
    ("icircumflex", 'î'),
    ("idieresis", 'ï'),
    ("eth", 'ð'),
    ("ntilde", 'ñ'),
    ("ograve", 'ò'),
    ("oacute", 'ó'),
    ("ocircumflex", 'ô'),
    ("otilde", 'õ'),
    ("odieresis", 'ö'),
    ("divide", '÷'),
    ("oslash", 'ø'),
    ("ugrave", 'ù'),
    ("uacute", 'ú'),
    ("ucircumflex", 'û'),
    ("udieresis", 'ü'),
    ("yacute", 'ý'),
    ("thorn", 'þ'),
    ("ydieresis", 'ÿ'),
];

fn glyph_char(name: &[u8]) -> Option<char> {
    let name = std::str::from_utf8(name).ok()?;
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphabetic() {
        return name.chars().next();
    }
    if let Some(hex) = name.strip_prefix("uni").filter(|h| h.len() == 4) {
        return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
    }
    GLYPHS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

fn glyph_name(c: char) -> String {
    if c.is_ascii_alphabetic() {
        return c.to_string();
    }
    GLYPHS
        .iter()
        .find(|(_, ch)| *ch == c)
        .map_or_else(|| format!("uni{:04X}", c as u32), |(n, _)| n.to_string())
}
