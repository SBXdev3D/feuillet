//! Keeping colours through content edits.
//!
//! PDFium's content writer only writes RGB: once any object on a page
//! changes, every object comes back with `r g b rg`, so CMYK, spot
//! (Separation, DeviceN), Lab, ICC-based and gray colours become RGB
//! approximations. Before an edit, [`read`] notes how each object on the page
//! set its colours; after PDFium has written the page again, [`restore`] puts
//! those operators back on the objects the edit kept.
//!
//! Objects are matched by their PDFium handle and checked by type and by the
//! RGB PDFium shows for them. When anything does not line up, the RGB stays:
//! the page looks the same, only less exact for print.

use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, Stream};

use crate::error::Result;
use crate::lowlevel::{self, low};

/// How one object set its fill and stroke colours, when not plain RGB.
#[derive(Debug, Clone, Default)]
pub(crate) struct Paint {
    fill: Option<Vec<Operation>>,
    stroke: Option<Vec<Operation>>,
}

impl Paint {
    fn is_plain(&self) -> bool {
        self.fill.is_none() && self.stroke.is_none()
    }
}

/// The paint of every object on zero-based page `index`, in the order PDFium
/// lists them. `None` when every colour on the page is plain RGB, so there is
/// nothing to keep.
pub(crate) fn read(doc: &Document, index: u32) -> Result<Option<Vec<Paint>>> {
    let page = lowlevel::page_id(doc, index)?;
    let ops = lowlevel::page_operations(doc, page)?;
    let mut stack: Vec<Paint> = Vec::new();
    let mut now = Paint::default();
    let mut out = Vec::new();
    for op in &ops {
        let set = |ops: &[Operation]| Some(ops.to_vec());
        match op.operator.as_str() {
            "q" => stack.push(now.clone()),
            "Q" => now = stack.pop().unwrap_or_default(),
            // Fill.
            "cs" => now.fill = space(op),
            "sc" | "scn" => {
                if let Some(f) = &mut now.fill {
                    f.truncate(1);
                    f.push(Operation::new("scn", op.operands.clone()));
                }
            }
            "g" | "k" => now.fill = set(std::slice::from_ref(op)),
            "rg" => now.fill = None,
            // Stroke.
            "CS" => now.stroke = space(op),
            "SC" | "SCN" => {
                if let Some(s) = &mut now.stroke {
                    s.truncate(1);
                    s.push(Operation::new("SCN", op.operands.clone()));
                }
            }
            "G" | "K" => now.stroke = set(std::slice::from_ref(op)),
            "RG" => now.stroke = None,
            // What PDFium makes an object of.
            "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "Do" | "BI" | "sh" => {
                out.push(now.clone())
            }
            "Tj" | "'" | "\"" | "TJ" if shows_text(op) => out.push(now.clone()),
            _ => {}
        }
    }
    Ok((!out.iter().all(Paint::is_plain)).then_some(out))
}

/// `name cs`: the operators that set the space, or `None` for plain RGB.
fn space(op: &Operation) -> Option<Vec<Operation>> {
    let name = op.operands.first()?.as_name().ok()?;
    (name != b"DeviceRGB").then(|| vec![op.clone()])
}

/// Whether a text-showing operator shows anything: PDFium makes no object of
/// an empty string.
fn shows_text(op: &Operation) -> bool {
    let len = |o: &Object| match o {
        Object::String(s, _) => s.len(),
        Object::Array(items) => {
            items.iter().map(|i| if let Object::String(s, _) = i { s.len() } else { 0 }).sum()
        }
        _ => 0,
    };
    op.operands.iter().map(len).sum::<usize>() > 0
}

/// Puts each object's paint back into the page PDFium wrote: `paints[i]` is
/// for the page's `i`-th object, `None` to keep what PDFium wrote. Changes
/// nothing, returning `false`, unless the page is laid out as PDFium writes
/// it, one `q … Q` group per object.
pub(crate) fn restore(doc: &mut Document, index: u32, paints: &[Option<Paint>]) -> Result<bool> {
    let page = lowlevel::page_id(doc, index)?;
    let ids = doc.get_page_contents(page);
    let mut streams = Vec::with_capacity(ids.len());
    for &id in &ids {
        let stream = doc.get_object(id).and_then(Object::as_stream).map_err(low)?;
        streams.push(lowlevel::decode(&lowlevel::content_of(stream)?)?);
    }
    // Each stream: `q`, defaults, then a group per object, then `Q`.
    let mut next = 0;
    let mut changed = vec![false; streams.len()];
    let mut rewritten = Vec::with_capacity(streams.len());
    for (s, ops) in streams.into_iter().enumerate() {
        let mut out = Vec::with_capacity(ops.len());
        let mut depth = 0usize;
        let mut paint: Option<&Paint> = None;
        for op in ops {
            match op.operator.as_str() {
                "q" => {
                    depth += 1;
                    if depth == 2 {
                        let Some(p) = paints.get(next) else { return Ok(false) };
                        paint = p.as_ref();
                        next += 1;
                    }
                    out.push(op);
                }
                "Q" => {
                    if depth == 0 {
                        return Ok(false);
                    }
                    if depth == 2 {
                        paint = None;
                    }
                    depth -= 1;
                    out.push(op);
                }
                "rg" if depth == 2 => match paint.and_then(|p| p.fill.as_ref()) {
                    Some(ops) => {
                        out.extend(ops.iter().cloned());
                        changed[s] = true;
                    }
                    None => out.push(op),
                },
                "RG" if depth == 2 => match paint.and_then(|p| p.stroke.as_ref()) {
                    Some(ops) => {
                        out.extend(ops.iter().cloned());
                        changed[s] = true;
                    }
                    None => out.push(op),
                },
                _ => out.push(op),
            }
        }
        if depth != 0 {
            return Ok(false);
        }
        rewritten.push(out);
    }
    if next != paints.len() {
        return Ok(false);
    }
    for ((id, ops), changed) in ids.into_iter().zip(rewritten).zip(changed) {
        if !changed {
            continue;
        }
        let mut stream = Stream::new(Dictionary::new(), lowlevel::encode(&ops)?);
        let _ = stream.compress();
        *doc.get_object_mut(id).map_err(low)? = Object::Stream(stream);
    }
    Ok(true)
}
