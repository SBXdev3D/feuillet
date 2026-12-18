//! Incremental updates: new and changed objects appended to a file, leaving
//! its bytes untouched. Digital signatures cover the file as it was when
//! signed, so a signed file stays valid only when later changes are appended
//! this way.

use std::collections::BTreeMap;
use std::io::Write;

use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat, xref::XrefType};

use crate::error::{Error, Result};

/// Whether `pdf` holds a digital signature (a signature dictionary's byte
/// range). Signature dictionaries are never compressed into object streams,
/// since their contents are written after the rest of the file.
pub(crate) fn has_signature(pdf: &[u8]) -> bool {
    memchr::memmem::find(pdf, b"/ByteRange").is_some()
}

/// The update to append, and where its parts landed in the result.
pub(crate) struct Appended {
    pub bytes: Vec<u8>,
    /// Byte offset of each written object in `bytes`.
    pub offsets: BTreeMap<ObjectId, usize>,
}

/// Appends `objects` to `prev` as an incremental update, with a
/// cross-reference section of the same kind as `prev`'s last one. `root` and
/// `info` replace the trailer's when given.
pub(crate) fn append(
    prev: &[u8],
    prev_doc: &Document,
    objects: &BTreeMap<ObjectId, Object>,
    root: Option<ObjectId>,
    info: Option<ObjectId>,
) -> Result<Appended> {
    if prev_doc.trailer.get(b"Encrypt").is_ok() {
        return Err(Error::InvalidRequest("encrypted documents cannot be updated in place".into()));
    }
    let prev_xref = last_startxref(prev).ok_or_else(|| Error::Pdfium("the file has no startxref".into()))?;
    let size = prev_doc.trailer.get(b"Size").and_then(Object::as_i64).unwrap_or(0).max(0) as u32;
    let size = objects.keys().map(|id| id.0 + 1).chain([size, prev_doc.max_id + 1]).max().unwrap_or(1);

    let mut out = Vec::with_capacity(prev.len() + 64 * 1024);
    out.extend_from_slice(prev);
    if out.last() != Some(&b'\n') {
        out.push(b'\n');
    }
    let mut offsets = BTreeMap::new();
    for (&id, object) in objects {
        offsets.insert(id, out.len());
        writeln!(out, "{} {} obj", id.0, id.1).map_err(io)?;
        write_object(&mut out, object);
        out.extend_from_slice(b"\nendobj\n");
    }

    let mut trailer = Dictionary::new();
    trailer.set("Size", Object::Integer(size as i64));
    trailer.set("Prev", Object::Integer(prev_xref as i64));
    let keep = |key: &[u8]| prev_doc.trailer.get(key).ok().cloned();
    match root {
        Some(r) => trailer.set("Root", Object::Reference(r)),
        None => {
            trailer.set("Root", keep(b"Root").ok_or_else(|| Error::Pdfium("the file has no catalog".into()))?)
        }
    }
    if let Some(i) = info.map(Object::Reference).or_else(|| keep(b"Info")) {
        trailer.set("Info", i);
    }
    if let Some(id) = keep(b"ID") {
        trailer.set("ID", id);
    }

    let start = out.len();
    let stream = matches!(prev_doc.reference_table.cross_reference_type, XrefType::CrossReferenceStream);
    if stream {
        // The cross-reference stream lists itself too.
        let own = (size, 0);
        offsets.insert(own, start);
        let mut rows = Vec::new();
        let mut index = Vec::new();
        for run in runs(offsets.keys().map(|id| id.0)) {
            index.extend([Object::Integer(run.0 as i64), Object::Integer(run.1 as i64)]);
        }
        for (id, &at) in &offsets {
            rows.push(1u8);
            rows.extend_from_slice(&(at as u64).to_be_bytes()[3..]);
            rows.extend_from_slice(&id.1.to_be_bytes());
        }
        trailer.set("Size", Object::Integer(size as i64 + 1));
        trailer.set("Type", Object::Name(b"XRef".to_vec()));
        trailer.set("W", Object::Array(vec![1.into(), 5.into(), 2.into()]));
        trailer.set("Index", Object::Array(index));
        trailer.set("Length", Object::Integer(rows.len() as i64));
        writeln!(out, "{} 0 obj", own.0).map_err(io)?;
        write_dict(&mut out, &trailer);
        out.extend_from_slice(b"\nstream\n");
        out.extend_from_slice(&rows);
        out.extend_from_slice(b"\nendstream\nendobj\n");
    } else {
        out.extend_from_slice(b"xref\n");
        let ids: Vec<u32> = offsets.keys().map(|id| id.0).collect();
        for (first, count) in runs(ids.iter().copied()) {
            writeln!(out, "{first} {count}").map_err(io)?;
            for id in first..first + count {
                let (&(_, generation), &at) = offsets.range((id, 0)..=(id, u16::MAX)).next().expect("listed");
                write!(out, "{at:010} {generation:05} n\r\n").map_err(io)?;
            }
        }
        out.extend_from_slice(b"trailer\n");
        write_dict(&mut out, &trailer);
        out.push(b'\n');
    }
    write!(out, "startxref\n{start}\n%%EOF\n").map_err(io)?;
    Ok(Appended { bytes: out, offsets })
}

