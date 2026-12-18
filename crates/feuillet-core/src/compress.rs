//! Making files smaller: images with more pixels than their printed size
//! needs are downsampled and stored as JPEG, and streams stored without
//! compression are compressed. Done with `lopdf`, so an image drawn on many
//! pages stays one image.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};

use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::history::Edited;
use crate::lowlevel::{self, deref_dict, low};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Compress {
    /// Images are kept at least this sharp where they are drawn largest.
    pub max_dpi: u32,
    /// JPEG quality, 30 to 95.
    pub quality: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressReport {
    /// Images made smaller.
    pub images: u32,
    /// Streams compressed that were stored as is.
    pub streams: u32,
    /// The file's size before and after, as it would be saved.
    pub before: u64,
    pub after: u64,
}

impl Engine {
    /// Shrinks images and compresses streams, as one undo step.
    pub fn compress(&self, doc: DocId, options: Compress) -> Result<Edited<CompressReport>> {
        if !(36..=1200).contains(&options.max_dpi) || !(30..=95).contains(&options.quality) {
            return Err(Error::InvalidRequest("resolution must be 36 to 1200 dpi, quality 30 to 95".into()));
        }
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let size = |d: &crate::engine::OpenDocument<'_>| -> Result<u64> {
                    let bytes = d.pdf.save_to_bytes()?;
                    Ok(lowlevel::cleaned(pdfium, bytes, d.password.as_deref()).len() as u64)
                };
                let before = size(d)?;
                let (images, streams) = lowlevel::apply(d, pdfium, |l| shrink(l, options))?;
                let after = size(d)?;
                Ok((CompressReport { images, streams, before, after }, None))
            })
        })
    }
}

fn shrink(doc: &mut Document, options: Compress) -> Result<(u32, u32)> {
    // How large, in points, each image is drawn at most.
    let mut drawn: HashMap<ObjectId, (f32, f32)> = HashMap::new();
    for page in doc.get_pages().into_values() {
        let resources = lowlevel::effective_resources(doc, page)?;
        let Ok(ops) = lowlevel::page_operations(doc, page) else { continue };
        walk(doc, &ops, &resources, IDENTITY, &mut drawn, &mut HashSet::new(), 0);
    }
    let mut images = 0;
    for (id, (w_pt, h_pt)) in drawn {
        let Ok(stream) = doc.get_object(id).and_then(Object::as_stream) else { continue };
        let Some(comps) = stream.dict.get(b"ColorSpace").ok().and_then(|cs| components(doc, cs)) else {
            continue;
        };
        if let Some(smaller) = downsample(stream, comps, w_pt, h_pt, options) {
            *doc.get_object_mut(id).map_err(low)? = Object::Stream(smaller);
            images += 1;
        }
    }
    // Streams stored as is (XMP metadata stays readable, as the spec asks).
    let mut streams = 0;
    for obj in doc.objects.values_mut() {
        if let Object::Stream(s) = obj
            && s.dict.get(b"Filter").is_err()
            && s.dict.get(b"Type").and_then(Object::as_name).ok() != Some(b"Metadata")
            && s.content.len() > 64
        {
            let len = s.content.len();
            let _ = s.compress();
            if s.content.len() < len {
                streams += 1;
            }
        }
    }
    Ok((images, streams))
}

type Matrix = [f32; 6];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn mul(m: Matrix, n: Matrix) -> Matrix {
    [
        m[0] * n[0] + m[1] * n[2],
        m[0] * n[1] + m[1] * n[3],
        m[2] * n[0] + m[3] * n[2],
        m[2] * n[1] + m[3] * n[3],
        m[4] * n[0] + m[5] * n[2] + n[4],
        m[4] * n[1] + m[5] * n[3] + n[5],
    ]
}

fn matrix_of(objs: &[Object]) -> Option<Matrix> {
    let nums: Vec<f32> = objs.iter().filter_map(|o| o.as_float().ok()).collect();
    (nums.len() == 6).then(|| [nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]])
}

