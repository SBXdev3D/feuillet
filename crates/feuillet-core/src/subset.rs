//! Cuts a TrueType font down to the characters a piece of text uses.
//!
//! PDFium embeds whatever font data it is given, and writes a width and a
//! Unicode mapping for every character the font maps. A system font for CJK
//! text can be 10–20 MB, so before loading it, Feuillet keeps only the glyphs
//! the text needs (and the parts of composite glyphs), numbers them anew, and
//! rebuilds `cmap`, `loca`, `glyf` and `hmtx` to match. Tables that refer to
//! glyphs by number but are not needed to draw them (layout, kerning,
//! vertical metrics, bitmaps) are dropped.
//!
//! Text that has been shaped (see `shape`) can also need glyphs no character
//! maps to, such as a joined Arabic letter or a Devanagari conjunct. These are
//! kept too, and mapped to private-use characters (U+F0000 on) so that PDFium,
//! which lists a width only for the glyphs the font maps, measures them.
//!
//! A character the subset lacks is then missing as far as PDFium is concerned,
//! so a later edit that needs it asks for a replacement font, as with any
//! other font that lacks a character.

use std::collections::BTreeMap;

/// Tables copied as they are. The others are rebuilt or left out.
const KEPT: &[&[u8; 4]] = &[b"head", b"hhea", b"maxp", b"OS/2", b"name", b"cvt ", b"fpgm", b"prep", b"gasp"];

/// A font with only the glyphs for `chars` (and `.notdef`), or `None` when the
/// font cannot be read as a TrueType font. Characters the font lacks are
/// skipped.
pub(crate) fn subset(font: &[u8], chars: impl IntoIterator<Item = char>) -> Option<Vec<u8>> {
    subset_with(font, chars, &[]).map(|(data, _)| data)
}

