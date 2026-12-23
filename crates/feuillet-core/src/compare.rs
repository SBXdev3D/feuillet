//! Comparing two documents: what text was deleted, inserted or replaced, and
//! where pages look different.
//!
//! The text of each document is read as one sequence of words, with each
//! word's place, so the comparison follows text that moves to another page.
//! Pages are then paired by the words they share (falling back to their order
//! for pages without text), each pair is drawn at a small size, and the areas
//! whose pixels differ, other than those a text change already explains, are
//! reported as visual changes. Pages left without a partner were added or
//! removed. All places are in view space: points from the top left of the
//! page as shown.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use pdfium_render::prelude::{PdfColor, PdfRenderConfig};
use serde::Serialize;
use similar::{Algorithm, DiffOp};

use crate::annotate::with_raw_page;
use crate::content::TextPage;
use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::geometry::{PageGeometry, ViewRect};

/// Pages read or drawn per engine job, so the viewer stays responsive.
const PAGES_PER_JOB: u32 = 8;
/// Pages are drawn at this many pixels per point to find visual changes.
const VISUAL_SCALE: f32 = 0.75;
/// The word diff falls back to coarser results after this long.
const DIFF_DEADLINE: Duration = Duration::from_secs(8);
/// A change's text is cut to this many characters.
const MAX_TEXT: usize = 240;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    /// Text only in the new document.
    Inserted,
    /// Text only in the old document.
    Deleted,
    /// Text in the old document replaced by other text in the new one.
    Replaced,
    /// The pages look different here, but their text is the same.
    Visual,
    /// A page only in the new document.
    PageAdded,
    /// A page only in the old document.
    PageRemoved,
}

/// An area on a page, in view space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PageArea {
    pub page: u32,
    pub rect: ViewRect,
}

/// One document's part in a change.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangeSide {
    /// The page the change starts on.
    pub page: u32,
    /// The words concerned, for text changes.
    pub text: String,
    pub areas: Vec<PageArea>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    pub kind: ChangeKind,
    pub old: Option<ChangeSide>,
    pub new: Option<ChangeSide>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub old_pages: u32,
    pub new_pages: u32,
    /// For each old page, the new page it was compared with.
    pub pairs: Vec<(u32, u32)>,
    pub changes: Vec<Change>,
    /// The texts were too different to compare word by word everywhere;
    /// some changes cover more than what changed.
    pub coarse: bool,
}

/// Progress of a comparison: steps done out of the total.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CompareProgress {
    pub done: u32,
    pub total: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct Word {
    pub(crate) text: String,
    pub(crate) page: u32,
    pub(crate) rect: ViewRect,
}