/// `current` saved as an update to `original`: every object that is new or
/// differs is appended. `original` itself is returned when nothing changed.
pub(crate) fn update(original: &[u8], current: &[u8], password: Option<&str>) -> Result<Vec<u8>> {
    let before = crate::lowlevel::load(original, password)?;
    let after = crate::lowlevel::load(current, password)?;
    let skip =
        |o: &Object| o.type_name().is_ok_and(|t| [b"XRef".as_slice(), b"ObjStm".as_slice()].contains(&t));
    let changed: BTreeMap<ObjectId, Object> = after
        .objects
        .iter()
        .filter(|(id, o)| !skip(o) && before.objects.get(id) != Some(*o))
        .map(|(id, o)| (*id, o.clone()))
        .collect();
    let root = after.trailer.get(b"Root").and_then(Object::as_reference).ok();
    let info = after.trailer.get(b"Info").and_then(Object::as_reference).ok();
    let same_root = root == before.trailer.get(b"Root").and_then(Object::as_reference).ok();
    if changed.is_empty() && same_root {
        return Ok(original.to_vec());
    }
    Ok(append(original, &before, &changed, root, info)?.bytes)
}

/// Runs of consecutive numbers, as (first, count).
fn runs(ids: impl Iterator<Item = u32>) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for id in ids {
        match out.last_mut() {
            Some((first, count)) if *first + *count == id => *count += 1,
            Some((first, count)) if *first + *count > id => {}
            _ => out.push((id, 1)),
        }
    }
    out
}

/// The offset the file's last `startxref` points at.
fn last_startxref(pdf: &[u8]) -> Option<usize> {
    let tail = &pdf[pdf.len().saturating_sub(2048)..];
    let at = tail.windows(9).rposition(|w| w == b"startxref")?;
    let rest = &tail[at + 9..];
    let digits: Vec<u8> = rest
        .iter()
        .skip_while(|b| b.is_ascii_whitespace())
        .take_while(|b| b.is_ascii_digit())
        .copied()
        .collect();
    std::str::from_utf8(&digits).ok()?.parse().ok()
}

fn io(e: std::io::Error) -> Error {
    Error::Io(e)
}

/// Writes `object` in PDF syntax.
pub(crate) fn write_object(out: &mut Vec<u8>, object: &Object) {
    match object {
        Object::Null => out.extend_from_slice(b"null"),
        Object::Boolean(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        Object::Integer(i) => out.extend_from_slice(i.to_string().as_bytes()),
        Object::Real(r) => out.extend_from_slice(real(*r).as_bytes()),
        Object::Name(n) => write_name(out, n),
        Object::String(s, StringFormat::Hexadecimal) => {
            out.push(b'<');
            for b in s {
                out.extend_from_slice(format!("{b:02X}").as_bytes());
            }
            out.push(b'>');
        }
        Object::String(s, StringFormat::Literal) => {
            out.push(b'(');
            for &b in s {
                match b {
                    b'(' | b')' | b'\\' => out.extend_from_slice(&[b'\\', b]),
                    b'\r' => out.extend_from_slice(b"\\r"),
                    b'\n' => out.extend_from_slice(b"\\n"),
                    _ => out.push(b),
                }
            }
            out.push(b')');
        }
        Object::Array(items) => {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(b' ');
                }
                write_object(out, item);
            }
            out.push(b']');
        }
        Object::Dictionary(d) => write_dict(out, d),
        Object::Stream(s) => {
            let mut dict = s.dict.clone();
            dict.set("Length", Object::Integer(s.content.len() as i64));
            write_dict(out, &dict);
            out.extend_from_slice(b"\nstream\n");
            out.extend_from_slice(&s.content);
            out.extend_from_slice(b"\nendstream");
        }
        Object::Reference((id, generation)) => {
            out.extend_from_slice(format!("{id} {generation} R").as_bytes())
        }
    }
}

pub(crate) fn write_dict(out: &mut Vec<u8>, dict: &Dictionary) {
    out.extend_from_slice(b"<<");
    for (key, value) in dict.iter() {
        write_name(out, key);
        out.push(b' ');
        write_object(out, value);
    }
    out.extend_from_slice(b">>");
}

fn write_name(out: &mut Vec<u8>, name: &[u8]) {
    out.push(b'/');
    for &b in name {
        if (0x21..=0x7e).contains(&b) && !b"#()<>[]{}/%".contains(&b) {
            out.push(b);
        } else {
            out.extend_from_slice(format!("#{b:02X}").as_bytes());
        }
    }
}

fn real(r: f32) -> String {
    if r.is_finite() && r.fract() == 0.0 && r.abs() < 1e9 {
        return format!("{}", r as i64);
    }
    let s = format!("{:.6}", if r.is_finite() { r } else { 0.0 });
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}