/// Like `subset`, also keeping the glyphs `extra` (numbers in `font`).
/// Returns the font and each kept glyph's new number by its old one.
pub(crate) fn subset_with(
    font: &[u8],
    chars: impl IntoIterator<Item = char>,
    extra: &[u16],
) -> Option<(Vec<u8>, BTreeMap<u16, u16>)> {
    let face = ttf_parser::Face::parse(font, 0).ok()?;
    let tables = Tables::read(font)?;
    let head = tables.get(b"head")?;
    let maxp = tables.get(b"maxp")?;
    let hhea = tables.get(b"hhea")?;
    let hmtx = tables.get(b"hmtx")?;
    let loca = tables.get(b"loca")?;
    let glyf = tables.get(b"glyf")?;
    let long_loca = i16_at(head, 50)? != 0;
    let num_glyphs = u16_at(maxp, 4)?;
    let num_metrics = u16_at(hhea, 34)?;

    let glyph = |gid: u16| -> Option<&[u8]> {
        let at = |i: u16| -> Option<usize> {
            if long_loca {
                u32_at(loca, 4 * i as usize).map(|v| v as usize)
            } else {
                u16_at(loca, 2 * i as usize).map(|v| 2 * v as usize)
            }
        };
        if gid >= num_glyphs {
            return None;
        }
        glyf.get(at(gid)?..at(gid + 1)?)
    };

    // Characters mapped to old glyph numbers, then every glyph they need.
    let mut mapped: BTreeMap<char, u16> = BTreeMap::new();
    for c in chars {
        if let Some(g) = face.glyph_index(c) {
            mapped.insert(c, g.0);
        }
    }
    let mut old: Vec<u16> = vec![0];
    old.extend(mapped.values().copied());
    old.extend(extra.iter().copied().filter(|&g| g != 0 && g < num_glyphs));
    let mut i = 0;
    while i < old.len() {
        for part in components(glyph(old[i])?)? {
            if part >= num_glyphs {
                return None;
            }
            if !old.contains(&part) {
                old.push(part);
            }
        }
        i += 1;
    }
    old[1..].sort_unstable();
    old.dedup();
    let new_of: BTreeMap<u16, u16> = old.iter().enumerate().map(|(n, &g)| (g, n as u16)).collect();

    // glyf and loca (long offsets), with component numbers rewritten.
    let mut new_glyf = Vec::new();
    let mut new_loca = Vec::with_capacity(4 * (old.len() + 1));
    for &g in &old {
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        let mut data = glyph(g)?.to_vec();
        renumber_components(&mut data, &new_of)?;
        new_glyf.extend_from_slice(&data);
        while new_glyf.len() % 4 != 0 {
            new_glyf.push(0);
        }
    }
    new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());

    // hmtx with a full metric for every glyph.
    let mut new_hmtx = Vec::with_capacity(4 * old.len());
    for &g in &old {
        let m = g.min(num_metrics.checked_sub(1)?);
        let advance = u16_at(hmtx, 4 * m as usize)?;
        let lsb = if g < num_metrics {
            u16_at(hmtx, 4 * g as usize + 2)?
        } else {
            u16_at(hmtx, 4 * num_metrics as usize + 2 * (g - num_metrics) as usize)?
        };
        new_hmtx.extend_from_slice(&advance.to_be_bytes());
        new_hmtx.extend_from_slice(&lsb.to_be_bytes());
    }

    let count = old.len() as u16;
    let mut out_tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for tag in KEPT {
        let Some(data) = tables.get(tag) else { continue };
        let mut data = data.to_vec();
        match *tag {
            b"head" => {
                data.get_mut(8..12)?.copy_from_slice(&[0; 4]); // checksumAdjustment, set below
                data.get_mut(50..52)?.copy_from_slice(&1i16.to_be_bytes());
            }
            b"maxp" => data.get_mut(4..6)?.copy_from_slice(&count.to_be_bytes()),
            b"hhea" => data.get_mut(34..36)?.copy_from_slice(&count.to_be_bytes()),
            _ => {}
        }
        out_tables.push((**tag, data));
    }
    let mut pairs: Vec<(char, u16)> = mapped.iter().map(|(&c, g)| (c, new_of[g])).collect();
    // Glyphs only shaping reaches: under a character the font itself maps to
    // them (as Arabic presentation forms), so copied text stays readable;
    // otherwise under a private-use character.
    let reachable: std::collections::BTreeSet<u16> = pairs.iter().map(|&(_, g)| g).collect();
    let unreached: std::collections::BTreeSet<u16> = new_of
        .iter()
        .filter(|&(_, &new)| new != 0 && !reachable.contains(&new))
        .map(|(&old, _)| old)
        .collect();
    let mut own: BTreeMap<u16, char> = BTreeMap::new();
    if !unreached.is_empty() {
        for table in face.tables().cmap.iter().flat_map(|c| c.subtables).filter(|t| t.is_unicode()) {
            table.codepoints(|cp| {
                if let Some(c) = char::from_u32(cp)
                    && !mapped.contains_key(&c)
                    && let Some(g) = table.glyph_index(cp)
                    && unreached.contains(&g.0)
                {
                    own.entry(g.0).or_insert(c);
                }
            });
        }
    }
    for old_gid in unreached {
        let new = new_of[&old_gid];
        let c = match own.get(&old_gid) {
            Some(&c) => c,
            None => char::from_u32(0xF0000 + new as u32)?,
        };
        pairs.push((c, new));
    }
    pairs.sort_unstable();
    out_tables.push((*b"cmap", cmap(&pairs)));
    out_tables.push((*b"glyf", new_glyf));
    out_tables.push((*b"loca", new_loca));
    out_tables.push((*b"hmtx", new_hmtx));
    out_tables.push((*b"post", post(tables.get(b"post"))));
    Some((write(out_tables), new_of))
}

/// Glyph numbers a composite glyph is made of; empty for a simple glyph.
fn components(data: &[u8]) -> Option<Vec<u16>> {
    let mut out = Vec::new();
    for_each_component(data, |at| {
        out.push(u16_at(data, at)?);
        Some(())
    })?;
    Some(out)
}

fn renumber_components(data: &mut [u8], new_of: &BTreeMap<u16, u16>) -> Option<()> {
    let mut places = Vec::new();
    for_each_component(data, |at| {
        places.push(at);
        Some(())
    })?;
    for at in places {
        let new = *new_of.get(&u16_at(data, at)?)?;
        data.get_mut(at..at + 2)?.copy_from_slice(&new.to_be_bytes());
    }
    Some(())
}