impl Engine {
    /// Compares `old` with `new`. `progress` is called as pages are read and
    /// drawn; setting `cancel` stops the comparison with `Error::Cancelled`.
    pub fn compare(
        &self,
        old: DocId,
        new: DocId,
        progress: impl Fn(CompareProgress),
        cancel: &AtomicBool,
    ) -> Result<Comparison> {
        let counts = self.call(move |ws| {
            Ok((ws.doc(old)?.pdf.pages().len() as u32, ws.doc(new)?.pdf.pages().len() as u32))
        })?;
        let (old_pages, new_pages) = counts;
        // Reading both, then drawing at most the smaller page count of pairs.
        let total = old_pages + new_pages + old_pages.min(new_pages);
        let mut done = 0;
        let mut step = |n: u32| {
            done += n;
            progress(CompareProgress { done, total });
        };
        let check = || if cancel.load(Ordering::Relaxed) { Err(Error::Cancelled) } else { Ok(()) };

        let mut read = |doc: DocId, count: u32| -> Result<(Vec<Word>, Vec<PageGeometry>)> {
            let mut words = Vec::new();
            let mut geometry = Vec::new();
            let mut start = 0;
            while start < count {
                check()?;
                let end = (start + PAGES_PER_JOB).min(count);
                let chunk = self.call(move |ws| {
                    let d = ws.doc(doc)?;
                    (start..end)
                        .map(|i| {
                            with_raw_page(d, i, |p, raw| {
                                let g = PageGeometry::of(p);
                                Ok((page_words(&raw, i, &g), g))
                            })
                        })
                        .collect::<Result<Vec<_>>>()
                })?;
                for (w, g) in chunk {
                    words.extend(w);
                    geometry.push(g);
                }
                step(end - start);
                start = end;
            }
            Ok((words, geometry))
        };
        let (old_words, old_geometry) = read(old, old_pages)?;
        let (new_words, new_geometry) = read(new, new_pages)?;
        check()?;

        // Text.
        let a: Vec<&str> = old_words.iter().map(|w| w.text.as_str()).collect();
        let b: Vec<&str> = new_words.iter().map(|w| w.text.as_str()).collect();
        let started = Instant::now();
        let ops =
            similar::capture_diff_slices_deadline(Algorithm::Patience, &a, &b, Some(started + DIFF_DEADLINE));
        let coarse = started.elapsed() >= DIFF_DEADLINE;
        let mut changes = Vec::new();
        let mut votes: HashMap<(u32, u32), usize> = HashMap::new();
        for op in merge_ops(&ops) {
            match op {
                Op::Equal { old_index, new_index, len } => {
                    for k in 0..len {
                        *votes
                            .entry((old_words[old_index + k].page, new_words[new_index + k].page))
                            .or_default() += 1;
                    }
                }
                Op::Change { old_index, old_len, new_index, new_len } => {
                    let old = side(&old_words[old_index..old_index + old_len]);
                    let new = side(&new_words[new_index..new_index + new_len]);
                    let kind = match (&old, &new) {
                        (Some(_), Some(_)) => ChangeKind::Replaced,
                        (Some(_), None) => ChangeKind::Deleted,
                        _ => ChangeKind::Inserted,
                    };
                    changes.push(Change { kind, old, new });
                }
            }
        }

        // Pages.
        let pairs = pair_pages(&votes, old_pages, new_pages);
        let paired_new: Vec<bool> = {
            let mut v = vec![false; new_pages as usize];
            for &(_, n) in &pairs {
                v[n as usize] = true;
            }
            v
        };
        let paired_old: Vec<bool> = {
            let mut v = vec![false; old_pages as usize];
            for &(o, _) in &pairs {
                v[o as usize] = true;
            }
            v
        };
        let whole = |g: &PageGeometry| ViewRect { x: 0.0, y: 0.0, width: g.width, height: g.height };
        for (o, &paired) in paired_old.iter().enumerate() {
            if !paired {
                let o = o as u32;
                let area = PageArea { page: o, rect: whole(&old_geometry[o as usize]) };
                changes.push(Change {
                    kind: ChangeKind::PageRemoved,
                    old: Some(ChangeSide { page: o, text: String::new(), areas: vec![area] }),
                    new: None,
                });
            }
        }
        for (n, &paired) in paired_new.iter().enumerate() {
            if !paired {
                let n = n as u32;
                let area = PageArea { page: n, rect: whole(&new_geometry[n as usize]) };
                changes.push(Change {
                    kind: ChangeKind::PageAdded,
                    old: None,
                    new: Some(ChangeSide { page: n, text: String::new(), areas: vec![area] }),
                });
            }
        }

        // Text on an added or removed page is told by that page's change.
        changes.retain_mut(|c| {
            let keep = |s: &mut Option<ChangeSide>, paired: &[bool]| {
                if let Some(side) = s {
                    side.areas.retain(|a| paired[a.page as usize]);
                    match side.areas.first() {
                        Some(a) => side.page = a.page,
                        None => *s = None,
                    }
                }
            };
            if !matches!(c.kind, ChangeKind::Inserted | ChangeKind::Deleted | ChangeKind::Replaced) {
                return true;
            }
            keep(&mut c.old, &paired_old);
            keep(&mut c.new, &paired_new);
            c.kind = match (&c.old, &c.new) {
                (Some(_), Some(_)) => ChangeKind::Replaced,
                (Some(_), None) => ChangeKind::Deleted,
                (None, Some(_)) => ChangeKind::Inserted,
                (None, None) => return false,
            };
            true
        });

        // Looks.
        let mut text_areas: HashMap<(bool, u32), Vec<ViewRect>> = HashMap::new();
        for c in &changes {
            if let Some(s) = &c.old {
                for a in &s.areas {
                    text_areas.entry((false, a.page)).or_default().push(a.rect);
                }
            }
            if let Some(s) = &c.new {
                for a in &s.areas {
                    text_areas.entry((true, a.page)).or_default().push(a.rect);
                }
            }
        }
        for chunk in pairs.chunks(PAGES_PER_JOB as usize / 2) {
            check()?;
            let list: Vec<(u32, u32)> = chunk.to_vec();
            let drawn = self.call(move |ws| {
                list.iter()
                    .map(|&(o, n)| Ok((o, n, draw_gray(ws.doc(old)?, o)?, draw_gray(ws.doc(new)?, n)?)))
                    .collect::<Result<Vec<_>>>()
            })?;
            for (o, n, a, b) in drawn {
                let (og, ng) = (&old_geometry[o as usize], &new_geometry[n as usize]);
                let boxes = if (og.width - ng.width).abs() > 1.0 || (og.height - ng.height).abs() > 1.0 {
                    vec![whole(ng)]
                } else {
                    let explained: Vec<ViewRect> = [(false, o), (true, n)]
                        .iter()
                        .flat_map(|k| text_areas.get(k).cloned().unwrap_or_default())
                        .collect();
                    pixel_changes(&a, &b)
                        .into_iter()
                        .filter(|r| !explained.iter().any(|t| overlaps(&grow(t, 2.0), r)))
                        .collect()
                };
                if !boxes.is_empty() {
                    let areas = |page: u32| boxes.iter().map(|&rect| PageArea { page, rect }).collect();
                    changes.push(Change {
                        kind: ChangeKind::Visual,
                        old: Some(ChangeSide { page: o, text: String::new(), areas: areas(o) }),
                        new: Some(ChangeSide { page: n, text: String::new(), areas: areas(n) }),
                    });
                }
            }
            step(chunk.len() as u32);
        }

        // In reading order of the old document, with new pages placed after
        // the old page before them.
        let old_of_new: BTreeMap<u32, u32> = pairs.iter().map(|&(o, n)| (n, o)).collect();
        let anchor = |n: u32| old_of_new.range(..=n).next_back().map_or(0, |(_, &o)| o);
        let key = |c: &Change| -> (u32, u32, f32) {
            match (&c.old, &c.new) {
                (Some(s), _) => (s.page, 0, s.areas.first().map_or(0.0, |a| a.rect.y)),
                (None, Some(s)) => {
                    let o = anchor(s.page);
                    let after = u32::from(!old_of_new.contains_key(&s.page));
                    (o, after, s.areas.first().map_or(0.0, |a| a.rect.y))
                }
                _ => (0, 0, 0.0),
            }
        };
        changes.sort_by(|x, y| key(x).partial_cmp(&key(y)).unwrap_or(std::cmp::Ordering::Equal));
        Ok(Comparison { old_pages, new_pages, pairs, changes, coarse })
    }
}

