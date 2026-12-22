//! Rebuilding files PDFium cannot open. PDFium repairs a wrong or missing
//! `startxref` itself; it gives up when the file no longer says where the
//! document starts: a cut-off file, a lost trailer or `/Root`, or junk before
//! the header. Then the objects are found by scanning the bytes (those packed
//! in object streams too), the page list is rebuilt from the pages that
//! survive, and a fresh cross-reference stream is appended that points at
//! all of it. Nothing already in the file is changed or removed.

use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::sync::LazyLock;

use memchr::memmem;
use regex::bytes::Regex;

/// Where an object lives.
#[derive(Clone, Copy, Debug)]
enum Entry {
    /// At a byte offset, with its generation number.
    Direct { offset: usize, generation: u16 },
    /// Packed in object stream `stream`, as its `index`th object.
    Packed { stream: u32, index: u16, at: usize },
}

impl Entry {
    /// The byte offset that orders entries: later ones are newer.
    fn position(self) -> usize {
        match self {
            Entry::Direct { offset, .. } => offset,
            Entry::Packed { at, .. } => at,
        }
    }

    fn generation(self) -> u16 {
        match self {
            Entry::Direct { generation, .. } => generation,
            Entry::Packed { .. } => 0,
        }
    }
}

/// What a repair did, for the message shown when the file opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Repaired {
    pub pages: usize,
}

const WS: &str = r"[\x00\t\n\x0C\r ]";

static OBJ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?-u)(?:^|{WS})(\d{{1,10}}){WS}+(\d{{1,5}}){WS}+obj\b")).expect("object pattern")
});
static REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?-u)(\d{{1,10}}){WS}+(\d{{1,5}}){WS}+R\b")).expect("reference pattern")
});
static KIDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u)/Kids\s*\[([^\]]*)\]").expect("kids pattern"));
static PAGES_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u)/Pages\s+\d+\s+\d+\s+R").expect("pages pattern"));
static INT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)\d+").expect("integer pattern"));

/// Deeper page trees than this are treated as damaged loops.
const MAX_TREE_DEPTH: usize = 64;

/// The file rebuilt so PDFium can open it, or `None` when no catalog or page
/// can be found in it.
pub(crate) fn rebuild(bytes: &[u8]) -> Option<(Vec<u8>, Repaired)> {
    let start = memmem::find(bytes, b"%PDF-")?;
    let body = &bytes[start..];
    let mut scan = Scan::new(body);
    scan.find_objects();
    scan.unpack_object_streams();
    if scan.entries.is_empty() {
        return None;
    }
    let trailer = scan.trailer_keys();
    let encrypted = trailer.encrypt.is_some();

    let (catalog_num, catalog_text) = scan.catalog();
    let pages = scan.page_list(catalog_text.as_deref());
    if pages.is_empty() {
        return None;
    }

    let mut out = body.to_vec();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    let mut next = scan.entries.keys().next_back().copied().unwrap_or(0) + 1;
    let mut added: Vec<(u32, u16, usize)> = Vec::new();

    // A new page tree node holding every page that survived, in order.
    let tree = next;
    next += 1;
    added.push((tree, 0, out.len()));
    let kids: Vec<String> = pages.iter().map(|&(n, g)| format!("{n} {g} R")).collect();
    out.extend_from_slice(
        format!(
            "{tree} 0 obj\n<< /Type /Pages /Kids [{}] /Count {} >>\nendobj\n",
            kids.join(" "),
            pages.len()
        )
        .as_bytes(),
    );

    // The catalog, pointing at that node. An existing catalog keeps its
    // number, which encrypted strings in it depend on, and everything else in
    // it; when it cannot be reused, a plain one is written.
    let packed_catalog =
        catalog_num.and_then(|n| scan.entries.get(&n)).is_some_and(|e| matches!(e, Entry::Packed { .. }));
    let reuse = catalog_text.filter(|t| is_dictionary(t) && !(encrypted && packed_catalog));
    let (root, root_generation) = match (catalog_num, reuse) {
        (Some(num), Some(text)) => {
            let generation = scan.entries[&num].generation();
            let new_ref = format!("/Pages {tree} 0 R");
            let dict = if PAGES_REF.is_match(&text) {
                PAGES_REF.replace(&text, new_ref.as_bytes()).into_owned()
            } else {
                let mut d = text[..text.len() - 2].to_vec();
                d.extend_from_slice(format!(" {new_ref} >>").as_bytes());
                d
            };
            added.push((num, generation, out.len()));
            out.extend_from_slice(format!("{num} {generation} obj\n").as_bytes());
            out.extend_from_slice(&dict);
            out.extend_from_slice(b"\nendobj\n");
            (num, generation)
        }
        _ => {
            let num = next;
            next += 1;
            added.push((num, 0, out.len()));
            out.extend_from_slice(
                format!("{num} 0 obj\n<< /Type /Catalog /Pages {tree} 0 R >>\nendobj\n").as_bytes(),
            );
            (num, 0)
        }
    };
    for &(num, generation, offset) in &added {
        scan.entries.insert(num, Entry::Direct { offset, generation });
    }

    // The cross-reference stream, uncompressed: one 7-byte row per object.
    let xref = next;
    let xref_offset = out.len();
    scan.entries.insert(xref, Entry::Direct { offset: xref_offset, generation: 0 });
    let size = xref + 1;
    let mut rows = Vec::with_capacity(size as usize * 7);
    for num in 0..size {
        let (kind, field2, field3): (u8, u32, u16) = match scan.entries.get(&num) {
            Some(Entry::Direct { offset, generation }) => (1, *offset as u32, *generation),
            Some(Entry::Packed { stream, index, .. }) => (2, *stream, *index),
            None if num == 0 => (0, 0, 0xFFFF),
            None => (0, 0, 0),
        };
        rows.push(kind);
        rows.extend_from_slice(&field2.to_be_bytes());
        rows.extend_from_slice(&field3.to_be_bytes());
    }
    let mut dict = format!("<< /Type /XRef /Size {size} /W [1 4 2] /Root {root} {root_generation} R");
    if let Some(info) = trailer.info {
        dict.push_str(&format!(" /Info {info}"));
    }
    if let Some(encrypt) = trailer.encrypt {
        dict.push_str(&format!(" /Encrypt {encrypt}"));
    }
    if let Some(id) = trailer.id {
        dict.push_str(&format!(" /ID {id}"));
    }
    dict.push_str(&format!(" /Length {} >>", rows.len()));
    out.extend_from_slice(format!("{xref} 0 obj\n{dict}\nstream\n").as_bytes());
    out.extend_from_slice(&rows);
    out.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{xref_offset}\n%%EOF\n").as_bytes());
    Some((out, Repaired { pages: pages.len() }))
}