/// Calls `f` with the offset of each component's glyph number.
fn for_each_component(data: &[u8], mut f: impl FnMut(usize) -> Option<()>) -> Option<()> {
    const WORDS: u16 = 0x0001;
    const SCALE: u16 = 0x0008;
    const MORE: u16 = 0x0020;
    const XY_SCALE: u16 = 0x0040;
    const TWO_BY_TWO: u16 = 0x0080;
    if data.is_empty() || i16_at(data, 0)? >= 0 {
        return Some(());
    }
    let mut at = 10;
    loop {
        let flags = u16_at(data, at)?;
        f(at + 2)?;
        at += 4 + if flags & WORDS != 0 { 4 } else { 2 };
        at += if flags & SCALE != 0 {
            2
        } else if flags & XY_SCALE != 0 {
            4
        } else if flags & TWO_BY_TWO != 0 {
            8
        } else {
            0
        };
        if flags & MORE == 0 {
            return Some(());
        }
    }
}

/// A `cmap` with a format 4 subtable (3,1) for the Basic Multilingual Plane
/// and a format 12 subtable (3,10) for every character.
fn cmap(pairs: &[(char, u16)]) -> Vec<u8> {
    // Format 4: one segment per character, then the closing 0xFFFF segment.
    let bmp: Vec<(u16, u16)> =
        pairs.iter().filter(|(c, _)| (*c as u32) < 0xFFFF).map(|&(c, g)| (c as u32 as u16, g)).collect();
    let segs = bmp.len() as u16 + 1;
    let pow = 1u16 << (15 - segs.leading_zeros()); // largest power of two <= segs
    let mut f4 = Vec::new();
    let push16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_be_bytes());
    push16(&mut f4, 4);
    push16(&mut f4, 0); // length, set below
    push16(&mut f4, 0);
    push16(&mut f4, segs * 2);
    push16(&mut f4, pow * 2);
    push16(&mut f4, pow.trailing_zeros() as u16);
    push16(&mut f4, segs * 2 - pow * 2);
    for &(c, _) in &bmp {
        push16(&mut f4, c);
    }
    push16(&mut f4, 0xFFFF);
    push16(&mut f4, 0); // reservedPad
    for &(c, _) in &bmp {
        push16(&mut f4, c);
    }
    push16(&mut f4, 0xFFFF);
    for &(c, g) in &bmp {
        push16(&mut f4, g.wrapping_sub(c));
    }
    push16(&mut f4, 1);
    for _ in 0..segs {
        push16(&mut f4, 0); // idRangeOffset
    }
    let len = f4.len() as u16;
    f4[2..4].copy_from_slice(&len.to_be_bytes());

    // Format 12: one group per character.
    let mut f12 = Vec::new();
    f12.extend_from_slice(&12u16.to_be_bytes());
    f12.extend_from_slice(&0u16.to_be_bytes());
    f12.extend_from_slice(&(16 + 12 * pairs.len() as u32).to_be_bytes());
    f12.extend_from_slice(&0u32.to_be_bytes());
    f12.extend_from_slice(&(pairs.len() as u32).to_be_bytes());
    for &(c, g) in pairs {
        for v in [c as u32, c as u32, g as u32] {
            f12.extend_from_slice(&v.to_be_bytes());
        }
    }

    let mut out = Vec::new();
    for v in [0u16, 2, 3, 1] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.extend_from_slice(&(4u32 + 8 * 2).to_be_bytes());
    out.extend_from_slice(&3u16.to_be_bytes());
    out.extend_from_slice(&10u16.to_be_bytes());
    out.extend_from_slice(&(4u32 + 8 * 2 + f4.len() as u32).to_be_bytes());
    out.extend_from_slice(&f4);
    out.extend_from_slice(&f12);
    out
}

