//! Picks a font for new text.
//!
//! Text that WinAnsi can encode uses Helvetica, one of the 14 standard fonts
//! every reader has, so nothing is embedded. Anything else (Greek, Cyrillic,
//! CJK, emoji…) uses an installed system font that has every character,
//! embedded in the PDF. Only TrueType-outline fonts qualify, because PDFium
//! embeds fonts as FontFile2; a face inside a collection (.ttc) is cut out
//! into a standalone font first.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::error::{Error, Result};

pub(crate) const STANDARD_FONT: &str = "Helvetica";

/// Families tried first, best looking first, when several fonts qualify.
const PREFERRED: &[&str] = &[
    "Helvetica Neue",
    "Arial",
    "Segoe UI",
    "Noto Sans",
    "DejaVu Sans",
    "Liberation Sans",
    "PingFang SC",
    "Hiragino Sans",
    "Microsoft YaHei",
    "Devanagari Sangam MN",
    "Noto Sans Devanagari",
    "Nirmala UI",
    "Thonburi",
    "Noto Sans Thai",
    "Leelawadee UI",
    "Yu Gothic",
    "Malgun Gothic",
    "Apple SD Gothic Neo",
    "Arial Unicode MS",
    "Droid Sans Fallback",
];

#[derive(Debug, Clone)]
pub(crate) enum FontChoice {
    /// The standard Helvetica.
    Standard,
    /// A TrueType font to embed, with what shaped text needs (see `shape`).
    System { family: String, data: Arc<Vec<u8>>, shaping: Option<Arc<Shaping>> },
}

/// For text that is shaped: the whole font, which `rustybuzz` shapes with,
/// and the number each of its glyphs has in the embedded subset.
#[derive(Debug)]
pub(crate) struct Shaping {
    pub full: Arc<Vec<u8>>,
    pub glyphs: std::collections::BTreeMap<u16, u16>,
}

impl Shaping {
    /// The subset's glyph numbers for one line, in display order, or `None`
    /// when a glyph didn't make it into the subset.
    pub(crate) fn codes(&self, line: &str) -> Option<Vec<u32>> {
        crate::shape::line_glyphs(&self.full, line)?
            .into_iter()
            .map(|g| self.glyphs.get(&g).map(|&n| n as u32))
            .collect()
    }
}

/// Whether `c` is in WinAnsiEncoding, which the standard fonts use.
pub(crate) fn win_ansi(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\t' | ' '..='~' | '\u{a0}'..='\u{ff}')
        || "€‚ƒ„…†‡ˆ‰Š‹ŒŽ‘’“”•–—˜™š›œžŸ".contains(c)
}

/// The font to write `text` with. A system font comes cut down to the
/// characters of `text` (see `subset`), so only what is drawn is embedded.
pub(crate) fn pick(text: &str) -> Result<FontChoice> {
    match pick_full(text)? {
        FontChoice::System { family, data, .. } => {
            // Spaces are kept even though no font is chosen for them.
            let chars = text.chars().filter(|c| !c.is_control()).chain([' ']);
            let shaped =
                if crate::shape::needs_shaping(text) { crate::shape::all_glyphs(&data, text) } else { None };
            let (small, glyphs) =
                match crate::subset::subset_with(&data, chars, shaped.as_deref().unwrap_or(&[])) {
                    Some((small, glyphs)) => (Arc::new(small), glyphs),
                    // Unusual layout: embed it whole, glyphs keeping their numbers.
                    None => (Arc::clone(&data), shaped.iter().flatten().map(|&g| (g, g)).collect()),
                };
            let shaping = shaped.map(|_| Arc::new(Shaping { full: data, glyphs }));
            Ok(FontChoice::System { family, data: small, shaping })
        }
        standard => Ok(standard),
    }
}

