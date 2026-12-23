//! Page images: whole pages, or 512 px tiles at high zoom, as PNG.
//!
//! PDFium draws the bitmap on the engine thread; PNG encoding happens on the
//! calling thread, so several pages can encode in parallel while the engine
//! moves on. Results go into a byte-bounded LRU cache keyed by document,
//! revision, page, scale and tile.

use std::sync::Arc;

use lru::LruCache;
use pdfium_render::prelude::{PdfBitmap, PdfBitmapFormat, PdfColor, PdfRenderConfig};
use serde::Deserialize;

use crate::engine::{DocId, Engine, RenderLane, Workspace};
use crate::error::{Error, Result};

/// Side of a square tile, in device pixels.
pub const TILE_SIZE: u32 = 512;
/// Scale of the quick first pass shown while the sharp image renders.
pub const PREVIEW_SCALE: f32 = 0.5;
/// Default size of the tile cache.
pub const DEFAULT_CACHE_BYTES: usize = 256 * 1024 * 1024;

/// Whole-page images are capped at this many pixels; bigger requests are
/// scaled down. The UI switches to tiles long before.
const MAX_PAGE_PIXELS: u64 = 32_000_000;
const MAX_PAGE_SIDE: u32 = 16_384;
const MIN_SCALE: f32 = 0.01;
const MAX_SCALE: f32 = 64.0;

/// One image request. `scale` is device pixels per PDF point (zoom × screen
/// pixel ratio). `tile` is a (column, row) of [`TILE_SIZE`] squares.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct RenderRequest {
    pub doc: DocId,
    pub page: u32,
    /// The document revision the UI expects. Part of the cache key, so images
    /// from before an edit are never served after it.
    pub rev: u64,
    pub scale: f32,
    pub tile: Option<(u32, u32)>,
    /// Goes in the preview lane, ahead of sharp renders.
    pub preview: bool,
    /// The colours to draw text and line art in.
    #[serde(default)]
    pub colors: PageColors,
}

/// Reading colours. Dark and sepia redraw text and line art in the scheme's
/// colours on its background; images keep theirs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PageColors {
    #[default]
    Normal,
    Dark,
    Sepia,
}

impl PageColors {
    /// (background, filled shapes, lines and text), as ARGB.
    fn scheme(self) -> Option<(u32, u32, u32)> {
        match self {
            PageColors::Normal => None,
            PageColors::Dark => Some((0xFF1E_1E1E, 0xFF2C_2C2C, 0xFFE0_E0E0)),
            PageColors::Sepia => Some((0xFFF4_ECD8, 0xFFE8_DCC0, 0xFF5B_4636)),
        }
    }

    pub fn parse(s: &str) -> Option<PageColors> {
        match s {
            "normal" => Some(PageColors::Normal),
            "dark" => Some(PageColors::Dark),
            "sepia" => Some(PageColors::Sepia),
            _ => None,
        }
    }
}

/// An encoded page image.
#[derive(Debug)]
pub struct Tile {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

struct Bitmap {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

impl Engine {
    /// Returns the image for `req`, from the cache or freshly rendered.
    pub fn render(&self, req: &RenderRequest) -> Result<Arc<Tile>> {
        if !req.scale.is_finite() || !(MIN_SCALE..=MAX_SCALE).contains(&req.scale) {
            return Err(Error::InvalidRequest(format!("scale {} out of range", req.scale)));
        }
        let key = TileKey::of(req);
        if let Some(tile) = self.cache().get(&key) {
            return Ok(tile);
        }

        let lane = if req.preview { RenderLane::Preview } else { RenderLane::Sharp };
        let r = *req;
        let bitmap = self.call_render(req.doc, req.page, lane, move |ws| draw(ws, &r))?;
        let tile = Arc::new(Tile { png: encode_png(&bitmap)?, width: bitmap.width, height: bitmap.height });
        self.cache().insert(key, Arc::clone(&tile));
        Ok(tile)
    }