/// The words on one page, with their places in view space.
pub(crate) fn page_words(raw: &crate::ffi::RawPage<'_>, page: u32, g: &PageGeometry) -> Vec<Word> {
    let b = raw.b;
    let tp = TextPage::load(raw);
    if tp.h.is_null() {
        return Vec::new();
    }
    let n = unsafe { b.FPDFText_CountChars(tp.h) }.max(0);
    let mut out: Vec<Word> = Vec::new();
    let mut text = String::new();
    // Letters are grouped in unrotated page space, where lines run left to
    // right (x right, y down), and the word is turned into view space at the
    // end, so words on turned pages hold together.
    let mut rect: Option<ViewRect> = None;
    let flush = |text: &mut String, rect: &mut Option<ViewRect>, out: &mut Vec<Word>| {
        if !text.is_empty()
            && let Some(r) = rect.take()
        {
            let rect = to_view(g, r.x, -(r.y + r.height), r.x + r.width, -r.y);
            out.push(Word { text: std::mem::take(text), page, rect });
        }
        text.clear();
        *rect = None;
    };
    for i in 0..n {
        let c = char::from_u32(unsafe { b.FPDFText_GetUnicode(tp.h, i) }).unwrap_or('\u{fffd}');
        if c.is_whitespace() || c == '\0' || c == '\u{2}' {
            flush(&mut text, &mut rect, &mut out);
            continue;
        }
        let (mut l, mut r, mut bo, mut t) = (0.0, 0.0, 0.0, 0.0);
        if unsafe { b.FPDFText_GetCharBox(tp.h, i, &mut l, &mut r, &mut bo, &mut t) } == 0 {
            continue;
        }
        let v = ViewRect { x: l as f32, y: -(t as f32), width: (r - l) as f32, height: (t - bo) as f32 };
        // A word continues only next to its last character, on the same
        // line (punctuation sits higher or lower than letters).
        if let Some(w) = &rect
            && !continues(w, &v)
        {
            flush(&mut text, &mut rect, &mut out);
        }
        text.push(c);
        rect = Some(match rect {
            Some(w) => union(&w, &v),
            None => v,
        });
    }
    flush(&mut text, &mut rect, &mut out);
    out
}