/// Like `pick`, with the whole font.
pub(crate) fn pick_full(text: &str) -> Result<FontChoice> {
    if text.chars().all(win_ansi) {
        return Ok(FontChoice::Standard);
    }
    let needed: Vec<char> = {
        let mut v: Vec<char> = text.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let key: String = needed.iter().collect();
    static CHOSEN: OnceLock<Mutex<HashMap<String, Option<FontChoice>>>> = OnceLock::new();
    let cache = CHOSEN.get_or_init(Default::default);
    if let Some(hit) = cache.lock().unwrap().get(&key) {
        return hit.clone().ok_or_else(|| no_font(&needed));
    }
    let found = search(&needed);
    cache.lock().unwrap().insert(key, found.clone());
    found.ok_or_else(|| no_font(&needed))
}

fn no_font(chars: &[char]) -> Error {
    let sample: String = chars.iter().take(8).collect();
    Error::InvalidRequest(format!("no installed font has all of these characters: {sample}"))
}

fn database() -> &'static fontdb::Database {
    static DB: OnceLock<fontdb::Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

fn search(needed: &[char]) -> Option<FontChoice> {
    let db = database();
    // (preference rank, size) for each face that has every character.
    let mut best: Option<((usize, usize), fontdb::ID, String)> = None;
    for face in db.faces() {
        if face.style != fontdb::Style::Normal || face.weight != fontdb::Weight::NORMAL {
            continue;
        }
        let family = face.families.first().map(|(f, _)| f.clone()).unwrap_or_default();
        let rank = PREFERRED.iter().position(|p| p.eq_ignore_ascii_case(&family)).unwrap_or(PREFERRED.len());
        let fits = db
            .with_face_data(face.id, |data, index| {
                let parsed = ttf_parser::Face::parse(data, index).ok()?;
                let truetype = parsed.tables().glyf.is_some();
                let covers = needed.iter().all(|&c| parsed.glyph_index(c).is_some());
                (truetype && covers).then_some(data.len())
            })
            .flatten();
        if let Some(size) = fits {
            let score = (rank, size);
            if best.as_ref().is_none_or(|(s, _, _)| score < *s) {
                best = Some((score, face.id, family));
            }
        }
    }
    let (_, id, family) = best?;
    let data = db.with_face_data(id, standalone)??;
    Some(FontChoice::System { family, data: Arc::new(data), shaping: None })
}

/// The first of `families` installed as a TrueType face in the style asked
/// for, as a font file of its own.
pub(crate) fn installed_truetype(families: &[String], bold: bool, italic: bool) -> Option<Vec<u8>> {
    let db = database();
    for family in families {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: if bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL },
            stretch: fontdb::Stretch::Normal,
            style: if italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
        };
        let Some(id) = db.query(&query) else { continue };
        let data = db
            .with_face_data(id, |data, index| {
                let face = ttf_parser::Face::parse(data, index).ok()?;
                face.tables().glyf.is_some().then(|| standalone(data, index)).flatten()
            })
            .flatten();
        if data.is_some() {
            return data;
        }
    }
    None
}

/// The font file for face `index`: the data itself for a single font, or the
/// face's tables copied into a new file for a collection.
fn standalone(data: &[u8], index: u32) -> Option<Vec<u8>> {
    if !data.starts_with(b"ttcf") {
        return Some(data.to_vec());
    }
    let u32_at = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let u16_at = |at: usize| data.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let count = u32_at(8)?;
    if index >= count {
        return None;
    }
    let dir = u32_at(12 + 4 * index as usize)? as usize;
    let tables = u16_at(dir + 4)? as usize;
    let header_len = 12 + 16 * tables;
    let mut out = data.get(dir..dir + header_len)?.to_vec();
    for t in 0..tables {
        let rec = dir + 12 + 16 * t;
        let offset = u32_at(rec + 8)? as usize;
        let length = u32_at(rec + 12)? as usize;
        let table = data.get(offset..offset.checked_add(length)?)?;
        while out.len() % 4 != 0 {
            out.push(0);
        }
        let new_offset = out.len() as u32;
        out[12 + 16 * t + 8..12 + 16 * t + 12].copy_from_slice(&new_offset.to_be_bytes());
        out.extend_from_slice(table);
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_text_uses_the_standard_font() {
        assert!(matches!(pick("Café – “quoted” €5").unwrap(), FontChoice::Standard));
    }

    #[test]
    fn other_scripts_use_a_system_font_that_has_them() {
        // Skipped quietly on machines without such fonts.
        for text in ["Ελληνικά", "Привет", "日本語"] {
            if let Ok(FontChoice::System { data, family, .. }) = pick(text) {
                let face = ttf_parser::Face::parse(&data, 0).expect("a standalone font");
                for c in text.chars() {
                    assert!(face.glyph_index(c).is_some(), "{family} lacks {c}");
                }
            }
        }
    }
}
