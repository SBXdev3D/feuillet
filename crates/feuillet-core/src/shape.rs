//! Shaping and ordering for scripts PDFium can't write character by
//! character.
//!
//! PDFium turns each character of new text into one glyph, left to right.
//! That is right for Latin, Cyrillic, Greek and CJK, but not for scripts
//! whose letters join or combine (Arabic, Devanagari and other Indic
//! scripts, Thai…), nor for those written right to left (Arabic, Hebrew).
//! For text in those scripts, each line is put in display order with the
//! Unicode bidirectional algorithm, then shaped with `rustybuzz` in the
//! font that will draw it. The glyph numbers it returns are written into
//! the text object as character codes, which for the fonts PDFium embeds
//! (CIDFontType2 with an identity map) are glyph numbers.

use rustybuzz::{Direction, Face, UnicodeBuffer};
use unicode_bidi::{BidiClass, BidiInfo, bidi_class};

/// Whether `text` holds characters that need shaping or right-to-left
/// ordering to come out right.
pub(crate) fn needs_shaping(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(bidi_class(c), BidiClass::R | BidiClass::AL)
            || matches!(c as u32,
                0x0900..=0x0DFF   // Indic scripts
                | 0x0E00..=0x0EFF // Thai, Lao
                | 0x0F00..=0x0FFF // Tibetan
                | 0x1000..=0x109F // Myanmar
                | 0x1780..=0x17FF // Khmer
                | 0xA8E0..=0xA8FF // Devanagari extended
            )
    })
}

/// The glyphs of one line of `text` in `font`, from left to right as they
/// are displayed, or `None` when the font can't be read.
pub(crate) fn line_glyphs(font: &[u8], line: &str) -> Option<Vec<u16>> {
    let face = Face::from_slice(font, 0)?;
    let mut glyphs = Vec::new();
    if line.is_empty() {
        return Some(glyphs);
    }
    let info = BidiInfo::new(line, None);
    for para in &info.paragraphs {
        let (levels, runs) = info.visual_runs(para, para.range.clone());
        for run in runs {
            let rtl = levels[run.start].is_rtl();
            let mut buffer = UnicodeBuffer::new();
            buffer.push_str(&line[run]);
            buffer.set_direction(if rtl { Direction::RightToLeft } else { Direction::LeftToRight });
            buffer.guess_segment_properties();
            let shaped = rustybuzz::shape(&face, &[], buffer);
            // Right-to-left runs come back already in display order.
            glyphs.extend(shaped.glyph_infos().iter().map(|g| g.glyph_id as u16));
        }
    }
    Some(glyphs)
}

/// Every glyph `text` may be drawn with: those of each line and of each word
/// alone, since a paragraph is laid out a line or a word at a time and a
/// letter at the end of a word can take another form.
pub(crate) fn all_glyphs(font: &[u8], text: &str) -> Option<Vec<u16>> {
    let mut all = Vec::new();
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        all.extend(line_glyphs(font, line)?);
        for word in line.split_whitespace() {
            all.extend(line_glyphs(font, word)?);
        }
    }
    all.sort_unstable();
    all.dedup();
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complex_and_right_to_left_scripts_are_shaped() {
        for plain in ["Hello", "Привет", "日本語", "한국어", "Ελληνικά", "Café 5 €"] {
            assert!(!needs_shaping(plain), "{plain}");
        }
        for complex in ["שלום", "مرحبا", "नमस्ते", "สวัสดี", "Total: שלום"]
        {
            assert!(needs_shaping(complex), "{complex}");
        }
    }
}
