//! Editing a paragraph: several lines of text as one block. The lines are
//! found from the run that was clicked; the new text is wrapped to the
//! block's width in the same font, size and colour, at the same line pitch.
//! Full reflow (justification, hyphenation, flowing into other blocks) is out
//! of scope.

use std::collections::HashSet;

use pdfium_render::raw::*;
use serde::Serialize;

use crate::annotate::{check_text, with_raw_page};
use crate::content::{
    self, TextPage, bounds, dedup, fill_color, matrix, object, shown_font_size, state_font_size,
};
use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::ffi::{Color, RawPage, TextObject};
use crate::geometry::Rect;
use crate::history::Edited;

/// The most lines a paragraph is grown to.
const MAX_LINES: usize = 400;

/// A block of lines found around a text run.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Paragraph {
    /// The runs, line by line, left to right: pass them to `edit_paragraph`.
    pub indices: Vec<u32>,
    /// The text, lines joined by spaces; a line ending well short of the
    /// block's right edge ends with a line break.
    pub text: String,
    pub rect: Rect,
    pub lines: u32,
    /// The size a reader sees, in points.
    pub size: f32,
}

/// How many lines a paragraph had and has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LineCount {
    pub before: u32,
    pub after: u32,
}

/// A text run on the page, as far as paragraphs care.
#[derive(Clone)]
struct Run {
    index: u32,
    text: String,
    font: FPDF_FONT,
    size: f32,
    color: Color,
    m: FS_MATRIX,
    rect: Rect,
}

impl Run {
    fn baseline(&self) -> f32 {
        self.m.f
    }

    fn same_style(&self, other: &Run) -> bool {
        self.font == other.font
            && (self.size - other.size).abs() < 0.05 * self.size
            && self.color == other.color
    }
}

fn runs(raw: &RawPage<'_>) -> Vec<Run> {
    let tp = TextPage::load(raw);
    let n = unsafe { raw.b.FPDFPage_CountObjects(raw.page) }.max(0);
    let mut out = Vec::new();
    for i in 0..n {
        let obj = unsafe { raw.b.FPDFPage_GetObject(raw.page, i) };
        if obj.is_null() || unsafe { raw.b.FPDFPageObj_GetType(obj) } as u32 != FPDF_PAGEOBJ_TEXT {
            continue;
        }
        let m = matrix(raw, obj);
        // Straight text only.
        if m.b.abs() > 1e-3 || m.c.abs() > 1e-3 || m.a <= 0.0 || m.d <= 0.0 {
            continue;
        }
        let text = tp.text_of(obj);
        let Some(rect) = bounds(raw, obj) else { continue };
        if text.trim().is_empty() {
            continue;
        }
        out.push(Run {
            index: i as u32,
            text,
            font: unsafe { raw.b.FPDFTextObj_GetFont(obj) },
            size: shown_font_size(raw, obj),
            color: fill_color(raw, obj),
            m,
            rect,
        });
    }
    out
}

/// The runs on `seed`'s line: same baseline and style, close together.
fn line_of(all: &[Run], seed: &Run, used: &HashSet<u32>) -> Vec<Run> {
    let mut same: Vec<&Run> = all
        .iter()
        .filter(|r| {
            !used.contains(&r.index)
                && r.same_style(seed)
                && (r.baseline() - seed.baseline()).abs() < 0.25 * seed.size
        })
        .collect();
    same.sort_by(|a, b| a.rect.left.total_cmp(&b.rect.left));
    let at = same.iter().position(|r| r.index == seed.index).unwrap_or(0);
    let gap = 1.2 * seed.size;
    let mut start = at;
    while start > 0 && same[start].rect.left - same[start - 1].rect.right < gap {
        start -= 1;
    }
    let mut end = at;
    while end + 1 < same.len() && same[end + 1].rect.left - same[end].rect.right < gap {
        end += 1;
    }
    same[start..=end].iter().map(|r| (*r).clone()).collect()
}

