//! Shared test setup: one engine for the whole test binary, and a tiny PDF
//! writer so tests build exactly the files they need instead of shipping
//! third-party samples.

#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::OnceLock;

use feuillet_core::Engine;
use md5::{Digest, Md5};

/// PDFium can be bound once per process, so every test shares this engine.
pub fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let lib = pdfium_path();
        assert!(
            lib.exists(),
            "PDFium not found at {}. Run scripts/fetch-pdfium.sh (or .ps1) first, \
             or set FEUILLET_PDFIUM to the library path.",
            lib.display()
        );
        Engine::start(&lib).expect("engine starts")
    })
}

pub fn pdfium_path() -> PathBuf {
    if let Some(path) = std::env::var_os("FEUILLET_PDFIUM") {
        return path.into();
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/pdfium")
        .join(feuillet_core::pdfium_library_name())
}

/// A bookmark: title, target page (if any), whether to point there through a
/// GoTo action instead of /Dest, and children.
pub struct Bookmark {
    pub title: &'static str,
    pub page: Option<usize>,
    pub via_action: bool,
    pub children: Vec<Bookmark>,
}

impl Bookmark {
    pub fn to(title: &'static str, page: usize) -> Self {
        Bookmark { title, page: Some(page), via_action: false, children: vec![] }
    }
}

/// Builds a small but valid PDF.
/// x, y, size, matrix scale, text.
type PlacedText = (f32, f32, f32, f32, String);

#[derive(Default)]
pub struct PdfBuilder {
    version: Option<&'static str>,
    /// (width, height, /Rotate)
    pages: Vec<(f32, f32, i32)>,
    /// Text drawn on each page, in PDF space.
    texts: Vec<Vec<PlacedText>>,
    /// Raw content operators per page, drawn before the text. They may use
    /// the colour space /CS0, a CalRGB space (not a Device space).
    raw: Vec<String>,
    info: Vec<(&'static str, &'static str)>,
    outline: Vec<Bookmark>,
    user_password: Option<&'static str>,
    /// Raw annotation dictionaries per page, as written by another app.
    annots: Vec<Vec<String>>,
    /// Free-standing objects, referenced from other strings as `@n@` tokens.
    extra: Vec<String>,
    /// Tokens of the terminal form fields listed in /AcroForm /Fields.
    fields: Vec<String>,
    /// The catalog's /Lang.
    lang: Option<&'static str>,
}

impl PdfBuilder {
    pub fn new() -> Self {
        PdfBuilder { version: Some("1.7"), ..Default::default() }
    }
    pub fn lang(mut self, tag: &'static str) -> Self {
        self.lang = Some(tag);
        self
    }
    pub fn version(mut self, v: &'static str) -> Self {
        self.version = Some(v);
        self
    }
    pub fn page(mut self, width: f32, height: f32) -> Self {
        self.pages.push((width, height, 0));
        self
    }
    pub fn rotated_page(mut self, width: f32, height: f32, rotate: i32) -> Self {
        self.pages.push((width, height, rotate));
        self
    }
    pub fn pages(mut self, n: usize, width: f32, height: f32) -> Self {
        self.pages.extend(std::iter::repeat_n((width, height, 0), n));
        self
    }
    /// Draws `text` in Helvetica on the last page added; (x, y) is the baseline start.
    pub fn text(mut self, x: f32, y: f32, size: f32, text: &str) -> Self {
        let page = self.pages.len().checked_sub(1).expect("add a page first");
        self.texts.resize(self.pages.len(), Vec::new());
        self.texts[page].push((x, y, size, 1.0, text.to_string()));
        self
    }
    /// Like `text`, but at size `size` scaled by `scale` through the text
    /// matrix (as many producers write it).
    pub fn scaled_text(mut self, x: f32, y: f32, size: f32, scale: f32, text: &str) -> Self {
        let page = self.pages.len().checked_sub(1).expect("add a page first");
        self.texts.resize(self.pages.len(), Vec::new());
        self.texts[page].push((x, y, size, scale, text.to_string()));
        self
    }
    /// Appends raw content operators to the last page (see `raw`).
    pub fn raw_content(mut self, ops: &str) -> Self {
        let page = self.pages.len().checked_sub(1).expect("add a page first");
        self.raw.resize(self.pages.len(), String::new());
        self.raw[page].push_str(ops);
        self.raw[page].push('\n');
        self
    }
    /// Adds a raw annotation dictionary to the last page, for example
    /// `<< /Type /Annot /Subtype /Square /Rect [10 10 50 50] >>`. Strings in
    /// it are not encrypted, so don't combine with a password.
    pub fn annot(mut self, dict: &str) -> Self {
        let page = self.pages.len().checked_sub(1).expect("add a page first");
        self.annots.resize(self.pages.len(), Vec::new());
        self.annots[page].push(dict.to_string());
        self
    }
    /// Reserves an object and returns its token (`@n@`), which becomes an
    /// indirect reference wherever it appears in another object or annotation.
    pub fn reserve(&mut self) -> String {
        self.extra.push(String::new());
        format!("@{}@", self.extra.len() - 1)
    }
    pub fn define(&mut self, token: &str, body: &str) {
        let n: usize = token.trim_matches('@').parse().expect("a token from reserve()");
        self.extra[n] = body.to_string();
    }
    /// Adds an object and returns its token.
    pub fn object(&mut self, body: &str) -> String {
        let t = self.reserve();
        self.define(&t, body);
        t
    }
    /// Adds a content stream object (for appearance streams) and returns its token.
    pub fn form_xobject(&mut self, bbox: [f32; 4], content: &str) -> String {
        let [a, b, c, d] = bbox;
        self.object(&format!(
            "<< /Type /XObject /Subtype /Form /BBox [{a} {b} {c} {d}] /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ))
    }
    /// Lists a field (by token) in /AcroForm /Fields.
    pub fn field(&mut self, token: &str) {
        self.fields.push(token.to_string());
    }
    /// Puts a widget annotation (by token) on the last page.
    pub fn widget(&mut self, token: &str) {
        let page = self.pages.len().checked_sub(1).expect("add a page first");
        self.annots.resize(self.pages.len(), Vec::new());
        self.annots[page].push(format!("\u{0}{token}"));
    }
    pub fn info(mut self, key: &'static str, value: &'static str) -> Self {
        self.info.push((key, value));
        self
    }
    pub fn outline(mut self, items: Vec<Bookmark>) -> Self {
        self.outline = items;
        self
    }
    /// Encrypts with the standard security handler (RC4, 40-bit, revision 2).
    /// Info and outline strings are not encrypted, so leave them empty.
    pub fn user_password(mut self, password: &'static str) -> Self {
        self.user_password = Some(password);
        self
    }

    pub fn build(self) -> Vec<u8> {
        assert!(
            self.user_password.is_none()
                || (self.info.is_empty() && self.outline.is_empty() && self.annots.is_empty()),
            "encrypted fixtures carry no strings"
        );
        let mut objs: Vec<String> = Vec::new(); // objs[i] is object i + 1
        let mut alloc = |objs: &mut Vec<String>| {
            objs.push(String::new());
            objs.len()
        };

        let catalog = alloc(&mut objs);
        let pages_root = alloc(&mut objs);
        let page_ids: Vec<usize> = self.pages.iter().map(|_| alloc(&mut objs)).collect();

        let font = (!self.texts.is_empty()).then(|| {
            let id = alloc(&mut objs);
            objs[id - 1] =
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into();
            id
        });
        for (i, (&(w, h, rotate), &id)) in self.pages.iter().zip(&page_ids).enumerate() {
            let mut extra = String::new();
            let mut resources = "<< >>".to_string();
            let raw = self.raw.get(i).cloned().unwrap_or_default();
            let lines = self.texts.get(i).cloned().unwrap_or_default();
            if !lines.is_empty() || !raw.is_empty() {
                let text: String = lines
                    .iter()
                    .map(|(x, y, size, k, t)| {
                        format!("BT /F1 {size} Tf {k} 0 0 {k} {x} {y} Tm ({}) Tj ET\n", escape(t))
                    })
                    .collect();
                let body = format!("{raw}{text}");
                let stream = alloc(&mut objs);
                objs[stream - 1] = format!("<< /Length {} >>\nstream\n{body}endstream", body.len());
                extra = format!(" /Contents {stream} 0 R");
                let fonts = font.map(|f| format!("/Font << /F1 {f} 0 R >>")).unwrap_or_default();
                resources = format!(
                    "<< {fonts} /ColorSpace << /CS0 [/CalRGB << /WhitePoint [0.9505 1 1.089] >>] >> >>"
                );
            }
            if let Some(annots) = self.annots.get(i).filter(|a| !a.is_empty()) {
                let refs: Vec<String> = annots
                    .iter()
                    .map(|dict| {
                        if let Some(token) = dict.strip_prefix('\u{0}') {
                            return token.to_string();
                        }
                        let a = alloc(&mut objs);
                        objs[a - 1] = dict.clone();
                        format!("{a} 0 R")
                    })
                    .collect();
                extra.push_str(&format!(" /Annots [{}]", refs.join(" ")));
            }
            objs[id - 1] = format!(
                "<< /Type /Page /Parent {pages_root} 0 R /MediaBox [0 0 {w} {h}] /Rotate {rotate} /Resources {resources}{extra} >>"
            );
        }
        let kids: Vec<String> = page_ids.iter().map(|id| format!("{id} 0 R")).collect();
        objs[pages_root - 1] =
            format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), page_ids.len());

        let mut catalog_extra = String::new();
        if !self.outline.is_empty() {
            let root = alloc(&mut objs);
            let (first, last, count) = write_bookmarks(&self.outline, root, &page_ids, &mut objs, &mut alloc);
            objs[root - 1] =
                format!("<< /Type /Outlines /First {first} 0 R /Last {last} 0 R /Count {count} >>");
            catalog_extra = format!(" /Outlines {root} 0 R");
        }
        if !self.fields.is_empty() {
            let helv = alloc(&mut objs);
            objs[helv - 1] =
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into();
            catalog_extra.push_str(&format!(
                " /AcroForm << /Fields [{}] /DR << /Font << /Helv {helv} 0 R >> >> /DA (/Helv 0 Tf 0 g) >>",
                self.fields.join(" ")
            ));
        }
        if let Some(tag) = self.lang {
            catalog_extra.push_str(&format!(" /Lang ({tag})"));
        }
        objs[catalog - 1] = format!("<< /Type /Catalog /Pages {pages_root} 0 R{catalog_extra} >>");

        // Free-standing objects, then turn every token into a reference.
        let extra_ids: Vec<usize> = self.extra.iter().map(|_| alloc(&mut objs)).collect();
        for (body, &id) in self.extra.iter().zip(&extra_ids) {
            objs[id - 1] = body.clone();
        }
        for body in objs.iter_mut() {
            for (n, id) in extra_ids.iter().enumerate().rev() {
                *body = body.replace(&format!("@{n}@"), &format!("{id} 0 R"));
            }
        }

        let mut trailer_extra = String::new();
        if !self.info.is_empty() {
            let info = alloc(&mut objs);
            let entries: Vec<String> =
                self.info.iter().map(|(k, v)| format!("/{k} ({})", escape(v))).collect();
            objs[info - 1] = format!("<< {} >>", entries.join(" "));
            trailer_extra.push_str(&format!(" /Info {info} 0 R"));
        }

        let file_id = *b"feuillet-fixture";
        if let Some(password) = self.user_password {
            let (o, u) = rc4_40_entries(password, &file_id);
            let encrypt = alloc(&mut objs);
            objs[encrypt - 1] = format!(
                "<< /Filter /Standard /V 1 /R 2 /Length 40 /P -4 /O <{}> /U <{}> >>",
                hex(&o),
                hex(&u)
            );
            trailer_extra.push_str(&format!(" /Encrypt {encrypt} 0 R"));
        }

        // Serialise with a correct cross-reference table.
        let mut out = format!("%PDF-{}\n%\u{e2}\u{e3}\n", self.version.unwrap_or("1.7")).into_bytes();
        let mut offsets = Vec::with_capacity(objs.len());
        for (i, body) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        let id = hex(&file_id);
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root {catalog} 0 R{trailer_extra} /ID [<{id}> <{id}>] >>\nstartxref\n{xref}\n%%EOF\n",
                objs.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}

/// Writes one level of bookmarks; returns (first id, last id, visible count).
fn write_bookmarks(
    items: &[Bookmark],
    parent: usize,
    page_ids: &[usize],
    objs: &mut Vec<String>,
    alloc: &mut impl FnMut(&mut Vec<String>) -> usize,
) -> (usize, usize, usize) {
    let ids: Vec<usize> = items.iter().map(|_| alloc(objs)).collect();
    let mut count = items.len();
    for (i, item) in items.iter().enumerate() {
        let mut dict = format!("<< /Title ({}) /Parent {parent} 0 R", escape(item.title));
        if i > 0 {
            dict.push_str(&format!(" /Prev {} 0 R", ids[i - 1]));
        }
        if i + 1 < ids.len() {
            dict.push_str(&format!(" /Next {} 0 R", ids[i + 1]));
        }
        if let Some(page) = item.page {
            let dest = format!("[{} 0 R /Fit]", page_ids[page]);
            if item.via_action {
                dict.push_str(&format!(" /A << /S /GoTo /D {dest} >>"));
            } else {
                dict.push_str(&format!(" /Dest {dest}"));
            }
        }
        if !item.children.is_empty() {
            let (first, last, n) = write_bookmarks(&item.children, ids[i], page_ids, objs, alloc);
            dict.push_str(&format!(" /First {first} 0 R /Last {last} 0 R /Count {n}"));
            count += n;
        }
        dict.push_str(" >>");
        objs[ids[i] - 1] = dict;
    }
    (ids[0], *ids.last().unwrap(), count)
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

const PAD: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08, 0x2E,
    0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

fn padded(password: &str) -> [u8; 32] {
    let mut out = PAD;
    let bytes = password.as_bytes();
    let n = bytes.len().min(32);
    out[..n].copy_from_slice(&bytes[..n]);
    out[n..].copy_from_slice(&PAD[..32 - n]);
    out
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

/// /O and /U for revision 2, owner password = user password (PDF 1.7, 7.6.3.3–4).
fn rc4_40_entries(password: &str, file_id: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let pw = padded(password);
    let owner_key = &Md5::digest(pw)[..5];
    let o = rc4(owner_key, &pw);

    let mut h = Md5::new();
    h.update(pw);
    h.update(&o);
    h.update((-4i32).to_le_bytes());
    h.update(file_id);
    let key = &h.finalize()[..5];
    let u = rc4(key, &PAD);
    (o, u)
}

/// Renders a page at `scale` and returns (width, height, RGB bytes).
pub fn render_rgb(doc: feuillet_core::DocId, page: u32, scale: f32) -> (u32, u32, Vec<u8>) {
    // The current revision, so images from before an edit are never reused.
    let rev = engine().doc_state(doc).expect("document is open").rev;
    let req = feuillet_core::RenderRequest {
        doc,
        page,
        rev,
        scale,
        tile: None,
        preview: false,
        colors: Default::default(),
    };
    let tile = engine().render(&req).expect("page renders");
    let decoder = png::Decoder::new(std::io::Cursor::new(tile.png.as_slice()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

/// Counts the pixels in a PDF-space rectangle of an unrotated page rendered
/// at scale 1 that match `pred`.
pub fn count_in(img: &(u32, u32, Vec<u8>), rect: feuillet_core::Rect, pred: impl Fn(&[u8]) -> bool) -> usize {
    let (w, h, rgb) = img;
    let x0 = rect.left.max(0.0) as u32;
    let x1 = (rect.right.ceil() as u32).min(*w);
    let y0 = (*h as f32 - rect.top).max(0.0) as u32;
    let y1 = ((*h as f32 - rect.bottom).ceil() as u32).min(*h);
    let mut n = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 3) as usize;
            if pred(&rgb[i..i + 3]) {
                n += 1;
            }
        }
    }
    n
}

/// A pixel that is clearly not white paper.
pub fn inked(p: &[u8]) -> bool {
    p.iter().any(|&c| c < 200)
}

/// A temporary folder for one test, removed on drop.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("feuillet-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Whether `needle` appears anywhere in a PDF file: in its raw bytes or inside
/// any stream once inflated. For checking that removed content is really gone
/// from the file, not just from the page.
pub fn file_contains(pdf: &[u8], needle: &str) -> bool {
    use std::io::Read;
    let find = |hay: &[u8], n: &[u8]| hay.windows(n.len()).any(|w| w == n);
    // Text can be written as a literal string or as hex.
    let hex: String = needle.bytes().map(|b| format!("{b:02x}")).collect();
    let hex_upper = hex.to_uppercase();
    let utf16: String = needle.encode_utf16().map(|u| format!("{u:04x}")).collect();
    let hit = |hay: &[u8]| {
        let lower = hay.to_ascii_lowercase();
        find(hay, needle.as_bytes())
            || find(&lower, hex.as_bytes())
            || find(hay, hex_upper.as_bytes())
            || find(&lower, utf16.as_bytes())
    };
    if hit(pdf) {
        return true;
    }
    let mut at = 0;
    while let Some(pos) = pdf[at..].windows(6).position(|w| w == b"stream") {
        let mut start = at + pos + 6;
        if pdf.get(start) == Some(&b'\r') {
            start += 1;
        }
        if pdf.get(start) == Some(&b'\n') {
            start += 1;
        }
        let end = pdf[start..].windows(9).position(|w| w == b"endstream").map_or(pdf.len(), |p| start + p);
        let mut out = Vec::new();
        // A partly readable stream still counts: check what came out.
        let _ = flate2::read::ZlibDecoder::new(&pdf[start..end]).read_to_end(&mut out);
        if hit(&out) {
            return true;
        }
        // Past "endstream", which itself contains "stream".
        at = (end + 9).max(start);
    }
    false
}