/// Keys to carry over from the file's last trailer.
#[derive(Default)]
struct TrailerKeys {
    info: Option<String>,
    encrypt: Option<String>,
    id: Option<String>,
}

struct Scan<'a> {
    body: &'a [u8],
    entries: BTreeMap<u32, Entry>,
    /// The text of packed objects, by object number.
    packed: BTreeMap<u32, Vec<u8>>,
}

impl<'a> Scan<'a> {
    fn new(body: &'a [u8]) -> Self {
        Scan { body, entries: BTreeMap::new(), packed: BTreeMap::new() }
    }

    /// Every `N G obj` in the file; a later object with the same number
    /// replaces an earlier one, as an update would.
    fn find_objects(&mut self) {
        for caps in OBJ.captures_iter(self.body) {
            let (Some(num), Some(generation)) = (caps.get(1), caps.get(2)) else { continue };
            let (Some(n), Some(g)) = (parse::<u32>(num.as_bytes()), parse::<u16>(generation.as_bytes()))
            else {
                continue;
            };
            if n == 0 {
                continue;
            }
            self.entries.insert(n, Entry::Direct { offset: num.start(), generation: g });
        }
    }

    /// The text of an object: from after `obj` to `endobj` (or the end of
    /// the file when it was cut off).
    fn text(&self, num: u32) -> Option<std::borrow::Cow<'_, [u8]>> {
        match *self.entries.get(&num)? {
            Entry::Direct { offset, .. } => {
                let rest = &self.body[offset..];
                let from = memmem::find(rest, b"obj")? + 3;
                let to = memmem::find(&rest[from..], b"endobj").map_or(rest.len(), |i| from + i);
                Some(std::borrow::Cow::Borrowed(trim(&rest[from..to])))
            }
            Entry::Packed { .. } => self.packed.get(&num).map(|t| std::borrow::Cow::Borrowed(t.as_slice())),
        }
    }

    /// Adds the objects packed in object streams, unless a later object with
    /// the same number exists outside them.
    fn unpack_object_streams(&mut self) {
        let streams: Vec<(u32, usize)> = self
            .entries
            .iter()
            .filter_map(|(&n, e)| match *e {
                Entry::Direct { offset, .. } => Some((n, offset)),
                Entry::Packed { .. } => None,
            })
            .collect();
        for (stream_num, offset) in streams {
            let Some(text) = self.text(stream_num) else { continue };
            let Some(dict_end) = memmem::find(&text, b"stream") else { continue };
            let dict = &text[..dict_end];
            if !has_name(dict, b"/Type", b"/ObjStm") {
                continue;
            }
            let (Some(count), Some(first)) = (int_after(dict, b"/N"), int_after(dict, b"/First")) else {
                continue;
            };
            let Some(data) = stream_data(&text[dict_end..]) else { continue };
            let Some(data) = decode(dict, data) else { continue };
            if first > data.len() {
                continue;
            }
            let header: Vec<usize> = INT
                .find_iter(&data[..first])
                .filter_map(|m| parse::<usize>(m.as_bytes()))
                .take(count * 2)
                .collect();
            let pairs: Vec<(u32, usize)> =
                header.chunks_exact(2).map(|p| (p[0] as u32, first + p[1])).collect();
            for (index, &(num, from)) in pairs.iter().enumerate() {
                let to = pairs.get(index + 1).map_or(data.len(), |&(_, next)| next);
                if num == 0 || from > to || to > data.len() || index > u16::MAX as usize {
                    continue;
                }
                let newer_direct =
                    matches!(self.entries.get(&num), Some(Entry::Direct { offset: o, .. }) if *o > offset);
                if newer_direct || num == stream_num {
                    continue;
                }
                self.entries
                    .insert(num, Entry::Packed { stream: stream_num, index: index as u16, at: offset });
                self.packed.insert(num, trim(&data[from..to]).to_vec());
            }
        }
    }

    /// Info, Encrypt and ID from the last trailer or cross-reference stream
    /// that has them.
    fn trailer_keys(&self) -> TrailerKeys {
        let mut dicts: Vec<(usize, Vec<u8>)> = memmem::find_iter(self.body, b"trailer")
            .map(|at| {
                let end = (at + 4096).min(self.body.len());
                (at, self.body[at..end].to_vec())
            })
            .collect();
        for (&num, entry) in &self.entries {
            if let Entry::Direct { offset, .. } = *entry
                && let Some(text) = self.text(num)
            {
                let dict = memmem::find(&text, b"stream").map_or(&text[..], |i| &text[..i]);
                if has_name(dict, b"/Type", b"/XRef") {
                    dicts.push((offset, dict.to_vec()));
                }
            }
        }
        dicts.sort_by_key(|(at, _)| *at);
        let mut keys = TrailerKeys::default();
        for (_, dict) in dicts.iter().rev() {
            if keys.info.is_none() {
                keys.info = reference_after(dict, b"/Info");
            }
            if keys.encrypt.is_none() {
                keys.encrypt = reference_after(dict, b"/Encrypt");
            }
            if keys.id.is_none() {
                keys.id = array_after(dict, b"/ID");
            }
        }
        // Without its key dictionary, an encrypted file cannot be read anyway.
        if keys.encrypt.as_ref().is_some_and(|r| self.reference(r).is_none()) {
            keys.encrypt = None;
        }
        keys
    }

    fn reference(&self, text: &str) -> Option<u32> {
        let num = text.split_whitespace().next()?.parse().ok()?;
        self.entries.contains_key(&num).then_some(num)
    }

    /// The newest object that says it is the catalog, with its text.
    fn catalog(&self) -> (Option<u32>, Option<Vec<u8>>) {
        let found = self
            .entries
            .iter()
            .filter_map(|(&num, e)| {
                let text = self.text(num)?;
                has_name(&text, b"/Type", b"/Catalog").then(|| (e.position(), num, text.into_owned()))
            })
            .max_by_key(|(at, _, _)| *at);
        match found {
            Some((_, num, text)) => (Some(num), Some(text)),
            None => (None, None),
        }
    }

    /// The pages that survive, in order: those the catalog's page tree
    /// reaches, else every page object in the file, in file order.
    fn page_list(&self, catalog: Option<&[u8]>) -> Vec<(u32, u16)> {
        let mut pages = Vec::new();
        let mut seen = HashSet::new();
        let root = catalog.and_then(|c| reference_after(c, b"/Pages")).and_then(|r| self.reference(&r));
        let mut roots: Vec<u32> = root.into_iter().collect();
        if roots.is_empty() {
            // No catalog, or it lost its page tree: start from the tree
            // nodes nothing else points to.
            roots = self
                .entries
                .keys()
                .copied()
                .filter(|&n| {
                    self.text(n).is_some_and(|t| {
                        has_name(&t, b"/Type", b"/Pages") && memmem::find(&t, b"/Parent").is_none()
                    })
                })
                .collect();
        }
        for root in roots {
            self.walk(root, 0, &mut seen, &mut pages);
        }
        if pages.is_empty() {
            let mut loose: Vec<(usize, u32, u16)> = self
                .entries
                .iter()
                .filter_map(|(&n, &e)| {
                    let text = self.text(n)?;
                    is_page(&text).then_some((e.position(), n, e.generation()))
                })
                .collect();
            loose.sort();
            pages = loose.into_iter().map(|(_, n, g)| (n, g)).collect();
        }
        pages
    }

    fn walk(&self, num: u32, depth: usize, seen: &mut HashSet<u32>, pages: &mut Vec<(u32, u16)>) {
        if depth > MAX_TREE_DEPTH || !seen.insert(num) {
            return;
        }
        let Some(text) = self.text(num) else { return };
        if is_page(&text) {
            pages.push((num, self.entries[&num].generation()));
            return;
        }
        let Some(kids) = KIDS.captures(&text).and_then(|c| c.get(1)) else { return };
        for kid in REF.captures_iter(kids.as_bytes()) {
            if let Some(n) = kid.get(1).and_then(|m| parse::<u32>(m.as_bytes())) {
                self.walk(n, depth + 1, seen, pages);
            }
        }
    }
}