fn span(line: &[Run]) -> (f32, f32) {
    let left = line.iter().map(|r| r.rect.left).fold(f32::MAX, f32::min);
    let right = line.iter().map(|r| r.rect.right).fold(f32::MIN, f32::max);
    (left, right)
}

/// The line next to `from` going down (`dir` < 0) or up, at `pitch` if known.
fn next_line(
    all: &[Run],
    from: &[Run],
    dir: f32,
    pitch: Option<f32>,
    used: &HashSet<u32>,
) -> Option<Vec<Run>> {
    let seed = &from[0];
    let (left, right) = span(from);
    let slack = 2.0 * seed.size;
    let best = all
        .iter()
        .filter(|r| !used.contains(&r.index) && r.same_style(seed))
        .filter(|r| r.rect.right > left - slack && r.rect.left < right + slack)
        .filter_map(|r| {
            let d = (r.baseline() - seed.baseline()) * dir;
            let fits = match pitch {
                Some(p) => (d - p).abs() < 0.15 * p,
                None => d > 0.8 * seed.size && d < 2.2 * seed.size,
            };
            fits.then_some((d, r))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.rect.left.total_cmp(&b.1.rect.left)))?;
    let line = line_of(all, best.1, used);
    // Lines of a block start near the same left edge (the first may be
    // indented, the last may be short).
    let (l, _) = span(&line);
    ((l - left).abs() < 3.0 * seed.size).then_some(line)
}

fn line_text(line: &[Run]) -> String {
    let mut out = String::new();
    for (i, r) in line.iter().enumerate() {
        let t = r.text.trim_end_matches(['\r', '\n']);
        if i > 0 {
            let gap = r.rect.left - line[i - 1].rect.right;
            if gap > 0.15 * r.size && !out.ends_with(' ') && !t.starts_with(' ') {
                out.push(' ');
            }
        }
        out.push_str(t);
    }
    out.trim().to_string()
}

fn find(raw: &RawPage<'_>, index: u32) -> Result<(Vec<Vec<Run>>, f32)> {
    let all = runs(raw);
    let seed = all
        .iter()
        .find(|r| r.index == index)
        .ok_or_else(|| Error::InvalidRequest(format!("object {index} is not straight text")))?
        .clone();
    let mut used = HashSet::new();
    let first = line_of(&all, &seed, &used);
    used.extend(first.iter().map(|r| r.index));
    let mut lines = vec![first];
    let mut pitch = None;
    for dir in [-1.0f32, 1.0] {
        loop {
            if lines.len() >= MAX_LINES {
                break;
            }
            let from = if dir < 0.0 { lines.last().unwrap() } else { &lines[0] };
            let Some(line) = next_line(&all, from, dir, pitch, &used) else { break };
            let d = (line[0].baseline() - from[0].baseline()).abs();
            pitch.get_or_insert(d);
            used.extend(line.iter().map(|r| r.index));
            if dir < 0.0 {
                lines.push(line);
            } else {
                lines.insert(0, line);
            }
        }
    }
    let size = seed.size;
    Ok((lines, pitch.unwrap_or(1.2 * size)))
}

