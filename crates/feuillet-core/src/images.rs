//! Pages made from images: a new PDF from photos or scans, or images added
//! to a document as new pages. One image per page.
//!
//! JPEGs go in as they are (no re-encoding), turned upright by matrix when
//! the camera recorded an orientation. Other formats (PNG, GIF, WebP) are
//! decoded and stored losslessly. HEIC is converted by the app before it
//! gets here.

use pdfium_render::raw::{FPDF_DOCUMENT, FS_MATRIX};
use serde::Deserialize;

use crate::content::{MAX_IMAGE_BYTES, decode, load_jpeg, set_bitmap};
use crate::document::DocInfo;
use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::ffi::{PageObject, RawPage};
use crate::history::DocState;
use crate::pages::MAX_PAGE_SIDE;
use pdfium_render::prelude::PdfiumLibraryBindings;

/// Images per call.
pub const MAX_IMAGES: usize = 500;
/// Pixels per inch for pages that take the image's own size.
pub const IMAGE_PPI: f32 = 150.0;

/// How image pages are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageLayout {
    /// Page size in points (portrait), or `None` for each image's own size
    /// at [`IMAGE_PPI`] (or the resolution the file records).
    pub page: Option<PageSize>,
    /// With a page size: turn the page to landscape for wide images.
    pub auto_rotate: bool,
    /// `Fit` shows the whole image; `Fill` covers the page, cutting off
    /// what overflows.
    pub fit: Fit,
    /// White around the image, in points (fixed page sizes only).
    pub margin: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fit {
    Fit,
    Fill,
}

/// An image ready to place: its pixels or its JPEG bytes, its size as shown
/// (after orientation), and how to turn it upright.
struct Prepared {
    data: Data,
    /// Pixel size as displayed.
    width: u32,
    height: u32,
    /// Quarter turns clockwise needed to show a JPEG upright.
    quarter_turns: u8,
    /// Pixels per inch recorded in the file, if any.
    ppi: Option<f32>,
}

enum Data {
    Jpeg(Vec<u8>),
    Pixels(image::RgbaImage),
}

impl Engine {
    /// A new, unsaved document with one page per image, in order.
    pub fn images_to_pdf(&self, images: Vec<Vec<u8>>, layout: ImageLayout) -> Result<DocInfo> {
        check_layout(&layout)?;
        let prepared = prepare_all(images)?;
        let bytes = self.call(move |ws| {
            let pdf = ws.pdfium.create_new_pdf()?;
            let handle = pdfium_render::raw::document(&pdf);
            let b = pdfium_render::raw::bindings(&pdf);
            for (i, img) in prepared.iter().enumerate() {
                add_page(b, handle, i as u32, img, &layout)?;
            }
            Ok(pdf.save_to_bytes()?)
        })?;
        self.open_new(bytes)
    }

    /// Adds one page per image before page `at` (`at` = page count appends).
    pub fn insert_images(
        &self,
        doc: DocId,
        at: u32,
        images: Vec<Vec<u8>>,
        layout: ImageLayout,
    ) -> Result<DocState> {
        check_layout(&layout)?;
        let prepared = prepare_all(images)?;
        self.page_edit(doc, move |d| {
            let count = d.pdf.pages().len() as u32;
            if at > count {
                return Err(Error::PageOutOfRange { page: at, count });
            }
            let handle = pdfium_render::raw::document(&d.pdf);
            let b = pdfium_render::raw::bindings(&d.pdf);
            for (i, img) in prepared.iter().enumerate() {
                add_page(b, handle, at + i as u32, img, &layout)?;
            }
            Ok(())
        })
    }
}

fn check_layout(l: &ImageLayout) -> Result<()> {
    if let Some(p) = l.page
        && !(p.width.is_finite()
            && p.height.is_finite()
            && (72.0..=MAX_PAGE_SIDE).contains(&p.width)
            && (72.0..=MAX_PAGE_SIDE).contains(&p.height))
    {
        return Err(Error::InvalidRequest(format!("pages are 72 to {MAX_PAGE_SIDE} points per side")));
    }
    let short = l.page.map_or(f32::MAX, |p| p.width.min(p.height));
    if !l.margin.is_finite() || l.margin < 0.0 || l.margin * 2.0 > short - 36.0 {
        return Err(Error::InvalidRequest("the margin leaves no room for the image".into()));
    }
    Ok(())
}

fn prepare_all(images: Vec<Vec<u8>>) -> Result<Vec<Prepared>> {
    if images.is_empty() {
        return Err(Error::InvalidRequest("no images given".into()));
    }
    if images.len() > MAX_IMAGES {
        return Err(Error::InvalidRequest(format!("at most {MAX_IMAGES} images at a time")));
    }
    images
        .into_iter()
        .enumerate()
        .map(|(i, bytes)| {
            prepare(bytes).map_err(|e| match e {
                Error::InvalidRequest(m) => Error::InvalidRequest(format!("image {}: {m}", i + 1)),
                other => other,
            })
        })
        .collect()
}