fn parse<T: std::str::FromStr>(digits: &[u8]) -> Option<T> {
    std::str::from_utf8(digits).ok()?.parse().ok()
}

fn trim(bytes: &[u8]) -> &[u8] {
    let is_ws = |b: &u8| matches!(b, 0 | b'\t' | b'\n' | 0x0C | b'\r' | b' ');
    let start = bytes.iter().position(|b| !is_ws(b)).unwrap_or(bytes.len());
    let end = bytes.iter().rposition(|b| !is_ws(b)).map_or(start, |i| i + 1);
    &bytes[start..end]
}

/// Whether `text` has `key` followed by the name `value` (not a longer name
/// that starts with it, such as /Pages for /Page).
fn has_name(text: &[u8], key: &[u8], value: &[u8]) -> bool {
    memmem::find_iter(text, key).any(|at| {
        let rest = &text[at + key.len()..];
        let rest = &rest[rest.iter().take_while(|b| b.is_ascii_whitespace()).count()..];
        rest.starts_with(value) && rest.get(value.len()).is_none_or(|b| !b.is_ascii_alphanumeric())
    })
}

fn is_page(text: &[u8]) -> bool {
    has_name(text, b"/Type", b"/Page")
}

/// A complete dictionary: starts with << and ends with >>.
fn is_dictionary(text: &[u8]) -> bool {
    text.starts_with(b"<<") && text.ends_with(b">>") && text.len() >= 4
}