impl Engine {
    /// The paragraph around text run `index`: the lines above and below in
    /// the same font, size and colour, evenly spaced and starting at about
    /// the same left edge.
    pub fn paragraph_at(&self, doc: DocId, page: u32, index: u32) -> Result<Paragraph> {
        self.call(move |ws| {
            let d = ws.doc_mut(doc)?;
            with_raw_page(d, page, |_, raw| {
                let (lines, _) = find(&raw, index)?;
                let right = lines.iter().map(|l| span(l).1).fold(f32::MIN, f32::max);
                let left = lines.iter().map(|l| span(l).0).fold(f32::MAX, f32::min);
                let width = right - left;
                let mut text = String::new();
                for (i, line) in lines.iter().enumerate() {
                    let t = line_text(line);
                    if i > 0 {
                        // A short line before this one ended a paragraph.
                        let (_, prev_right) = span(&lines[i - 1]);
                        if prev_right < left + 0.7 * width {
                            text.push('\n');
                        } else if text.ends_with('-') && t.starts_with(char::is_lowercase) {
                            text.pop(); // a word split at the line end
                        } else {
                            text.push(' ');
                        }
                    }
                    text.push_str(&t);
                }
                let rects = lines.iter().flatten().map(|r| r.rect);
                let rect = rects.reduce(|a, b| Rect {
                    left: a.left.min(b.left),
                    bottom: a.bottom.min(b.bottom),
                    right: a.right.max(b.right),
                    top: a.top.max(b.top),
                });
                Ok(Paragraph {
                    indices: lines.iter().flatten().map(|r| r.index).collect(),
                    text,
                    rect: rect.unwrap_or_default(),
                    lines: lines.len() as u32,
                    size: lines[0][0].size,
                })
            })
        })
    }

    /// Replaces the runs `indices` (from [`Engine::paragraph_at`]) with
    /// `text`, wrapped to the block's width. Line breaks in `text` are kept.
    /// With `replace_font`, the block is redrawn in a system font, as for
    /// [`Engine::edit_text`].
    pub fn edit_paragraph(
        &self,
        doc: DocId,
        page: u32,
        indices: Vec<u32>,
        text: String,
        replace_font: bool,
    ) -> Result<Edited<LineCount>> {
        if indices.is_empty() {
            return Err(Error::InvalidRequest("no text to change".into()));
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        for part in text.split('\n') {
            check_text(part)?;
        }
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            ws.edit(doc, move |d| {
                let count = content::change_page(d, pdfium, page, |_, raw| {
                    write(raw, &indices, &text, replace_font)
                })?;
                Ok((count, Some(vec![page])))
            })
        })
    }
}