    /// Bytes currently held by the tile cache.
    pub fn cache_bytes(&self) -> usize {
        self.cache().bytes
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, TileCache> {
        self.tiles.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Pixel size of a whole page at `scale`, capped to the page limits.
fn page_pixels(width_pt: f32, height_pt: f32, scale: f32, capped: bool) -> (u32, u32) {
    let mut scale = scale;
    if capped {
        let (w, h) = (f64::from(width_pt * scale), f64::from(height_pt * scale));
        let by_area = (MAX_PAGE_PIXELS as f64 / (w * h).max(1.0)).sqrt();
        let by_side = f64::from(MAX_PAGE_SIDE) / w.max(h).max(1.0);
        let shrink = by_area.min(by_side).min(1.0);
        scale *= shrink as f32;
    }
    let px = |pt: f32| ((pt * scale).round() as u32).max(1);
    (px(width_pt), px(height_pt))
}

fn draw(ws: &mut Workspace<'_>, r: &RenderRequest) -> Result<Bitmap> {
    let doc = ws.doc(r.doc)?;
    let pages = doc.pdf.pages();
    let count = pages.len() as u32;
    if r.page >= count {
        return Err(Error::PageOutOfRange { page: r.page, count });
    }
    let page = pages.get(r.page as i32)?;
    let (w, h) = page_pixels(page.width().value, page.height().value, r.scale, r.tile.is_none());

    let (ox, oy, bw, bh) = match r.tile {
        None => (0, 0, w, h),
        Some((col, row)) => {
            let (ox, oy) = (col.saturating_mul(TILE_SIZE), row.saturating_mul(TILE_SIZE));
            if ox >= w || oy >= h {
                return Err(Error::InvalidRequest(format!("tile ({col}, {row}) is outside the page")));
            }
            (ox, oy, TILE_SIZE.min(w - ox), TILE_SIZE.min(h - oy))
        }
    };

    if let Some(scheme) = r.colors.scheme() {
        return draw_in_colors(&doc.pdf, &page, (w, h), (ox, oy, bw, bh), scheme);
    }

    let mut bitmap = PdfBitmap::empty(bw as i32, bh as i32, PdfBitmapFormat::BGRA)?;
    let config = PdfRenderConfig::new()
        .set_fixed_size(w as i32, h as i32)
        .set_origin(-(ox as i32), -(oy as i32))
        .render_annotations(true)
        .render_form_data(true)
        .set_clear_color(PdfColor::WHITE)
        .set_reverse_byte_order(true);
    page.render_into_bitmap_with_config(&mut bitmap, &config)?;

    Ok(Bitmap { rgba: bitmap.as_rgba_bytes(), width: bw, height: bh })
}

/// Renders through PDFium's colour scheme: the background is filled with the
/// scheme's colour, then text and paths are drawn in its colours while
/// images keep their own. Annotations are drawn too, and form fields keep
/// their usual look so their values stay readable.
fn draw_in_colors(
    pdf: &pdfium_render::prelude::PdfDocument<'_>,
    page: &pdfium_render::prelude::PdfPage<'_>,
    (w, h): (u32, u32),
    (ox, oy, bw, bh): (u32, u32, u32, u32),
    (background, fill, ink): (u32, u32, u32),
) -> Result<Bitmap> {
    use pdfium_render::raw::{
        FPDF_ANNOT, FPDF_COLORSCHEME, FPDF_LCD_TEXT, FPDF_RENDER_TOBECONTINUED, IFSDK_PAUSE,
    };
    // PDFium refuses a colour-scheme render without a pause callback; this
    // one never asks to pause.
    unsafe extern "C" fn never(_: *mut IFSDK_PAUSE) -> pdfium_render::raw::FPDF_BOOL {
        0
    }
    let mut pause = IFSDK_PAUSE { version: 1, NeedToPauseNow: Some(never), user: std::ptr::null_mut() };
    let raw = crate::ffi::RawPage::new(pdf, page);
    let b = raw.b;
    let bitmap = unsafe { b.FPDFBitmap_Create(bw as i32, bh as i32, 0) };
    if bitmap.is_null() {
        return Err(Error::Pdfium("could not allocate a page image".into()));
    }
    let (fill, ink) = (u64::from(fill), u64::from(ink));
    let scheme = FPDF_COLORSCHEME {
        path_fill_color: fill,
        path_stroke_color: ink,
        text_fill_color: ink,
        text_stroke_color: ink,
    };
    unsafe {
        b.FPDFBitmap_FillRect(bitmap, 0, 0, bw as i32, bh as i32, u64::from(background));
        let flags = (FPDF_ANNOT | FPDF_LCD_TEXT) as i32;
        let mut status = b.FPDF_RenderPageBitmapWithColorScheme_Start(
            bitmap,
            raw.page,
            -(ox as i32),
            -(oy as i32),
            w as i32,
            h as i32,
            0,
            flags,
            &scheme,
            &mut pause,
        );
        // The callback never pauses, so the render finishes in one call; the
        // loop is a guard in case PDFium reports it as still running.
        let mut guard = 0;
        while status == FPDF_RENDER_TOBECONTINUED as i32 && guard < 1000 {
            status = b.FPDF_RenderPage_Continue(raw.page, &mut pause);
            guard += 1;
        }
        b.FPDF_RenderPage_Close(raw.page);
        // Form fields, with their values, as the normal render draws them.
        // Their text is usually black, so on a dark page each visible field
        // gets a light backing first, like a field on a paper form.
        if let Some(form) = pdfium_render::raw::form(pdf) {
            if background & 0xFF < 0x80 {
                light_fields(&raw, bitmap, (ox, oy), (w, h));
            }
            b.FPDF_FFLDraw(form, bitmap, raw.page, -(ox as i32), -(oy as i32), w as i32, h as i32, 0, flags);
        }
    }
    let stride = unsafe { b.FPDFBitmap_GetStride(bitmap) }.max(0) as usize;
    let data = unsafe { b.FPDFBitmap_GetBuffer(bitmap) } as *const u8;
    let mut rgba = Vec::with_capacity(bw as usize * bh as usize * 4);
    for row in 0..bh as usize {
        let line = unsafe { std::slice::from_raw_parts(data.add(row * stride), bw as usize * 4) };
        for px in line.chunks_exact(4) {
            // BGRx to RGBA.
            rgba.extend_from_slice(&[px[2], px[1], px[0], 0xFF]);
        }
    }
    unsafe { b.FPDFBitmap_Destroy(bitmap) };
    Ok(Bitmap { rgba, width: bw, height: bh })
}

/// Fills each visible form field's rectangle with white in `bitmap`.
fn light_fields(
    raw: &crate::ffi::RawPage<'_>,
    bitmap: pdfium_render::raw::FPDF_BITMAP,
    (ox, oy): (u32, u32),
    (w, h): (u32, u32),
) {
    use pdfium_render::raw::{
        FPDF_ANNOT_FLAG_HIDDEN, FPDF_ANNOT_FLAG_NOVIEW, FPDF_ANNOT_WIDGET, FPDF_ANNOT_XFAWIDGET,
    };
    let b = raw.b;
    for i in 0..raw.annot_count() {
        let Ok(annot) = raw.annot(i) else { continue };
        if !matches!(annot.subtype(), FPDF_ANNOT_WIDGET | FPDF_ANNOT_XFAWIDGET) {
            continue;
        }
        let flags = unsafe { b.FPDFAnnot_GetFlags(annot.raw()) } as u32;
        if flags & (FPDF_ANNOT_FLAG_HIDDEN | FPDF_ANNOT_FLAG_NOVIEW) != 0 {
            continue;
        }
        let Some(r) = annot.rect() else { continue };
        let corner = |x: f32, y: f32| {
            let (mut dx, mut dy) = (0, 0);
            unsafe {
                b.FPDF_PageToDevice(
                    raw.page,
                    -(ox as i32),
                    -(oy as i32),
                    w as i32,
                    h as i32,
                    0,
                    f64::from(x),
                    f64::from(y),
                    &mut dx,
                    &mut dy,
                )
            };
            (dx, dy)
        };
        let (ax, ay) = corner(r.left, r.top);
        let (bx, by) = corner(r.right, r.bottom);
        let (x0, y0) = (ax.min(bx), ay.min(by));
        let (fw, fh) = ((ax - bx).abs(), (ay - by).abs());
        if fw > 0 && fh > 0 {
            unsafe { b.FPDFBitmap_FillRect(bitmap, x0, y0, fw, fh, 0xFFFF_FFFF) };
        }
    }
}

/// Pages are opaque, so drop alpha and encode RGB with fast compression.
fn encode_png(bitmap: &Bitmap) -> Result<Vec<u8>> {
    let px = (bitmap.width * bitmap.height) as usize;
    let stride = bitmap.rgba.len() / bitmap.height.max(1) as usize;
    let mut rgb = Vec::with_capacity(px * 3);
    for row in bitmap.rgba.chunks_exact(stride) {
        for p in row[..bitmap.width as usize * 4].chunks_exact(4) {
            rgb.extend_from_slice(&p[..3]);
        }
    }

    let mut out = Vec::with_capacity(px / 2);
    let mut encoder = png::Encoder::new(&mut out, bitmap.width, bitmap.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|e| Error::Pdfium(format!("png: {e}")))?;
    writer.write_image_data(&rgb).map_err(|e| Error::Pdfium(format!("png: {e}")))?;
    writer.finish().map_err(|e| Error::Pdfium(format!("png: {e}")))?;
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TileKey {
    doc: DocId,
    rev: u64,
    page: u32,
    /// Scale in thousandths, so nearly equal floats share an entry.
    scale_milli: u32,
    tile: Option<(u32, u32)>,
    colors: PageColors,
}

impl TileKey {
    fn of(r: &RenderRequest) -> TileKey {
        TileKey {
            doc: r.doc,
            rev: r.rev,
            page: r.page,
            scale_milli: (r.scale * 1000.0).round() as u32,
            tile: r.tile,
            colors: r.colors,
        }
    }
}

/// Least-recently-used tiles, bounded by total PNG bytes.
pub(crate) struct TileCache {
    map: LruCache<TileKey, Arc<Tile>>,
    bytes: usize,
    capacity: usize,
}

impl TileCache {
    pub(crate) fn new(capacity: usize) -> TileCache {
        TileCache { map: LruCache::unbounded(), bytes: 0, capacity }
    }

    fn get(&mut self, key: &TileKey) -> Option<Arc<Tile>> {
        self.map.get(key).cloned()
    }

    fn insert(&mut self, key: TileKey, tile: Arc<Tile>) {
        let size = tile.png.len();
        if size > self.capacity {
            return;
        }
        if let Some(old) = self.map.put(key, tile) {
            self.bytes -= old.png.len();
        }
        self.bytes += size;
        while self.bytes > self.capacity {
            match self.map.pop_lru() {
                Some((_, evicted)) => self.bytes -= evicted.png.len(),
                None => break,
            }
        }
    }

    pub(crate) fn remove_doc(&mut self, doc: DocId) {
        let keys: Vec<TileKey> = self.map.iter().filter(|(k, _)| k.doc == doc).map(|(k, _)| *k).collect();
        for key in keys {
            if let Some(tile) = self.map.pop(&key) {
                self.bytes -= tile.png.len();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(bytes: usize) -> Arc<Tile> {
        Arc::new(Tile { png: vec![0; bytes], width: 1, height: 1 })
    }

    fn key(doc: DocId, page: u32) -> TileKey {
        TileKey { doc, rev: 0, page, scale_milli: 1000, tile: None, colors: PageColors::Normal }
    }

    #[test]
    fn cache_evicts_least_recently_used_by_bytes() {
        let mut cache = TileCache::new(100);
        cache.insert(key(1, 0), tile(40));
        cache.insert(key(1, 1), tile(40));
        assert!(cache.get(&key(1, 0)).is_some()); // page 1 is now the oldest
        cache.insert(key(1, 2), tile(40));
        assert!(cache.get(&key(1, 1)).is_none());
        assert!(cache.get(&key(1, 0)).is_some());
        assert_eq!(cache.bytes, 80);

        cache.insert(key(2, 0), tile(500)); // larger than the whole cache: skipped
        assert_eq!(cache.bytes, 80);

        cache.remove_doc(1);
        assert_eq!(cache.bytes, 0);
    }

    #[test]
    fn huge_pages_are_capped() {
        // A0 poster at 800 % on a 2× screen.
        let (w, h) = page_pixels(2384.0, 3370.0, 16.0, true);
        assert!(u64::from(w) * u64::from(h) <= MAX_PAGE_PIXELS + 10_000);
        assert!(w <= MAX_PAGE_SIDE && h <= MAX_PAGE_SIDE);
        // Tiles are not capped: they address the full-size page.
        assert_eq!(page_pixels(2384.0, 3370.0, 16.0, false), (38144, 53920));
    }
}