fn to_view(g: &PageGeometry, l: f32, b: f32, r: f32, t: f32) -> ViewRect {
    let (x0, y0) = g.to_view(l, t);
    let (x1, y1) = g.to_view(r, b);
    ViewRect { x: x0.min(x1), y: y0.min(y1), width: (x1 - x0).abs(), height: (y1 - y0).abs() }
}

fn union(a: &ViewRect, b: &ViewRect) -> ViewRect {
    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
    let (x1, y1) = ((a.x + a.width).max(b.x + b.width), (a.y + a.height).max(b.y + b.height));
    ViewRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }
}

fn overlaps(a: &ViewRect, b: &ViewRect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

fn grow(r: &ViewRect, by: f32) -> ViewRect {
    ViewRect { x: r.x - by, y: r.y - by, width: r.width + 2.0 * by, height: r.height + 2.0 * by }
}

/// Whether two boxes sit on the same line: they overlap vertically by at
/// least half the smaller height, and are no further apart than a few
/// characters.
fn same_line(a: &ViewRect, b: &ViewRect) -> bool {
    let overlap = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    let h = a.height.min(b.height).max(0.5);
    let gap = (b.x - (a.x + a.width)).max(a.x - (b.x + b.width));
    overlap >= h * 0.5 && gap < 3.0 * a.height.max(b.height)
}

fn continues(word: &ViewRect, c: &ViewRect) -> bool {
    let overlap = (word.y + word.height).min(c.y + c.height) - word.y.max(c.y);
    let h = word.height.max(c.height).max(1.0);
    let gap = c.x - (word.x + word.width);
    overlap > 0.0 && gap > -h && gap < h
}

/// One side of a text change: its words and one area per line.
fn side(words: &[Word]) -> Option<ChangeSide> {
    let first = words.first()?;
    let mut text = String::new();
    for w in words {
        if text.chars().count() >= MAX_TEXT {
            text.push('…');
            break;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&w.text);
    }
    let mut areas: Vec<PageArea> = Vec::new();
    for w in words {
        match areas.last_mut() {
            Some(a) if a.page == w.page && same_line(&a.rect, &w.rect) => a.rect = union(&a.rect, &w.rect),
            _ => areas.push(PageArea { page: w.page, rect: w.rect }),
        }
    }
    Some(ChangeSide { page: first.page, text, areas })
}

enum Op {
    Equal { old_index: usize, new_index: usize, len: usize },
    Change { old_index: usize, old_len: usize, new_index: usize, new_len: usize },
}

/// The diff with each run of deletions, insertions and replacements between
/// two equal runs as one change.
fn merge_ops(ops: &[DiffOp]) -> Vec<Op> {
    let mut out: Vec<Op> = Vec::new();
    for op in ops {
        let (o, ol, n, nl) = match *op {
            DiffOp::Equal { old_index, new_index, len } => {
                out.push(Op::Equal { old_index, new_index, len });
                continue;
            }
            DiffOp::Delete { old_index, old_len, new_index } => (old_index, old_len, new_index, 0),
            DiffOp::Insert { old_index, new_index, new_len } => (old_index, 0, new_index, new_len),
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                (old_index, old_len, new_index, new_len)
            }
        };
        match out.last_mut() {
            Some(Op::Change { old_len, new_len, .. }) => {
                *old_len += ol;
                *new_len += nl;
            }
            _ => out.push(Op::Change { old_index: o, old_len: ol, new_index: n, new_len: nl }),
        }
    }
    out
}