/// Follows the drawing transform through `ops`, noting each image's size.
fn walk(
    doc: &Document,
    ops: &[Operation],
    resources: &Dictionary,
    start: Matrix,
    drawn: &mut HashMap<ObjectId, (f32, f32)>,
    forms: &mut HashSet<ObjectId>,
    depth: u32,
) {
    let xobjects = resources.get(b"XObject").ok().and_then(|x| deref_dict(doc, x)).unwrap_or_default();
    let mut ctm = start;
    let mut stack = Vec::new();
    for op in ops {
        match op.operator.as_str() {
            "q" => stack.push(ctm),
            "Q" => ctm = stack.pop().unwrap_or(start),
            "cm" => {
                if let Some(m) = matrix_of(&op.operands) {
                    ctm = mul(m, ctm);
                }
            }
            "Do" => {
                let Some(id) = op
                    .operands
                    .first()
                    .and_then(|n| n.as_name().ok())
                    .and_then(|n| xobjects.get(n).ok())
                    .and_then(|o| o.as_reference().ok())
                else {
                    continue;
                };
                let Ok(stream) = doc.get_object(id).and_then(Object::as_stream) else { continue };
                match stream.dict.get(b"Subtype").and_then(Object::as_name) {
                    Ok(b"Image") => {
                        // The unit square, mapped: its sides' lengths.
                        let w = (ctm[0] * ctm[0] + ctm[1] * ctm[1]).sqrt();
                        let h = (ctm[2] * ctm[2] + ctm[3] * ctm[3]).sqrt();
                        let e = drawn.entry(id).or_insert((0.0, 0.0));
                        *e = (e.0.max(w), e.1.max(h));
                    }
                    Ok(b"Form") if depth < 12 && forms.insert(id) => {
                        let m = stream
                            .dict
                            .get(b"Matrix")
                            .ok()
                            .and_then(|m| m.as_array().ok())
                            .and_then(|a| matrix_of(a));
                        let inner = stream
                            .dict
                            .get(b"Resources")
                            .ok()
                            .and_then(|r| deref_dict(doc, r))
                            .unwrap_or_default();
                        if let Ok(data) = lowlevel::content_of(stream)
                            && let Ok(form_ops) = lowlevel::decode(&data)
                        {
                            walk(
                                doc,
                                &form_ops,
                                &inner,
                                mul(m.unwrap_or(IDENTITY), ctm),
                                drawn,
                                forms,
                                depth + 1,
                            );
                        }
                        forms.remove(&id);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// Colour components of an RGB or gray colour space (device or ICC-based);
/// `None` for any other, which is left alone.
fn components(doc: &Document, cs: &Object) -> Option<u32> {
    let cs = match cs {
        Object::Reference(id) => doc.get_object(*id).ok()?,
        other => other,
    };
    match cs {
        Object::Name(n) if n == b"DeviceRGB" => Some(3),
        Object::Name(n) if n == b"DeviceGray" => Some(1),
        Object::Array(a) if a.first().and_then(|o| o.as_name().ok()) == Some(b"ICCBased") => {
            let id = a.get(1)?.as_reference().ok()?;
            let n = doc.get_object(id).ok()?.as_stream().ok()?.dict.get(b"N").ok()?.as_i64().ok()?;
            matches!(n, 1 | 3).then_some(n as u32)
        }
        _ => None,
    }
}

/// The image made smaller, or `None` to leave it: it is sharp enough
/// already, of a kind not handled, or would not get smaller.
fn downsample(stream: &Stream, comps: u32, w_pt: f32, h_pt: f32, options: Compress) -> Option<Stream> {
    let dict = &stream.dict;
    let int = |k: &[u8]| dict.get(k).ok().and_then(|v| v.as_i64().ok());
    let (w, h) = (int(b"Width")? as u32, int(b"Height")? as u32);
    if w < 16 || h < 16 || int(b"BitsPerComponent") != Some(8) {
        return None;
    }
    // Masks, decode arrays and colour keys change what samples mean.
    if dict.has(b"ImageMask") || dict.has(b"Decode") || dict.has(b"Mask") {
        return None;
    }
    let filters: Vec<Vec<u8>> = match dict.get(b"Filter") {
        Ok(Object::Name(n)) => vec![n.clone()],
        Ok(Object::Array(a)) => a.iter().filter_map(|o| o.as_name().ok().map(<[u8]>::to_vec)).collect(),
        _ => Vec::new(),
    };
    let jpeg = filters.last().is_some_and(|f| f == b"DCTDecode");
    // Pixels the largest drawing needs.
    let need = |pt: f32| (pt / 72.0 * options.max_dpi as f32).ceil().max(1.0);
    let scale = (need(w_pt) / w as f32).max(need(h_pt) / h as f32).min(1.0);
    // A JPEG already close to the target size is left alone: re-encoding
    // would only lose quality.
    if scale > 0.9 && jpeg {
        return None;
    }
    let pixels = if jpeg {
        if filters.len() != 1 {
            return None;
        }
        let img = image::load_from_memory_with_format(&stream.content, image::ImageFormat::Jpeg).ok()?;
        if img.width() != w || img.height() != h {
            return None;
        }
        img
    } else {
        let raw = stream.decompressed_content().ok()?;
        if raw.len() < (w * h * comps) as usize {
            return None;
        }
        let raw = raw[..(w * h * comps) as usize].to_vec();
        if comps == 3 {
            image::DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, raw)?)
        } else {
            image::DynamicImage::ImageLuma8(image::GrayImage::from_raw(w, h, raw)?)
        }
    };
    let (nw, nh) = (((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1));
    let resized =
        if scale < 1.0 { pixels.resize_exact(nw, nh, image::imageops::FilterType::Triangle) } else { pixels };
    let resized = if comps == 3 {
        image::DynamicImage::ImageRgb8(resized.to_rgb8())
    } else {
        image::DynamicImage::ImageLuma8(resized.to_luma8())
    };
    let mut out = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(Cursor::new(&mut out), options.quality);
    resized.write_with_encoder(encoder).ok()?;
    // Flate keeps drawings and screenshots sharp: use it when it is about as
    // small as JPEG.
    let mut flate = Stream::new(Dictionary::new(), resized.as_bytes().to_vec());
    let _ = flate.compress();
    let use_flate = flate.content.len() <= out.len() * 13 / 10;
    let (data, filter) = if use_flate { (flate.content, "FlateDecode") } else { (out, "DCTDecode") };
    if data.len() >= stream.content.len() * 9 / 10 {
        return None;
    }
    let mut new = dict.clone();
    new.set("Width", nw as i64);
    new.set("Height", nh as i64);
    new.set("Filter", Object::Name(filter.as_bytes().to_vec()));
    new.remove(b"DecodeParms");
    new.remove(b"Length");
    Some(Stream::new(new, data))
}