fn write(raw: &RawPage<'_>, indices: &[u32], text: &str, replace_font: bool) -> Result<LineCount> {
    let mut runs = Vec::with_capacity(indices.len());
    for &i in indices {
        let obj = object(raw, i)?;
        if unsafe { raw.b.FPDFPageObj_GetType(obj) } as u32 != FPDF_PAGEOBJ_TEXT {
            return Err(Error::InvalidRequest(format!("object {i} is not text")));
        }
        runs.push((obj, matrix(raw, obj), bounds(raw, obj).unwrap_or_default()));
    }
    // Lines, top to bottom, by baseline.
    let first = runs[0].0;
    let size = shown_font_size(raw, first);
    let mut baselines: Vec<(f32, f32)> = Vec::new(); // (baseline, start x)
    let mut sorted = runs.clone();
    sorted.sort_by(|a, b| b.1.f.total_cmp(&a.1.f).then(a.1.e.total_cmp(&b.1.e)));
    for (_, m, _) in &sorted {
        match baselines.last() {
            Some((y, _)) if (y - m.f).abs() < 0.25 * size => {}
            _ => baselines.push((m.f, m.e)),
        }
    }
    let pitch = match baselines.len() {
        0 | 1 => 1.2 * size,
        n => (baselines[0].0 - baselines[n - 1].0) / (n - 1) as f32,
    };
    let first_start = baselines[0].1;
    let start = baselines.get(1).map_or(first_start, |b| b.1);
    let right = runs.iter().map(|r| r.2.right).fold(f32::MIN, f32::max) + 0.5;
    let top = baselines[0].0;

    let m0 = matrix(raw, first);
    let state_size = state_font_size(raw, first);
    let color = fill_color(raw, first);
    let own_font = unsafe { raw.b.FPDFTextObj_GetFont(first) };
    let system = if replace_font { Some(raw.font(&crate::fonts::pick(text)?)?) } else { None };
    if system.is_none() {
        let missing: String = text
            .chars()
            .filter(|c| !c.is_whitespace())
            .filter(|&c| unsafe { raw.b.FPDFFont_GetGlyphPath(own_font, c as u32, 12.0) }.is_null())
            .collect();
        if !missing.is_empty() {
            return Err(Error::MissingGlyphs { chars: dedup(&missing) });
        }
    }
    let make = |s: &str| -> Result<TextObject<'_>> {
        match &system {
            Some(font) => raw.new_text_in(font, state_size, s, color),
            None => raw.text_with_handle(own_font, state_size, s, color),
        }
    };
    let width_of = |s: &str| -> Result<f32> {
        let t = make(s)?;
        let m = FS_MATRIX { e: 0.0, f: 0.0, ..m0 };
        unsafe { raw.b.FPDFPageObj_SetMatrix(t.raw(), &m) };
        Ok(bounds(raw, t.raw()).map_or(0.0, |r| r.right))
    };

    // Wrap: each part of `text` starts a line at the first line's indent.
    let mut lines: Vec<(String, f32)> = Vec::new(); // (text, start x)
    for part in text.split('\n') {
        let mut at = first_start;
        let mut cur = String::new();
        for word in part.split_whitespace() {
            let candidate = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if cur.is_empty() || at + width_of(&candidate)? <= right {
                cur = candidate;
            } else {
                lines.push((std::mem::take(&mut cur), at));
                at = start;
                cur = word.to_string();
            }
        }
        lines.push((cur, at));
    }
    while lines.last().is_some_and(|l| l.0.is_empty()) && lines.len() > 1 {
        lines.pop();
    }

    // Lines go into the runs that were there, in reading order, so they keep
    // their place in the page and their colours; extra lines are added after
    // the last, and runs left over are removed.
    let reuse: Vec<FPDF_PAGEOBJECT> =
        if system.is_some() { Vec::new() } else { sorted.iter().map(|r| r.0).collect() };
    let mut placed: Vec<FPDF_PAGEOBJECT> = Vec::new();
    let mut insert_at = index_of(raw, sorted.last().map_or(first, |r| r.0)).map_or(0, |i| i + 1);
    if system.is_some() {
        insert_at = index_of(raw, first).unwrap_or(0);
    }
    for (n, (line, x)) in lines.iter().enumerate() {
        let m = FS_MATRIX { e: *x, f: top - pitch * n as f32, ..m0 };
        if line.is_empty() {
            continue;
        }
        match reuse.get(placed.len()) {
            Some(&obj) => {
                let w = crate::ffi::wide(line);
                if unsafe { raw.b.FPDFText_SetText(obj, w.as_ptr()) } == 0 {
                    return Err(Error::Pdfium("could not set the text".into()));
                }
                unsafe { raw.b.FPDFPageObj_SetMatrix(obj, &m) };
                placed.push(obj);
            }
            None => {
                let t = make(line)?;
                unsafe { raw.b.FPDFPageObj_SetMatrix(t.raw(), &m) };
                let h = t.raw();
                raw.insert(t, Some(insert_at))?;
                insert_at += 1;
                placed.push(h);
            }
        }
    }
    for &(obj, _, _) in &sorted {
        if !placed.contains(&obj) {
            content::remove(raw, obj)?;
        }
    }
    // Fonts without a way back from Unicode drop characters silently.
    let tp = TextPage::load(raw);
    let squash = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let back: String = placed.iter().map(|&o| tp.text_of(o)).collect();
    if squash(&back) != squash(text) {
        let lost: String = text.chars().filter(|&c| !c.is_whitespace() && !back.contains(c)).collect();
        return Err(Error::MissingGlyphs { chars: dedup(if lost.is_empty() { text } else { &lost }) });
    }
    Ok(LineCount { before: baselines.len() as u32, after: lines.len() as u32 })
}

fn index_of(raw: &RawPage<'_>, obj: FPDF_PAGEOBJECT) -> Option<usize> {
    let n = unsafe { raw.b.FPDFPage_CountObjects(raw.page) }.max(0);
    (0..n).find(|&i| unsafe { raw.b.FPDFPage_GetObject(raw.page, i) } == obj).map(|i| i as usize)
}