/// Pairs old pages with new ones, in order: first by the words they share,
/// then pages without shared words in the gaps between, by position.
fn pair_pages(votes: &HashMap<(u32, u32), usize>, old_pages: u32, new_pages: u32) -> Vec<(u32, u32)> {
    let mut best: BTreeMap<u32, (usize, u32)> = BTreeMap::new();
    for (&(o, n), &count) in votes {
        let e = best.entry(o).or_insert((0, n));
        if count > e.0 || (count == e.0 && n < e.1) {
            *e = (count, n);
        }
    }
    let mut anchored: Vec<(u32, u32)> = Vec::new();
    for (o, (_, n)) in best {
        if anchored.last().is_none_or(|&(_, last)| n > last) {
            anchored.push((o, n));
        }
    }
    // Fill the gaps between anchors (and before the first and after the
    // last) one to one.
    let mut pairs = Vec::new();
    let mut prev: (i64, i64) = (-1, -1);
    for &(o, n) in anchored.iter().chain(std::iter::once(&(old_pages, new_pages))) {
        let (mut a, mut b) = (prev.0 + 1, prev.1 + 1);
        while a < o as i64 && b < n as i64 {
            pairs.push((a as u32, b as u32));
            a += 1;
            b += 1;
        }
        if o < old_pages && n < new_pages {
            pairs.push((o, n));
        }
        prev = (o as i64, n as i64);
    }
    pairs
}

struct Gray {
    px: Vec<u8>,
    width: usize,
    height: usize,
}

fn draw_gray(doc: &crate::engine::OpenDocument<'_>, page: u32) -> Result<Gray> {
    with_raw_page(doc, page, |p, _| {
        let g = PageGeometry::of(p);
        let (w, h) = (
            (g.width * VISUAL_SCALE).round().max(1.0) as i32,
            (g.height * VISUAL_SCALE).round().max(1.0) as i32,
        );
        let config = PdfRenderConfig::new()
            .set_target_size(w, h)
            .render_annotations(true)
            .render_form_data(true)
            .set_clear_color(PdfColor::WHITE);
        let bitmap = p.render_with_config(&config)?;
        let (width, height) = (bitmap.width() as usize, bitmap.height() as usize);
        let rgba = bitmap.as_rgba_bytes();
        let stride = rgba.len() / height.max(1);
        let mut px = Vec::with_capacity(width * height);
        for row in rgba.chunks_exact(stride).take(height) {
            for c in row[..width * 4].chunks_exact(4) {
                px.push(((c[0] as u32 * 77 + c[1] as u32 * 150 + c[2] as u32 * 29) >> 8) as u8);
            }
        }
        Ok(Gray { px, width, height })
    })
}

/// Areas, in view space, where two drawings of the same size differ.
fn pixel_changes(a: &Gray, b: &Gray) -> Vec<ViewRect> {
    const CELL: usize = 6;
    let (w, h) = (a.width.min(b.width), a.height.min(b.height));
    let (cw, ch) = (w.div_ceil(CELL), h.div_ceil(CELL));
    let mut hot = vec![0u16; cw * ch];
    for y in 0..h {
        for x in 0..w {
            let (p, q) = (a.px[y * a.width + x], b.px[y * b.width + x]);
            if p.abs_diff(q) > 48 {
                hot[(y / CELL) * cw + x / CELL] += 1;
            }
        }
    }
    // A cell counts with two differing pixels, which skips lone
    // anti-aliasing differences.
    let on: Vec<bool> = hot.iter().map(|&n| n >= 2).collect();
    // Connected areas, joining cells up to one cell apart.
    let mut seen = vec![false; on.len()];
    let mut out = Vec::new();
    for start in 0..on.len() {
        if !on[start] || seen[start] {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            let (cx, cy) = (i % cw, i / cw);
            (x0, y0, x1, y1) = (x0.min(cx), y0.min(cy), x1.max(cx), y1.max(cy));
            for dy in -2i64..=2 {
                for dx in -2i64..=2 {
                    let (nx, ny) = (cx as i64 + dx, cy as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= cw as i64 || ny >= ch as i64 {
                        continue;
                    }
                    let j = ny as usize * cw + nx as usize;
                    if on[j] && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        let to_pt = |c: usize| (c * CELL) as f32 / VISUAL_SCALE;
        let (x, y) = (to_pt(x0), to_pt(y0));
        out.push(ViewRect { x, y, width: to_pt(x1 + 1) - x, height: to_pt(y1 + 1) - y });
    }
    out
}