fn int_after(dict: &[u8], key: &[u8]) -> Option<usize> {
    memmem::find_iter(dict, key).find_map(|at| {
        let rest = &dict[at + key.len()..];
        if rest.first().is_some_and(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let m = INT.find(rest)?;
        rest[..m.start()].iter().all(|b| b.is_ascii_whitespace()).then(|| parse(m.as_bytes())).flatten()
    })
}

/// `key N G R` → "N G R".
fn reference_after(dict: &[u8], key: &[u8]) -> Option<String> {
    memmem::find_iter(dict, key).find_map(|at| {
        let rest = &dict[at + key.len()..];
        if rest.first().is_some_and(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let caps = REF.captures(rest)?;
        let whole = caps.get(0)?;
        rest[..whole.start()]
            .iter()
            .all(|b| b.is_ascii_whitespace())
            .then(|| String::from_utf8_lossy(whole.as_bytes()).into_owned())
    })
}

/// `key [ ... ]` → "[ ... ]", for the file identifier.
fn array_after(dict: &[u8], key: &[u8]) -> Option<String> {
    let at = memmem::find(dict, key)? + key.len();
    let rest = &dict[at..];
    let open = rest.iter().position(|&b| b == b'[')?;
    if !rest[..open].iter().all(|b| b.is_ascii_whitespace()) {
        return None;
    }
    let close = rest[open..].iter().position(|&b| b == b']')? + open;
    Some(String::from_utf8_lossy(&rest[open..=close]).into_owned())
}

/// The bytes between `stream` and `endstream`.
fn stream_data(from_keyword: &[u8]) -> Option<&[u8]> {
    let mut start = b"stream".len();
    if from_keyword.get(start) == Some(&b'\r') {
        start += 1;
    }
    if from_keyword.get(start) == Some(&b'\n') {
        start += 1;
    }
    let end = memmem::rfind(from_keyword, b"endstream").unwrap_or(from_keyword.len());
    (end >= start).then(|| &from_keyword[start..end])
}

/// Decodes an object stream's data: unfiltered or Flate without a
/// predictor. A stream cut short gives what could be read.
fn decode(dict: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if memmem::find(dict, b"/Filter").is_none() {
        return Some(data.to_vec());
    }
    let flate = has_name(dict, b"/Filter", b"/FlateDecode") || has_name(dict, b"/Filter", b"/Fl");
    if !flate || memmem::find(dict, b"/Predictor").is_some() {
        return None;
    }
    let mut out = Vec::new();
    let mut decoder = flate2::read::ZlibDecoder::new(data);
    let mut chunk = [0u8; 16 * 1024];
    loop {
        match decoder.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => out.extend_from_slice(&chunk[..n]),
        }
    }
    (!out.is_empty()).then_some(out)
}