/// A `post` table without glyph names (format 3), keeping the original's
/// italic angle, underline and fixed-pitch values.
fn post(original: Option<&[u8]>) -> Vec<u8> {
    let mut out = original.and_then(|p| p.get(..32)).map(<[u8]>::to_vec).unwrap_or_else(|| vec![0; 32]);
    out[0..4].copy_from_slice(&0x0003_0000u32.to_be_bytes());
    out
}

/// Writes a font file: table directory, tables aligned to 4 bytes, checksums.
fn write(mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    tables.sort_by_key(|(tag, _)| *tag);
    let n = tables.len() as u16;
    let pow = 1u16 << (15 - n.leading_zeros());
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    for v in [n, pow * 16, pow.trailing_zeros() as u16, n * 16 - pow * 16] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut offset = 12 + 16 * tables.len();
    let mut head_at = None;
    for (tag, data) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(data).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        if tag == b"head" {
            head_at = Some(offset);
        }
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        out.extend_from_slice(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    if let Some(at) = head_at {
        let adjust = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        out[at + 8..at + 12].copy_from_slice(&adjust.to_be_bytes());
    }
    out
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, c| {
        let mut word = [0u8; 4];
        word[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// The table directory of a single font.
struct Tables<'a>(Vec<([u8; 4], &'a [u8])>);

impl<'a> Tables<'a> {
    fn read(font: &'a [u8]) -> Option<Tables<'a>> {
        let n = u16_at(font, 4)? as usize;
        let mut out = Vec::with_capacity(n);
        for t in 0..n {
            let rec = 12 + 16 * t;
            let tag: [u8; 4] = font.get(rec..rec + 4)?.try_into().ok()?;
            let offset = u32_at(font, rec + 8)? as usize;
            let len = u32_at(font, rec + 12)? as usize;
            out.push((tag, font.get(offset..offset.checked_add(len)?)?));
        }
        Some(Tables(out))
    }

    fn get(&self, tag: &[u8; 4]) -> Option<&'a [u8]> {
        self.0.iter().find(|(t, _)| t == tag).map(|(_, d)| *d)
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    u16_at(data, at).map(|v| v as i16)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::{FontChoice, pick_full};

    /// Every character maps to a glyph with the same outline and advance as
    /// in the full font, and the subset is far smaller.
    #[test]
    fn subset_keeps_the_glyphs_it_needs() {
        for text in ["Ελληνικά", "Привет мир", "日本語のテキスト", "한국어"] {
            let Ok(FontChoice::System { data: full, family, .. }) = pick_full(text) else { continue };
            let small = subset(&full, text.chars()).expect("subset");
            let (a, b) =
                (ttf_parser::Face::parse(&full, 0).unwrap(), ttf_parser::Face::parse(&small, 0).unwrap());
            assert!(
                small.len() * 4 < full.len() || full.len() < 100_000,
                "{family}: {} of {}",
                small.len(),
                full.len()
            );
            assert!(
                b.glyph_index('Z').is_none() || text.contains('Z'),
                "{family}: unused characters dropped"
            );
            for c in text.chars() {
                let (ga, gb) = (a.glyph_index(c).unwrap(), b.glyph_index(c).expect("mapped"));
                assert_eq!(a.glyph_hor_advance(ga), b.glyph_hor_advance(gb), "{family} {c}");
                assert_eq!(outline(&a, ga), outline(&b, gb), "{family} {c}");
            }
        }
    }

    fn outline(face: &ttf_parser::Face<'_>, g: ttf_parser::GlyphId) -> String {
        struct Pen(String);
        impl ttf_parser::OutlineBuilder for Pen {
            fn move_to(&mut self, x: f32, y: f32) {
                self.0 += &format!("M{x},{y}");
            }
            fn line_to(&mut self, x: f32, y: f32) {
                self.0 += &format!("L{x},{y}");
            }
            fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
                self.0 += &format!("Q{a},{b},{x},{y}");
            }
            fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
                self.0 += &format!("C{a},{b},{c},{d},{x},{y}");
            }
            fn close(&mut self) {
                self.0 += "Z";
            }
        }
        let mut pen = Pen(String::new());
        face.outline_glyph(g, &mut pen);
        pen.0
    }
}