fn prepare(bytes: Vec<u8>) -> Result<Prepared> {
    use image::ImageDecoder;
    use image::metadata::Orientation;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(Error::InvalidRequest("images are limited to 100 MB".into()));
    }
    let format = image::guess_format(&bytes)
        .map_err(|_| Error::InvalidRequest("this file is not a PNG, JPEG, GIF or WebP image".into()))?;
    let reader = image::ImageReader::with_format(std::io::Cursor::new(&bytes), format);
    let mut decoder =
        reader.into_decoder().map_err(|e| Error::InvalidRequest(format!("could not read the image: {e}")))?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let (w, h) = decoder.dimensions();
    let ppi = jpeg_ppi(&bytes);
    drop(decoder);
    let turns = match orientation {
        Orientation::NoTransforms => Some(0),
        Orientation::Rotate90 => Some(1),
        Orientation::Rotate180 => Some(2),
        Orientation::Rotate270 => Some(3),
        _ => None,
    };
    if format == image::ImageFormat::Jpeg
        && let Some(turns) = turns
    {
        let (width, height) = if turns % 2 == 1 { (h, w) } else { (w, h) };
        return Ok(Prepared { data: Data::Jpeg(bytes), width, height, quarter_turns: turns, ppi });
    }
    // Mirrored JPEGs and every other format: decode, turned upright.
    let mut img = image::DynamicImage::ImageRgba8(decode(&bytes, format)?);
    img.apply_orientation(orientation);
    let img = img.to_rgba8();
    let (width, height) = img.dimensions();
    Ok(Prepared { data: Data::Pixels(img), width, height, quarter_turns: 0, ppi })
}

/// The resolution a JPEG's JFIF header records, when it is a plausible scan
/// resolution. Cameras write 72 whatever they mean, so 72 is ignored.
fn jpeg_ppi(bytes: &[u8]) -> Option<f32> {
    // SOI, then an APP0 "JFIF\0" segment: version, units, X density, Y density.
    if bytes.len() < 18 || bytes[..4] != [0xFF, 0xD8, 0xFF, 0xE0] || &bytes[6..11] != b"JFIF\0" {
        return None;
    }
    let units = bytes[13];
    let x = u16::from_be_bytes([bytes[14], bytes[15]]) as f32;
    let ppi = match units {
        1 => x,
        2 => x * 2.54,
        _ => return None,
    };
    (96.0..=1200.0).contains(&ppi).then_some(ppi)
}

/// Adds page `index` showing `img` as `layout` says.
fn add_page(
    b: &dyn PdfiumLibraryBindings,
    doc: FPDF_DOCUMENT,
    index: u32,
    img: &Prepared,
    layout: &ImageLayout,
) -> Result<()> {
    let wide = img.width > img.height;
    let (pw, ph) = match layout.page {
        None => {
            let ppi = img.ppi.unwrap_or(IMAGE_PPI);
            let scale = 72.0 / ppi;
            let (w, h) = (img.width as f32 * scale, img.height as f32 * scale);
            // Very large images are scaled down to the largest page allowed.
            let shrink = (MAX_PAGE_SIDE / w.max(h)).min(1.0);
            ((w * shrink).max(1.0), (h * shrink).max(1.0))
        }
        Some(p) => {
            let (short, long) = (p.width.min(p.height), p.width.max(p.height));
            if layout.auto_rotate {
                if wide { (long, short) } else { (short, long) }
            } else {
                (p.width, p.height)
            }
        }
    };
    let margin = if layout.page.is_some() { layout.margin } else { 0.0 };
    let page = unsafe { b.FPDFPage_New(doc, index as i32, pw as f64, ph as f64) };
    if page.is_null() {
        return Err(Error::Pdfium("could not create the page".into()));
    }
    let raw = RawPage { b, doc, page };
    let result = (|| {
        let obj = PageObject::adopt(b, unsafe { b.FPDFPageObj_NewImageObj(doc) });
        match &img.data {
            Data::Jpeg(bytes) => {
                load_jpeg(&raw, &obj, bytes)?;
            }
            Data::Pixels(px) => {
                set_bitmap(&raw, &obj, px)?;
            }
        }
        // The area for the image, and its size there.
        let (bw, bh) = (pw - 2.0 * margin, ph - 2.0 * margin);
        let aspect = img.width as f32 / img.height as f32;
        let cover = layout.fit == Fit::Fill;
        let (w, h) = if (bw / bh > aspect) != cover { (bh * aspect, bh) } else { (bw, bw / aspect) };
        let (x, y) = (margin + (bw - w) / 2.0, margin + (bh - h) / 2.0);
        // The unit square of the image, turned so it reads upright.
        let m = match img.quarter_turns {
            1 => FS_MATRIX { a: 0.0, b: -h, c: w, d: 0.0, e: x, f: y + h },
            2 => FS_MATRIX { a: -w, b: 0.0, c: 0.0, d: -h, e: x + w, f: y + h },
            3 => FS_MATRIX { a: 0.0, b: h, c: -w, d: 0.0, e: x + w, f: y },
            _ => FS_MATRIX { a: w, b: 0.0, c: 0.0, d: h, e: x, f: y },
        };
        unsafe { b.FPDFPageObj_SetMatrix(obj.raw(), &m) };
        raw.insert(obj, None)?;
        raw.generate_content()
    })();
    unsafe { b.FPDF_ClosePage(page) };
    result
}
